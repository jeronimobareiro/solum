// SPDX-License-Identifier: GPL-3.0-or-later
//! Arma las zonas de la ventana. El contenido de cada una es un método corto.

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use eframe::egui::{
    self, Align, CentralPanel, Context, DragValue, Frame, Key, Layout, Margin, Panel, Rect, RichText, Sense, Stroke,
    Ui, ViewportCommand, pos2, vec2,
};
use egui_extras::{Column, TableBuilder};

use anahi_formato::filtro::Filtro;
use anahi_formato::slm::{self, Clase, Linea, Tipo};
use anahi_formato::{PuntoLeido, texto};

use crate::Opciones;
use crate::agua::Marcado;
use crate::archivo;
use crate::archivo::{Accion, Archivo, Salidas};
use crate::calculos::Calculos;
use crate::camino;
use crate::codigos::{Biblioteca, Propuesta};
use crate::controles::{
    CAMPO, Resumen, abrir, avisos, dato, etapa, etiqueta, fila, grupo, grupo_sobre, icono, pestana, plegable,
    recien_abierto, separador, titulo_grupo,
};
use crate::estilo::{self, Tema, con_signo, corto, letra, media, num, semi};
use crate::explanacion;
use crate::iconos;
use crate::importar::{self, Importar, Salida};
use crate::lotes;
use crate::masas;
use crate::perfil;
use crate::perfil_red;
use crate::planta::{self, Camara, Clic, Encima, Mostrar};
use crate::redes::{self, Elegido};
use crate::retoques::Retoques;
use crate::seccion;
use crate::secciones;
use crate::tematico::{self, Color};
use crate::tipo;
use crate::trazo::{Que, Trazo};
use crate::vista3d::{self, Malla, Orbita};
use anahi_geom::{Banqueta, Caida, Franja, Plataforma};
use anahi_proyecto::lotes::Lotes;
use anahi_proyecto::sistema;
use anahi_proyecto::{EQUIDISTANCIAS, Estado, Obra, Proyecto, lado_propuesto, rectangulo, vertices_de};

const ETAPAS: [&str; 7] = [
    "Terreno",
    "Explanación",
    "Caminos",
    "Lotes",
    "Redes",
    "Volúmenes",
    "Memoria",
];
const CAMINOS: usize = 2;
const LOTEAR: usize = 3;
const REDES: usize = 4;
const VOLUMENES: usize = 5;
const TRAER_EJES: &str =
    "Los ejes y las rasantes que exporta otro programa. Tienen que estar en el mismo sistema de coordenadas.";
/// La de la plataforma, solo si hay alguna; las cuatro de los caminos, con un eje; las que siguen, con lotes y con redes.
const TABLAS: [&str; 11] = [
    "Puntos",
    "Sección A–A′",
    "Volúmenes",
    "Plataforma",
    "Perfil",
    "Sección tipo",
    "Secciones",
    "Masas",
    "Lotes",
    "Tubos",
    "Perfil de la red",
];
const PLATAFORMA: usize = 3;
const PERFIL: usize = 4;
const TIPO: usize = 5;
const SECCIONES: usize = 6;
const MASAS: usize = 7;
const LOTES: usize = 8;
const TUBOS: usize = 9;
const PERFIL_RED: usize = 10;
/// Tabla con que abre cada etapa.
const DE_ENTRADA: [usize; 7] = [0, PLATAFORMA, PERFIL, LOTES, PERFIL_RED, 2, 2];

/// El dibujo que acompaña a un grupo de Propiedades: al abrirlo, se ve lo que se está por cambiar.
fn dibujo_de(grupo: &str) -> Option<usize> {
    Some(match grupo {
        "Cota y caída" | "Medidas y lugar" | "Taludes" | "Alrededor" => PLATAFORMA,
        "Curvas en planta" | "Rasante" | "Controles de diseño" => PERFIL,
        "Sección tipo" | "Taludes y muros" | "Peralte" | "Sobreancho" => TIPO,
        "Secciones y bordes" => SECCIONES,
        "Linderos" | "Lotear" => LOTES,
        "Tubo" | "Cámara" | "Límites" => PERFIL_RED,
        _ => return None,
    })
}

/// Lo elegido en el árbol o en la planta; decide qué muestra Propiedades.
#[derive(Clone, Copy, PartialEq)]
enum Eleccion {
    Puntos(Option<usize>),
    Superficie,
    Curvas,
    Breaklines,
    Contornos,
    /// Una breakline, un contorno o un hueco.
    Linea(usize),
    Plataforma(usize),
    Eje(usize),
    Lote(usize),
    /// Una red; qué parte, lo dice su panel.
    Red(usize),
    Diferencias,
    Comparacion,
    Memoria,
    /// Unir puntos por su código.
    Codigos,
    /// Distancias, intersecciones y puntos nuevos.
    Calculos,
}

/// Capas de cada etapa al entrar: cada una muestra lo suyo sin tapar el resto.
fn capas(etapa: usize, con_ejes: bool) -> Mostrar {
    Mostrar {
        puntos: etapa == 0,
        triangulos: false,
        color: Color::Ninguno,
        redondas: false,
        curvas: true,
        breaklines: etapa == 0,
        contornos: true,
        plataforma: etapa > 0,
        ejes: etapa != 0 || con_ejes,
        lotes: true,
        redes: true,
        secciones: etapa == CAMINOS,
        mapa: etapa >= VOLUMENES,
        comparacion: false,
    }
}

fn eleccion(etapa: usize) -> Eleccion {
    [
        Eleccion::Superficie,
        Eleccion::Plataforma(0),
        Eleccion::Eje(0),
        Eleccion::Lote(0),
        Eleccion::Red(0),
        Eleccion::Diferencias,
        Eleccion::Memoria,
    ][etapa.min(6)]
}

/// De qué se dibujó la malla: versión del terreno, de los ejes, y si van el diseño y los caminos.
type ClaveDeMalla = (u64, u64, bool, bool);
/// De qué salió el perfil de una red: versiones del terreno y de los ejes, las redes, y cuál red y tubo.
type ClaveDePerfil = (u64, u64, Arc<Vec<anahi_redes::Red>>, [usize; 2]);

pub struct Ventana {
    p: Proyecto,
    importar: Option<Importar>,
    /// Título y texto de un error que la persona tiene que ver.
    aviso: Option<(&'static str, String)>,
    archivo: Archivo,
    oscuro: bool,
    etapa: usize,
    tabla: usize,
    en_3d: bool,
    trazando: bool,
    trazo: Option<Trazo>,
    filtro: Filtro,
    /// Cotas del filtro como se escriben, todavía sin interpretar.
    cotas_filtro: [String; 2],
    /// Puntos que pasan el filtro, si hay uno.
    filtrados: Option<Vec<usize>>,
    eleccion: Eleccion,
    /// Punto recién elegido en la planta: la tabla se desplaza hasta su fila.
    ir_a_fila: Option<usize>,
    seccion: [[f64; 2]; 2],
    marca: Option<f64>,
    /// Eje del perfil y de las secciones, la sección que se mira y la parte del perfil que se ve.
    eje: usize,
    seccion_de_eje: Option<usize>,
    vista_perfil: perfil::Vista,
    marca_eje: Option<f64>,
    /// Vértice del eje que muestra su curva en la planta.
    curva: Option<usize>,
    camara: Camara,
    orbita: Orbita,
    ver: Mostrar,
    /// Con la versión de los datos y si incluye el diseño.
    malla: Option<(ClaveDeMalla, Arc<Malla>)>,
    version_malla: u64,
    raton: Option<[f64; 2]>,
    /// Vértices de la plataforma que se está moviendo, como estaban al agarrarla.
    arrastre: Option<Vec<[f64; 2]>>,
    /// Por qué no se aceptó el último cambio de una plataforma.
    rechazo: Option<String>,
    medicion: Option<Medicion>,
    biblioteca: Biblioteca,
    /// Lo que sale de los códigos, con sus líneas para dibujar. Está mientras el panel está abierto.
    propuesta: Option<(Propuesta, Vec<Vec<[f64; 2]>>)>,
    retoques: Retoques,
    agua: Marcado,
    /// Leyenda del color del terreno, con la versión de los datos.
    leyenda: Option<((u64, Color), Arc<Leyenda>)>,
    calculos: Calculos,
    lotes: lotes::Panel,
    redes: redes::Panel,
    perfil_de_red: Option<(ClaveDePerfil, anahi_proyecto::redes::Perfil)>,
    /// Lo que dibuja el panel de cálculos.
    trazos: Vec<Vec<[f64; 2]>>,
}

type Leyenda = [(egui::Color32, String, Option<f64>)];

struct Medicion {
    cuadros: u32,
    hechos: u32,
    inicio: Instant,
}

impl Ventana {
    pub fn nueva(ctx: &Context, o: Opciones) -> Result<Self, String> {
        estilo::aplicar(ctx, estilo::tema(o.oscuro));
        let p = Proyecto::ejemplo()?;
        let mut v = Self {
            seccion: p.seccion_inicial(),
            orbita: Orbita::para(p.extension),
            archivo: Archivo::nuevo(p.estado()),
            p,
            importar: None,
            aviso: None,
            oscuro: o.oscuro,
            etapa: o.etapa,
            tabla: DE_ENTRADA[o.etapa.min(6)],
            eje: 0,
            seccion_de_eje: None,
            vista_perfil: None,
            marca_eje: None,
            curva: None,
            en_3d: o.en_3d,
            trazando: false,
            trazo: None,
            filtro: Filtro::default(),
            cotas_filtro: Default::default(),
            filtrados: None,
            eleccion: eleccion(o.etapa),
            ir_a_fila: None,
            marca: None,
            camara: Camara {
                centro: [0.0; 2],
                escala: 1.0,
                encuadrada: true,
                moviendo: false,
                agarre: None,
            },
            ver: capas(o.etapa, false),
            malla: None,
            version_malla: 0,
            raton: None,
            arrastre: None,
            rechazo: None,
            biblioteca: Biblioteca::leer(),
            propuesta: None,
            retoques: Retoques::nuevo(),
            agua: Marcado::default(),
            leyenda: None,
            calculos: Calculos::nuevo(),
            lotes: lotes::Panel::default(),
            redes: redes::Panel::default(),
            perfil_de_red: None,
            trazos: Vec::new(),
            medicion: o.medir.map(|n| Medicion {
                cuadros: n,
                hechos: 0,
                inicio: Instant::now(),
            }),
        };
        if let Some((c, _)) = o.color.and_then(|k| Color::TODOS.get(k)) {
            v.ver.color = *c;
        }
        if let Some(ruta) = o.importar {
            v.abrir_puntos(&ruta);
        }
        if let Some(ruta) = o.abrir {
            v.abrir_proyecto(&ruta);
        }
        if let Some(ruta) = o.comparar {
            v.abrir_puntos(&ruta);
            if let Some(i) = &mut v.importar {
                i.para_comparar(&v.p.sistema);
            }
        }
        Ok(v)
    }

    fn ver_comparacion(&mut self) {
        self.eleccion = Eleccion::Comparacion;
        (self.ver.mapa, self.ver.comparacion) = (false, true);
    }

    /// Elige el otro levantamiento. No reemplaza nada, así que no pregunta por cambios sin guardar.
    fn comparar(&mut self) {
        if let Some(r) = importar::elegir_archivo() {
            self.abrir_puntos(&r);
            if let Some(i) = &mut self.importar {
                i.para_comparar(&self.p.sistema);
            }
        }
    }

    fn abrir_puntos(&mut self, ruta: &Path) {
        match Importar::abrir(ruta) {
            Ok(i) => self.importar = Some(i),
            Err(e) => self.aviso = Some(("No se pudo importar", e)),
        }
    }

    /// Ventanas de importación y de aviso, y archivos soltados sobre la aplicación.
    fn importacion(&mut self, ctx: &Context) {
        let t = self.t();
        if let Some(ruta) = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf())) {
            let proyecto = ruta.extension().is_some_and(|e| e.eq_ignore_ascii_case("slm"));
            self.pedir(
                ctx,
                if proyecto {
                    Accion::Abrir(Some(ruta))
                } else {
                    Accion::Importar(Some(ruta))
                },
            );
        }
        if let Some(i) = &mut self.importar {
            match i.mostrar(ctx, t) {
                Salida::Sigue => {}
                Salida::Cancelar => self.importar = None,
                Salida::Listo(p, ejes) => {
                    self.importar = None;
                    if !ejes.is_empty() {
                        self.aviso = Some(("Los ejes del archivo", ejes.join("\n")));
                    }
                    self.archivo = Archivo::sin_guardar(p.estado());
                    self.mostrar_proyecto(*p);
                    // Si el levantamiento vino codificado, el croquis se propone solo.
                    if !proponer(&self.p, &mut self.biblioteca).0.lineas.is_empty() {
                        self.unir_por_codigo();
                    }
                }
                Salida::Comparado(c) => {
                    self.importar = None;
                    if self.cambiar(Estado {
                        comparado: Some(c),
                        ..self.p.estado()
                    }) {
                        self.en_3d = false;
                        self.ir_a(VOLUMENES);
                        self.ver_comparacion();
                    }
                }
            }
        }
        if let Some((titulo, texto)) = &self.aviso {
            let cerrar = egui::Modal::new(egui::Id::unique("aviso"))
                .frame(Frame::popup(&ctx.global_style()).inner_margin(18))
                .show(ctx, |ui| {
                    ui.set_width(420.0);
                    ui.label(RichText::new(*titulo).font(semi(14.0)));
                    ui.add_space(6.0);
                    ui.label(texto);
                    ui.add_space(10.0);
                    ui.button("Cerrar").clicked()
                });
            if cerrar.inner || cerrar.should_close() {
                self.aviso = None;
            }
        }
    }

    fn unir_por_codigo(&mut self) {
        self.en_3d = false;
        self.ver.breaklines = true;
        self.eleccion = Eleccion::Codigos;
    }

    fn mostrar_proyecto(&mut self, p: Proyecto) {
        // Lo que se estaba escribiendo era de la otra obra.
        self.lotes = lotes::Panel::default();
        self.redes = redes::Panel::default();
        self.p = p;
        self.limpiar_filtro();
        (self.eje, self.seccion_de_eje, self.vista_perfil) = (0, None, None);
        self.seccion = self.p.seccion_inicial();
        self.orbita = Orbita::para(self.p.extension);
        self.malla = None;
        self.camara.encuadrada = true;
        // Con plataforma, se ve de entrada.
        self.ir_a(usize::from(!self.p.plataformas.is_empty()));
    }

    fn abrir_proyecto(&mut self, ruta: &Path) {
        let nombre = ruta
            .file_stem()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        match slm::abrir(ruta).and_then(|d| Proyecto::desde(d, &nombre)) {
            Ok(p) => {
                self.archivo = Archivo::de(ruta.to_owned(), p.estado());
                self.mostrar_proyecto(p);
            }
            Err(e) => self.aviso = Some(("No se pudo abrir el proyecto", e)),
        }
    }

    /// Guarda y dice si quedó guardado. Pide un lugar si no lo tiene o si `otro` lo exige.
    fn guardar(&mut self, otro: bool) -> bool {
        let ruta = match self.archivo.ruta.clone().filter(|_| !otro) {
            Some(r) => r,
            None => match archivo::elegir_destino(&self.p.nombre) {
                Some(r) => r,
                None => return false,
            },
        };
        match slm::guardar(&ruta, &self.p.documento()) {
            Ok(()) => {
                if let Some(n) = ruta.file_stem() {
                    self.p.nombre = n.to_string_lossy().into_owned();
                }
                self.archivo.guardado(ruta, self.p.estado());
                true
            }
            Err(e) => {
                self.aviso = Some(("No se pudo guardar", e));
                false
            }
        }
    }

    fn exportar(&mut self, s: Salidas) {
        let Some(ruta) = archivo::elegir_salida(&self.p.nombre, s) else {
            return;
        };
        let datos = s.datos(&mut self.p);
        if let Err(e) = datos.and_then(|d| std::fs::write(&ruta, d).map_err(|e| e.to_string())) {
            self.aviso = Some(("No se pudo exportar", format!("{}: {e}", ruta.display())));
        }
    }

    /// Hace la acción, o pregunta antes si se perderían cambios.
    fn pedir(&mut self, ctx: &Context, a: Accion) {
        if self.archivo.con_cambios(&self.p.estado()) {
            self.archivo.pendiente = Some(a);
        } else {
            self.hacer(ctx, a);
        }
    }

    fn hacer(&mut self, ctx: &Context, a: Accion) {
        match a {
            Accion::Cerrar => {
                self.archivo.cerrando = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Accion::Abrir(ruta) => {
                if let Some(r) = ruta.or_else(archivo::elegir_proyecto) {
                    self.abrir_proyecto(&r);
                }
            }
            Accion::Importar(ruta) => {
                if let Some(r) = ruta.or_else(importar::elegir_archivo) {
                    self.abrir_puntos(&r);
                }
            }
            Accion::Terminar => {
                let [dia, hora] = anahi_proyecto::fecha::ahora();
                match self.p.desde_superficie_final([&dia, &hora]) {
                    Ok(p) => {
                        self.archivo = Archivo::sin_guardar(p.estado());
                        self.mostrar_proyecto(p);
                    }
                    Err(e) => self.aviso = Some(("No se pudo usar la superficie final", e)),
                }
            }
        }
    }

    fn deshacer(&mut self, adelante: bool) {
        // En medio de un dibujo, deshacer es sacar el último vértice.
        if let Some(z) = self.trazo.as_mut().filter(|z| !adelante && !z.marcas.is_empty()) {
            z.marcas.pop();
            return;
        }
        let Some(e) = self.archivo.historial.mover(adelante) else {
            return;
        };
        self.cambiar(e);
    }

    /// Pasa a otro estado del proyecto y dice si se pudo. La línea elegida puede dejar de existir.
    fn cambiar(&mut self, e: Estado) -> bool {
        if let Err(e) = self.p.aplicar(e) {
            self.aviso = Some(("No se pudo cambiar", e));
            return false;
        }
        if matches!(self.eleccion, Eleccion::Linea(i) if i >= self.p.lineas.len()) {
            self.eleccion = Eleccion::Superficie;
        }
        if self.eleccion == Eleccion::Comparacion && self.p.comparado.is_none() {
            self.eleccion = Eleccion::Superficie;
        }
        self.corregir_plataforma();
        if matches!(self.eleccion, Eleccion::Eje(k) if k >= self.p.ejes.len()) {
            self.eleccion = Eleccion::Eje(0);
        }
        if matches!(self.eleccion, Eleccion::Lote(k) if k >= self.p.lotes.nombres.len()) {
            self.eleccion = Eleccion::Lote(0);
        }
        self.corregir_red();
        true
    }

    /// La plataforma elegida puede dejar de existir.
    fn corregir_plataforma(&mut self) {
        if let Eleccion::Plataforma(k) = self.eleccion {
            self.eleccion = Eleccion::Plataforma(k.min(self.p.plataformas.len().saturating_sub(1)));
        }
    }

    /// Cambia las plataformas. Si no se puede, el motivo queda a la vista en Propiedades: un
    /// arrastre pasa por muchas posiciones y no puede abrir una ventana en cada una.
    fn cambiar_plataformas(&mut self, v: Vec<Obra>) {
        self.rechazo = self.p.poner_plataformas(v).err();
        self.corregir_plataforma();
    }

    /// Lo mismo que [`Self::cambiar_plataformas`], con los ejes.
    fn cambiar_ejes(&mut self, v: Vec<slm::Eje>) {
        self.rechazo = self.p.poner_ejes(v).err();
    }

    /// Lo mismo que [`Self::cambiar_plataformas`], con los lotes. Queda elegido el que se dice.
    fn cambiar_lotes(&mut self, l: Lotes, elegido: usize) {
        let habia = self.p.lotes.nombres.len();
        self.rechazo = self.p.poner_lotes(l).err();
        if self.rechazo.is_none() {
            self.ver.lotes = true;
            if self.eleccion != Eleccion::Lote(elegido) || self.p.lotes.nombres.len() != habia {
                self.lotes.lado = None;
            }
            self.eleccion = Eleccion::Lote(elegido);
        }
    }

    /// La red elegida, su cámara o su tubo pueden dejar de existir.
    fn corregir_red(&mut self) {
        let Eleccion::Red(k) = self.eleccion else { return };
        // Una de más es el panel para empezar otra.
        let k = k.min(self.p.redes.len());
        self.eleccion = Eleccion::Red(k);
        let hay = |v: fn(&anahi_redes::Red) -> usize| self.p.redes.get(k).map_or(0, v);
        self.redes.elegido = match self.redes.elegido {
            Elegido::Camara(c) if c >= hay(|r| r.camaras.len()) => Elegido::Nada,
            Elegido::Tubo(i) if i >= hay(|r| r.tubos.len()) => Elegido::Nada,
            e => e,
        };
    }

    /// Lo mismo que [`Self::cambiar_plataformas`], con las redes. Una red sin tubos se va.
    fn cambiar_redes(&mut self, mut v: Vec<anahi_redes::Red>, elegido: Elegido) {
        v.retain(|r| !r.tubos.is_empty());
        self.rechazo = self.p.poner_redes(v).err();
        if self.rechazo.is_none() {
            self.redes.elegido = elegido;
        }
        self.corregir_red();
    }

    fn elegir_red(&mut self, k: usize, e: Elegido) {
        self.eleccion = Eleccion::Red(k);
        (self.redes.elegido, self.rechazo) = (e, None);
        if !matches!(self.tabla, TUBOS | PERFIL_RED) {
            self.tabla = PERFIL_RED;
        }
    }

    /// Suma lo dibujado a la red elegida, o a una nueva.
    fn trazar_red(&mut self, z: Trazo) {
        let mut v = Vec::clone(&self.p.redes);
        let k = match (self.eleccion, self.redes.nueva) {
            (Eleccion::Red(k), None) if k < v.len() => k,
            (_, clase) => {
                v.push(self.p.red_nueva(clase.unwrap_or_default()));
                v.len() - 1
            }
        };
        let lugares: Vec<_> = z.marcas.iter().map(|(q, _)| *q).collect();
        let medida = *self.redes.medida(v[k].clase);
        match self.p.trazar_red(&mut v[k], &lugares, medida) {
            Ok(tubos) => {
                self.redes.nueva = None;
                self.elegir_red(k, Elegido::Nada);
                let primero = tubos.first().map_or(Elegido::Nada, |i| Elegido::Tubo(*i));
                self.cambiar_redes(v, primero);
                // Los ramales son varios: la herramienta queda lista para el próximo.
                self.trazo = Some(self.trazo_de_red());
            }
            Err(e) => {
                self.aviso = Some(("No se pudo trazar la red", e));
                self.trazo = Some(z);
            }
        }
    }

    /// Con Supr, el tubo o la cámara elegida.
    fn borrar_de_red(&mut self, k: usize) {
        let mut v = Vec::clone(&self.p.redes);
        match self.redes.elegido {
            Elegido::Camara(c) => v[k].borrar_camara(c),
            Elegido::Tubo(i) => v[k].borrar_tubo(i),
            Elegido::Nada => return,
        }
        self.cambiar_redes(v, Elegido::Nada);
    }

    fn borrar_lote(&mut self, k: usize) {
        let mut l = Lotes::clone(&self.p.lotes);
        l.borrar(k);
        self.cambiar_lotes(l, 0);
    }

    fn borrar_eje(&mut self, k: usize) {
        let mut v = self.p.ejes.clone();
        v.remove(k);
        self.cambiar_ejes(v);
        self.eje = 0;
        self.eleccion = Eleccion::Eje(0);
    }

    fn cambiar_lineas(&mut self, lineas: Vec<Linea>) -> bool {
        self.cambiar(Estado {
            lineas,
            ..self.p.estado()
        })
    }

    fn borrar_linea(&mut self, i: usize) {
        let mut l = self.p.lineas.clone();
        let clase = l.remove(i).clase;
        if self.cambiar_lineas(l) {
            self.eleccion = if clase == Clase::Breakline {
                Eleccion::Breaklines
            } else {
                Eleccion::Contornos
            };
        }
    }

    fn empezar(&mut self, que: Que) {
        self.en_3d = false;
        self.trazando = false;
        match que {
            Que::Linea(Clase::Breakline) => {
                self.ver.breaklines = true;
                self.eleccion = Eleccion::Breaklines;
            }
            Que::Linea(_) => {
                self.ver.contornos = true;
                self.eleccion = Eleccion::Contornos;
            }
            Que::Plataforma => self.ver.plataforma = true,
            Que::Eje => self.ver.ejes = true,
            Que::Lote | Que::Division => self.ver.lotes = true,
            Que::Red => self.ver.redes = true,
            Que::Lado => self.ver.triangulos = true,
            Que::Punto | Que::Comienzo => self.ver.puntos = true,
            Que::Zona | Que::Suavizar | Que::Gota | Que::Cuenca => {}
        }
        self.trazo = Some(match que {
            Que::Red => self.trazo_de_red(),
            _ => Trazo::nuevo(que),
        });
    }

    fn trazo_de_red(&self) -> Trazo {
        let red = match (self.eleccion, self.redes.nueva) {
            (Eleccion::Red(k), None) => self.p.redes.get(k).map(|r| (Some(k), r.clase)),
            (_, c) => c.map(|c| (None, c)),
        };
        Trazo {
            presion: red.filter(|(_, c)| c.a_presion()).map(|(k, _)| k),
            ..Trazo::nuevo(Que::Red)
        }
    }

    /// Lleva al proyecto lo dibujado. Si no sirve, queda en pantalla para corregirlo.
    fn terminar_trazo(&mut self) {
        let Some(z) = self.trazo.take() else { return };
        let origen = self.p.origen;
        let clase = match z.que {
            Que::Zona => {
                let zona = z.marcas.iter().map(|(q, _)| [origen[1] + q[1], origen[0] + q[0]]);
                self.filtro.zona = Some(zona.collect());
                self.filtrar();
                return;
            }
            Que::Plataforma => {
                match self.p.agregar_plataforma(z.marcas.iter().map(|(q, _)| *q).collect()) {
                    Ok(k) => self.eleccion = Eleccion::Plataforma(k),
                    Err(e) => {
                        self.aviso = Some(("No se pudo agregar la plataforma", e));
                        self.trazo = Some(z);
                    }
                }
                return;
            }
            Que::Eje => {
                let lugares: Vec<_> = z.marcas.iter().map(|(q, _)| *q).collect();
                match self.p.agregar_eje(&lugares) {
                    Ok(k) => {
                        self.ir_a(CAMINOS);
                        self.eleccion = Eleccion::Eje(k);
                    }
                    Err(e) => {
                        self.aviso = Some(("No se pudo agregar el eje", e));
                        self.trazo = Some(z);
                    }
                }
                return;
            }
            Que::Red => {
                self.trazar_red(z);
                return;
            }
            Que::Lote => {
                let borde: Vec<_> = z.marcas.iter().map(|(q, _)| *q).collect();
                let mut l = Lotes::clone(&self.p.lotes);
                match l.agregar(&borde) {
                    Ok(k) => {
                        if self.etapa != LOTEAR {
                            self.ir_a(LOTEAR);
                        }
                        self.cambiar_lotes(l, k);
                        self.tabla = LOTES;
                    }
                    Err(e) => {
                        self.aviso = Some(("No se pudo agregar el terreno", e));
                        self.trazo = Some(z);
                    }
                }
                return;
            }
            Que::Comienzo => {
                if let (Some((q, _)), Some(titulo)) = (z.marcas.first(), &mut self.lotes.titulo) {
                    let en = |c: f64| (c * 1000.0).round() / 1000.0;
                    titulo.desde = [en(origen[1] + q[1]), en(origen[0] + q[0])];
                }
                return;
            }
            Que::Division => {
                if let [(a, _), (b, _)] = z.marcas[..] {
                    let mut l = Lotes::clone(&self.p.lotes);
                    let elegido = match self.eleccion {
                        Eleccion::Lote(k) => k,
                        _ => 0,
                    };
                    match l.cortar_en(a, b) {
                        // El nuevo puede quedar antes que el elegido.
                        Ok(nuevo) => self.cambiar_lotes(l, elegido + usize::from(elegido >= nuevo)),
                        Err(e) => self.rechazo = Some(e),
                    }
                }
                self.trazo = Some(Trazo::nuevo(z.que));
                return;
            }
            Que::Suavizar => {
                let zona: Vec<_> = z.marcas.iter().map(|(q, _)| *q).collect();
                match self.p.suavizar(&zona) {
                    Ok(e) => {
                        self.cambiar(e);
                    }
                    Err(e) => self.aviso = Some(("No se pudo suavizar", e)),
                }
                return;
            }
            Que::Lado => {
                if let Some(v) = z.marcas.first().and_then(|(q, _)| self.p.volteo(*q)) {
                    self.cambiar(self.p.voltear(&v));
                }
                self.trazo = Some(Trazo::nuevo(z.que));
                return;
            }
            Que::Gota | Que::Cuenca => {
                self.agua.revisar(&self.p);
                if let Some((q, _)) = z.marcas.first()
                    && let Err(e) = self.agua.marcar(&self.p, z.que, *q, 18.0 / self.camara.escala)
                {
                    self.aviso = Some(("No hay una cuenca ahí", e));
                }
                self.trazo = Some(Trazo::nuevo(z.que));
                return;
            }
            Que::Punto => {
                let v = z.marcas.first().and_then(|(q, _)| self.p.vertice(*q, None));
                if let Some(v) = v {
                    self.agregar_punto(PuntoLeido {
                        linea: 0,
                        nombre: self.p.nombre_libre(),
                        norte: (v.norte * 1000.0).round() / 1000.0,
                        este: (v.este * 1000.0).round() / 1000.0,
                        cota: v.cota,
                        codigo: String::new(),
                    });
                }
                self.trazo = Some(Trazo::nuevo(z.que));
                return;
            }
            Que::Linea(c) => c,
        };
        let vertices = z
            .marcas
            .iter()
            .filter_map(|(q, punto)| vertice(&self.p, clase, *q, *punto))
            .collect();
        let mut lineas = self.p.lineas.clone();
        lineas.push(Linea {
            clase,
            tipo: Tipo::Normal,
            vertices,
        });
        let nueva = lineas.len() - 1;
        if !self.cambiar_lineas(lineas) {
            self.trazo = Some(z);
        } else if clase == Clase::Breakline {
            // Suelen ser varias seguidas: la herramienta queda lista para la próxima.
            self.trazo = Some(Trazo::nuevo(z.que));
        } else {
            self.eleccion = Eleccion::Linea(nueva);
        }
    }

    /// Suma un punto al terreno y lo deja elegido, para corregirle la cota.
    fn agregar_punto(&mut self, p: PuntoLeido) {
        if self.cambiar(self.p.agregar_puntos([p])) {
            self.ver.puntos = true;
            let nuevo = self.p.puntos.len() - 1;
            self.ir_a_fila = Some(nuevo);
            if self.eleccion != Eleccion::Calculos {
                self.eleccion = Eleccion::Puntos(Some(nuevo));
            }
        }
    }

    fn filtrar(&mut self) {
        self.filtrados = self.filtro.activo().then(|| {
            let puntos = self.p.fichas.iter().enumerate();
            puntos.filter(|(_, p)| self.filtro.incluye(p)).map(|(i, _)| i).collect()
        });
        self.tabla = 0;
    }

    fn limpiar_filtro(&mut self) {
        self.filtro = Filtro::default();
        self.cotas_filtro = Default::default();
        self.filtrados = None;
    }

    /// Deja de usar los puntos que pasan el filtro, o vuelve a usarlos.
    fn usar_filtrados(&mut self, usar: bool) {
        let filtrados = self.filtrados.as_deref().unwrap_or_default();
        self.cambiar(self.p.usar(filtrados, usar));
    }

    /// Atajos, historial, cierre de la ventana y pregunta por cambios sin guardar.
    fn atender_archivo(&mut self, ctx: &Context) {
        use egui::{KeyboardShortcut, Modifiers};
        let bloqueado = self.importar.is_some() || self.aviso.is_some() || self.archivo.pendiente.is_some();
        if ctx.input(|i| i.viewport().close_requested())
            && !self.archivo.cerrando
            && self.archivo.con_cambios(&self.p.estado())
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.archivo.pendiente = Some(Accion::Cerrar);
        }
        if !bloqueado {
            // Un arrastre o un número a medio escribir es un solo paso.
            let editando = ctx.input(|i| i.pointer.any_down()) || ctx.egui_wants_keyboard_input();
            if !editando {
                self.archivo.historial.anotar(self.p.estado());
            }
            let pulsa = |m, k| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k)));
            let mayus = Modifiers::COMMAND | Modifiers::SHIFT;
            if pulsa(mayus, Key::S) {
                self.guardar(true);
            } else if pulsa(Modifiers::COMMAND, Key::S) {
                self.guardar(false);
            } else if pulsa(Modifiers::COMMAND, Key::O) {
                self.pedir(ctx, Accion::Abrir(None));
            } else if !editando && (pulsa(mayus, Key::Z) || pulsa(Modifiers::COMMAND, Key::Y)) {
                self.deshacer(true);
            } else if !editando && pulsa(Modifiers::COMMAND, Key::Z) {
                self.deshacer(false);
            }
        }
        if self.archivo.pendiente.is_some() && self.aviso.is_none() {
            let m = egui::Modal::new(egui::Id::unique("sin guardar"))
                .frame(Frame::popup(&ctx.global_style()).inner_margin(18))
                .show(ctx, |ui| {
                    ui.set_width(400.0);
                    ui.label(RichText::new("Hay cambios sin guardar").font(semi(14.0)));
                    ui.add_space(6.0);
                    ui.label(format!("¿Guardás «{}» antes de seguir?", self.p.nombre));
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        [
                            ui.button(RichText::new("Guardar").font(media(13.0))).clicked(),
                            ui.button("No guardar").clicked(),
                            ui.button("Cancelar").clicked(),
                        ]
                    })
                    .inner
                });
            let [guardar, descartar, cancelar] = m.inner;
            if cancelar || m.should_close() {
                self.archivo.pendiente = None;
            } else if (descartar || (guardar && self.guardar(false)))
                && let Some(a) = self.archivo.pendiente.take()
            {
                self.hacer(ctx, a);
            }
        }
    }

    /// Capas que de verdad se dibujan: sin plataforma no hay diseño que mostrar.
    fn visibles(&self) -> Mostrar {
        let hay = !self.p.plataformas.is_empty();
        Mostrar {
            plataforma: self.ver.plataforma && hay,
            mapa: self.ver.mapa && hay,
            comparacion: self.ver.comparacion && self.p.comparacion.is_some(),
            ..self.ver
        }
    }

    fn t(&self) -> &'static Tema {
        estilo::tema(self.oscuro)
    }

    fn ir_a(&mut self, etapa: usize) {
        self.etapa = etapa;
        self.tabla = DE_ENTRADA[etapa.min(6)];
        self.eleccion = eleccion(etapa);
        if etapa == CAMINOS {
            self.eleccion = Eleccion::Eje(self.eje);
        }
        self.ver = Mostrar {
            redondas: self.ver.redondas,
            ..capas(etapa, !self.p.ejes.is_empty())
        };
        self.trazando = false;
        self.trazo = None;
    }

    fn cambiar_tema(&mut self, ctx: &Context) {
        self.oscuro = !self.oscuro;
        estilo::aplicar(ctx, self.t());
        self.malla = None;
    }

    fn encuadrar(&mut self) {
        self.vista_perfil = None;
        self.camara.encuadrada = true;
        self.orbita = Orbita {
            vertical: self.orbita.vertical,
            ..Orbita::para(self.p.extension)
        };
    }

    fn medir(&mut self, ctx: &Context) {
        let triangulos = self.malla.as_ref().map_or(0, |(_, m)| m.triangulos);
        let Some(m) = &mut self.medicion else { return };
        // Los primeros cuadros suben la malla y rasterizan íconos.
        if m.hechos == 5 {
            m.inicio = Instant::now();
        }
        m.hechos += 1;
        self.orbita.giro += 0.03;
        ctx.request_repaint();
        if m.hechos == m.cuadros + 5 {
            println!(
                "{triangulos} triángulos: {:.1} ms por cuadro",
                m.inicio.elapsed().as_secs_f64() * 1000.0 / f64::from(m.cuadros)
            );
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }
}

fn marco(t: &Tema, m: Margin) -> Frame {
    Frame::new().fill(t.panel).inner_margin(m)
}

impl eframe::App for Ventana {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let t = self.t();
        let libre = self.importar.is_none() && !ctx.egui_wants_keyboard_input();
        if libre && ctx.input(|i| i.key_pressed(Key::F)) {
            self.encuadrar();
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.trazando = false;
            self.trazo = None;
        }
        if matches!(
            self.eleccion,
            Eleccion::Linea(_) | Eleccion::Plataforma(_) | Eleccion::Eje(_) | Eleccion::Lote(_) | Eleccion::Red(_)
        ) && libre
            && self.aviso.is_none()
            && self.archivo.pendiente.is_none()
            && ctx.input(|i| i.key_pressed(Key::Delete))
        {
            match self.eleccion {
                Eleccion::Linea(i) => self.borrar_linea(i),
                Eleccion::Plataforma(k) if k < self.p.plataformas.len() => self.borrar_plataforma(k),
                Eleccion::Eje(k) if k < self.p.ejes.len() => self.borrar_eje(k),
                Eleccion::Lote(k) if k < self.p.lotes.nombres.len() => self.borrar_lote(k),
                Eleccion::Red(k) if k < self.p.redes.len() => self.borrar_de_red(k),
                _ => {}
            }
        }
        Panel::top("titulo")
            .exact_size(44.0)
            .frame(marco(t, Margin::symmetric(12, 0)))
            .show(ui, |ui| self.titulo(ui));
        Panel::bottom("estado")
            .exact_size(26.0)
            .frame(marco(t, Margin::symmetric(12, 0)))
            .show(ui, |ui| self.estado(ui));
        Panel::left("lateral")
            .default_size(290.0)
            .size_range(250.0..=440.0)
            .frame(marco(t, Margin::ZERO))
            .show(ui, |ui| self.arbol(ui));
        // Antes que lo de abajo, para que tome todo el alto de la ventana.
        Panel::right("propiedades")
            .default_size(380.0)
            .size_range(330.0..=560.0)
            .resizable(true)
            .frame(marco(t, Margin::ZERO))
            .show(ui, |ui| self.propiedades(ui));
        // El perfil pide más alto que una tabla, y cada uno recuerda el suyo.
        let (nombre, alto) = if (PLATAFORMA..=LOTES).contains(&self.tabla) || self.tabla == PERFIL_RED {
            ("perfil", 330.0)
        } else {
            ("tablas", 210.0)
        };
        Panel::bottom(nombre)
            .default_size(alto)
            .size_range(110.0..=560.0)
            .resizable(true)
            .frame(marco(t, Margin::ZERO))
            .show(ui, |ui| self.tablas(ui));
        CentralPanel::default()
            .frame(Frame::new())
            .show(ui, |ui| self.lienzo(ui));
        self.importacion(&ctx);
        self.atender_archivo(&ctx);
        self.medir(&ctx);
    }
}

impl Ventana {
    fn titulo(&mut self, ui: &mut Ui) {
        let (t, ctx, r) = (self.t(), ui.ctx().clone(), ui.max_rect());
        // La barra propia mueve y maximiza la ventana, como la del sistema.
        let fondo = ui.interact(r, ui.scope_id().with("mover"), Sense::click_and_drag());
        let maximizada = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if fondo.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if fondo.double_clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximizada));
        }
        ui.horizontal_centered(|ui| {
            let (l, _) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
            iconos::logo(ui, l.center(), 28.0);
            if icono(
                ui,
                t,
                "guardar",
                "Guardar (Ctrl+S). Con otro nombre: Ctrl+Mayús+S",
                false,
                28.0,
            )
            .clicked()
            {
                self.guardar(false);
            }
            if icono(ui, t, "abrir", "Abrir un proyecto (Ctrl+O)", false, 28.0).clicked() {
                self.pedir(&ctx, Accion::Abrir(None));
            }
            let exportar = icono(ui, t, "exportar", "Exportar", false, 28.0);
            egui::Popup::menu(&exportar).show(|ui| {
                for s in Salidas::TODAS {
                    if ui.button(s.nombre()).on_hover_text(s.ayuda()).clicked() {
                        self.exportar(s);
                    }
                }
            });
            for (clave, nombre, adelante) in [
                ("deshacer", "Deshacer (Ctrl+Z)", false),
                ("rehacer", "Rehacer (Ctrl+Y)", true),
            ] {
                let hay = self.archivo.historial.puede(adelante);
                let b = ui
                    .add_enabled_ui(hay, |ui| icono(ui, t, clave, nombre, false, 28.0))
                    .inner;
                if b.clicked() {
                    self.deshacer(adelante);
                }
            }
            self.historial(ui);
            ui.label(RichText::new(&self.p.nombre).font(semi(13.0)));
            if self.archivo.con_cambios(&self.p.estado()) {
                ui.label(RichText::new("Sin guardar").color(t.texto_3));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icono(ui, t, "cerrar", "Cerrar", false, 30.0).clicked() {
                    self.pedir(&ctx, Accion::Cerrar);
                }
                if icono(ui, t, "maximizar", "Maximizar", false, 30.0).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximizada));
                }
                if icono(ui, t, "minimizar", "Minimizar", false, 30.0).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
                separador(ui, t);
                let tema = if self.oscuro { "Tema claro" } else { "Tema oscuro" };
                if icono(ui, t, "contraste", tema, false, 30.0).clicked() {
                    self.cambiar_tema(&ctx);
                }
                let atajos = "F encuadra. La rueda acerca. Arrastrar desplaza la planta o gira el 3D.";
                icono(ui, t, "ayuda", atajos, false, 30.0);
            });
        });
        // Etapas centradas en la ventana, no en el espacio que sobra.
        let ancho = 512.0;
        let centro = Rect::from_center_size(pos2(r.center().x, r.center().y), vec2(ancho, 34.0));
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(centro)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                grupo(ui, t, |ui| {
                    for (i, nombre) in ETAPAS.iter().enumerate() {
                        if etapa(ui, t, nombre, self.etapa == i).clicked() {
                            self.ir_a(i);
                        }
                    }
                });
            },
        );
    }

    /// Lista de lo que se hizo; tocar un paso lleva a ese momento.
    fn historial(&mut self, ui: &mut Ui) {
        let t = self.t();
        let boton = icono(ui, t, "historial", "Ver qué se hizo", false, 28.0);
        let mut ir = None;
        egui::Popup::menu(&boton).width(300.0).show(|ui| {
            egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                let h = &self.archivo.historial;
                let nombres: Vec<&str> = h.nombres().collect();
                // Arriba lo último.
                for (i, nombre) in nombres.iter().enumerate().rev() {
                    let nombre = if i == 0 { "Al principio" } else { nombre };
                    let mut texto = RichText::new(nombre);
                    if i > h.actual() {
                        texto = texto.color(t.texto_3);
                    }
                    if ui.selectable_label(i == h.actual(), texto).clicked() {
                        ir = Some(i);
                    }
                }
            });
        });
        if let Some(e) = ir.and_then(|i| self.archivo.historial.ir(i)) {
            self.cambiar(e);
        }
    }

    fn cabecera(ui: &mut Ui, titulo: &str) {
        Frame::new()
            .inner_margin(Margin {
                left: 14,
                right: 12,
                top: 9,
                bottom: 7,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(titulo).font(semi(14.0)));
            });
    }

    /// Capas del proyecto. Es el único lugar donde se muestran y se ocultan.
    fn arbol(&mut self, ui: &mut Ui) {
        let t = self.t();
        ui.spacing_mut().item_spacing.y = 0.0;
        let planta = !self.en_3d;
        let (p, v, e) = (&self.p, &mut self.ver, &mut self.eleccion);
        let (mut tabla, mut elegir) = (None, false);
        let (mut agregar, mut comparar, mut trazar, mut traer) = (false, false, false, false);
        let mut delinear = false;
        let (mut entubar, mut traer_redes, mut elegida) = (false, false, None);
        let tenia_mapa = v.mapa;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            Frame::new().inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                let boton = egui::Button::new("Importar puntos…").min_size(vec2(ui.available_width(), 30.0));
                elegir = ui
                    .add(boton)
                    .on_hover_text(
                        "CSV, TXT, LandXML, DXF, SHP, GeoJSON, KML, KMZ, nubes LAS, LAZ y E57, y mediciones GSI, SDR y JobXML",
                    )
                    .clicked();
            });
            let n = |v: usize| num(v as f64, 0);
            titulo_grupo(ui, t, "Terreno natural");
            let elegido = matches!(e, Eleccion::Puntos(_));
            let capa = Some((&mut v.puntos, planta));
            if fila(ui, t, "puntos", "Puntos", &n(p.en_uso()), elegido, capa).clicked() {
                *e = Eleccion::Puntos(None);
                tabla = Some(0);
            }
            let cada = format!("cada {} m", corto(p.equidistancia));
            let son = |c: Clase| p.lineas.iter().filter(|l| l.clase == c).count();
            let breaklines = son(Clase::Breakline);
            let poligonos = p.lineas.len() - breaklines;
            for (clave, nombre, dato, que, capa) in [
                (
                    "tin",
                    "Triángulos",
                    n(p.tin.caras.len()),
                    Eleccion::Superficie,
                    (&mut v.triangulos, planta),
                ),
                (
                    "curvas",
                    "Curvas de nivel",
                    cada,
                    Eleccion::Curvas,
                    (&mut v.curvas, true),
                ),
                (
                    "breakline",
                    "Breaklines",
                    n(breaklines),
                    Eleccion::Breaklines,
                    (&mut v.breaklines, planta),
                ),
                (
                    "contorno",
                    "Contorno y huecos",
                    n(poligonos),
                    Eleccion::Contornos,
                    (&mut v.contornos, planta),
                ),
            ] {
                let elegida = *e == que || matches!(*e, Eleccion::Linea(i) if clase_de(p, i) == que);
                if fila(ui, t, clave, nombre, &dato, elegida, Some(capa)).clicked() {
                    *e = que;
                }
            }
            ui.add_space(6.0);
            titulo_grupo(ui, t, "Explanación");
            for (k, o) in p.plataformas.iter().enumerate() {
                let nivel = format!("cota {}", o.cota_escrita(2));
                // Un solo ojo para todas: van juntas en el dibujo.
                let capa = (k == 0).then_some((&mut v.plataforma, true));
                let elegida = *e == Eleccion::Plataforma(k);
                if fila(ui, t, "plataforma", &o.nombre, &nivel, elegida, capa).clicked() {
                    *e = Eleccion::Plataforma(k);
                }
            }
            if fila(ui, t, "plataforma", "Agregar plataforma", "", false, None).clicked() {
                agregar = true;
            }
            if !p.plataformas.is_empty() {
                let elegidas = *e == Eleccion::Diferencias;
                let capa = Some((&mut v.mapa, planta));
                if fila(ui, t, "mapa", "Corte y relleno", "", elegidas, capa).clicked() {
                    *e = Eleccion::Diferencias;
                    tabla = Some(2);
                }
            }
            ui.add_space(6.0);
            titulo_grupo(ui, t, "Caminos");
            for (k, (q, trazado)) in p.ejes.iter().zip(&p.trazados).enumerate() {
                let largo = format!("{} m", num(trazado.eje.largo(), 0));
                let capa = (k == 0).then_some((&mut v.ejes, true));
                if fila(ui, t, "eje", &q.nombre, &largo, *e == Eleccion::Eje(k), capa).clicked() {
                    *e = Eleccion::Eje(k);
                    tabla = Some(PERFIL);
                }
            }
            if fila(ui, t, "eje", "Dibujar un eje", "", false, None).clicked() {
                trazar = true;
            }
            if fila(ui, t, "abrir", "Traer de un LandXML…", "", false, None)
                .on_hover_text(TRAER_EJES)
                .clicked()
            {
                traer = true;
            }
            ui.add_space(6.0);
            titulo_grupo(ui, t, "Lotes");
            if p.lotes.vacio() {
                delinear = fila(
                    ui,
                    t,
                    "lotes",
                    "Dividir un terreno",
                    "",
                    matches!(e, Eleccion::Lote(_)),
                    None,
                )
                .clicked();
            } else {
                let cuantos = match p.lotes.nombres.len() {
                    1 => "1 lote".to_owned(),
                    c => format!("{} lotes", n(c)),
                };
                let elegidos = matches!(e, Eleccion::Lote(_));
                let capa = Some((&mut v.lotes, planta));
                delinear = fila(ui, t, "lotes", "Lotes", &cuantos, elegidos, capa).clicked();
            }
            ui.add_space(6.0);
            titulo_grupo(ui, t, "Redes");
            for (k, r) in p.redes.iter().enumerate() {
                let largo: f64 = (0..r.tubos.len()).map(|i| r.largo(i)).sum();
                let capa = (k == 0).then_some((&mut v.redes, planta));
                let largo = format!("{} m", num(largo, 0));
                if fila(ui, t, "redes", &r.nombre, &largo, *e == Eleccion::Red(k), capa).clicked() {
                    elegida = Some(k);
                }
            }
            entubar = fila(ui, t, "redes", "Trazar una red", "", false, None)
                .on_hover_text("Cloacal, pluvial, de agua potable o de incendio")
                .clicked();
            traer_redes = fila(ui, t, "abrir", "Traer de un LandXML…", "", false, None)
                .on_hover_text(redes::TRAER)
                .clicked();
            ui.add_space(6.0);
            titulo_grupo(ui, t, "Otro levantamiento");
            if let Some(c) = &p.comparado {
                let elegida = *e == Eleccion::Comparacion;
                let capa = Some((&mut v.comparacion, planta));
                if fila(ui, t, "mapa", &c.fuente.archivo, "", elegida, capa).clicked() {
                    *e = Eleccion::Comparacion;
                    v.comparacion = true;
                }
            } else if fila(ui, t, "abrir", "Comparar con otro…", "", false, None)
                .on_hover_text("Mide cuánta tierra se movió entre dos levantamientos de la misma obra")
                .clicked()
            {
                comparar = true;
            }
        });
        // Los dos mapas usan los mismos colores: se ve uno a la vez, el último que se pidió.
        if self.ver.mapa && self.ver.comparacion {
            (self.ver.mapa, self.ver.comparacion) = (!tenia_mapa, tenia_mapa);
        }
        if let Some(i) = tabla {
            self.tabla = i;
        }
        if comparar {
            self.comparar();
        }
        if trazar {
            self.ir_a(CAMINOS);
            self.empezar(Que::Eje);
        }
        if delinear {
            self.en_3d = false;
            let k = match self.eleccion {
                Eleccion::Lote(k) => k,
                _ => 0,
            };
            self.ir_a(LOTEAR);
            self.eleccion = Eleccion::Lote(k);
        }
        if traer {
            self.traer_ejes();
        }
        if let Some(k) = elegida {
            self.elegir_red(k, Elegido::Nada);
        }
        if entubar {
            // El panel ofrece las cuatro clases.
            self.ir_a(REDES);
            self.eleccion = Eleccion::Red(self.p.redes.len());
        }
        if traer_redes {
            self.traer_redes();
        }
        if agregar {
            self.agregar_plataforma();
        }
        if elegir {
            let ctx = ui.ctx().clone();
            self.pedir(&ctx, Accion::Importar(None));
        }
    }

    fn traer_ejes(&mut self) {
        let Some(ruta) = archivo::elegir_ejes() else { return };
        let habia = self.p.ejes.len();
        let traidos = std::fs::read(&ruta)
            .map_err(|e| format!("No pude leer {}: {e}", ruta.display()))
            .and_then(|d| self.p.traer_ejes(&anahi_formato::decodificar(&d)));
        match traidos {
            Ok(r) => {
                self.ver.ejes = true;
                self.ir_a(CAMINOS);
                self.eleccion = Eleccion::Eje(habia);
                if !r.avisos.is_empty() {
                    self.aviso = Some(("Ejes traídos, con algo para revisar", r.avisos.join("\n")));
                }
            }
            Err(e) => self.aviso = Some(("No se pudieron traer los ejes", e)),
        }
    }

    fn traer_redes(&mut self) {
        let Some(ruta) = archivo::elegir_redes() else { return };
        let traidas = std::fs::read(&ruta)
            .map_err(|e| format!("No pude leer {}: {e}", ruta.display()))
            .and_then(|d| self.p.traer_redes(&anahi_formato::decodificar(&d)));
        match traidas {
            Ok((v, avisos)) => {
                let primera = self.p.redes.len();
                self.ir_a(REDES);
                self.cambiar_redes(v, Elegido::Nada);
                self.eleccion = Eleccion::Red(primera);
                self.corregir_red();
                if !avisos.is_empty() {
                    self.aviso = Some(("Redes traídas, con algo para revisar", avisos.join("\n")));
                }
            }
            Err(e) => self.aviso = Some(("No se pudieron traer las redes", e)),
        }
    }

    fn traer_parcelas(&mut self) {
        let Some(ruta) = archivo::elegir_parcelas() else { return };
        match self.p.traer_parcelas(&ruta) {
            Ok(t) => {
                let primero = self.p.lotes.nombres.len();
                let v = t.lotes.red.poligono(primero);
                self.cambiar_lotes(t.lotes, primero);
                self.camara.centro = anahi_parcelas::centro(&v);
                self.camara.encuadrada = false;
                if !t.avisos.is_empty() {
                    self.aviso = Some(("Lotes traídos, con algo para revisar", t.avisos.join("\n")));
                }
            }
            Err(e) => self.aviso = Some(("No se pudieron traer los lotes", e)),
        }
    }

    fn agregar_plataforma(&mut self) {
        let v = self.p.rectangulo_nuevo(self.camara.centro);
        match self.p.agregar_plataforma(v) {
            Ok(k) => {
                if k == 0 {
                    self.seccion = self.p.seccion_inicial();
                }
                self.ir_a(1);
                self.eleccion = Eleccion::Plataforma(k);
            }
            Err(e) => self.aviso = Some(("No se pudo agregar la plataforma", e)),
        }
    }

    fn borrar_plataforma(&mut self, k: usize) {
        let mut v = self.p.plataformas.clone();
        v.remove(k);
        self.cambiar_plataformas(v);
    }

    /// Mueve solo esa plataforma hasta que el corte de toda la obra alcance para el relleno.
    fn equilibrar(&mut self, k: usize) {
        let factor = self.p.factores.compactacion;
        match anahi_geom::equilibrio(&self.p.tin, &self.p.formas(), k, factor) {
            Some(z) => {
                let mut v = self.p.plataformas.clone();
                v[k].forma.cota = (z * 1000.0).round() / 1000.0;
                self.cambiar_plataformas(v);
            }
            None => {
                self.rechazo = Some("Con las otras plataformas así, ninguna cota de esta equilibra la obra.".to_owned())
            }
        }
    }

    fn propiedades(&mut self, ui: &mut Ui) {
        let t = self.t();
        let titulo = match self.eleccion {
            Eleccion::Puntos(Some(i)) => format!("Punto {}", self.p.fichas[i].nombre),
            Eleccion::Puntos(None) => "Puntos".to_owned(),
            Eleccion::Superficie => "Triángulos".to_owned(),
            Eleccion::Curvas => "Curvas de nivel".to_owned(),
            Eleccion::Breaklines => "Breaklines".to_owned(),
            Eleccion::Contornos => "Contorno y huecos".to_owned(),
            Eleccion::Linea(i) => match self.p.lineas[i].clase {
                Clase::Breakline => "Breakline",
                Clase::Contorno => "Contorno",
                Clase::Hueco => "Hueco",
            }
            .to_owned(),
            Eleccion::Plataforma(k) => match self.p.plataformas.get(k) {
                Some(o) if o.nombre.starts_with("Rampa") => o.nombre.clone(),
                Some(o) => format!("Plataforma {}", o.nombre),
                None => "Explanación".to_owned(),
            },
            Eleccion::Eje(k) => (self.p.ejes.get(k)).map_or_else(|| "Caminos".to_owned(), |e| e.nombre.clone()),
            Eleccion::Lote(k) => (self.p.lotes.nombres.get(k)).map_or_else(|| "Lotes".to_owned(), Clone::clone),
            Eleccion::Red(k) => (self.p.redes.get(k)).map_or_else(|| "Redes".to_owned(), |r| r.nombre.clone()),
            Eleccion::Diferencias => "Corte y relleno".to_owned(),
            Eleccion::Comparacion => "Movido entre levantamientos".to_owned(),
            Eleccion::Memoria => "Memoria".to_owned(),
            Eleccion::Codigos => "Unir por código".to_owned(),
            Eleccion::Calculos => "Cálculos con puntos".to_owned(),
        };
        Self::cabecera(ui, &titulo);
        let (mut curvas, mut limite, mut agregar) = (false, false, false);
        let (mut pedido, mut unir, mut calcular) = (None, false, false);
        let rechazo = self.rechazo.clone();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            Frame::new()
                .inner_margin(Margin {
                    left: 14,
                    right: 12,
                    top: 0,
                    bottom: 10,
                })
                .show(ui, |ui| {
                    ui.spacing_mut().interact_size.y = 22.0;
                    let grupo = |ui: &mut Ui, s: &str| {
                        ui.add_space(4.0);
                        ui.label(RichText::new(s).font(media(12.0)).color(t.texto_3));
                    };
                    let p = &mut self.p;
                    match self.eleccion {
                        Eleccion::Puntos(Some(i)) => {
                            let (q, f) = (p.puntos[i], &p.fichas[i]);
                            dato(ui, t, "Norte", &num(p.origen[1] + q.y, 3));
                            dato(ui, t, "Este", &num(p.origen[0] + q.x, 3));
                            pedido = self.retoques.cota(ui, t, p, i).map(|e| Pedido::Estado(Box::new(e)));
                            dato(ui, t, "Código", &f.codigo);
                            if let Some(d) = self.biblioteca.descripcion(&f.codigo) {
                                dato(ui, t, "Es", d);
                            }
                            ui.add_space(6.0);
                            let texto = if p.usado[i] {
                                "No usar este punto"
                            } else {
                                "Volver a usarlo"
                            };
                            if ui.button(texto).clicked() {
                                pedido = Some(Pedido::Alternar(i));
                            }
                        }
                        Eleccion::Puntos(None) => {
                            dato(ui, t, "En uso", &num(p.en_uso() as f64, 0));
                            dato(ui, t, "Sin usar", &num(p.excluidos.len() as f64, 0));
                            if !p.edicion.simplificados.is_empty() {
                                dato(ui, t, "Simplificados", &num(p.edicion.simplificados.len() as f64, 0));
                            }
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                if ui.button("Agregar un punto").clicked() {
                                    pedido = Some(Pedido::Dibujar(Que::Punto));
                                }
                                calcular = ui
                                    .button("Calcular…")
                                    .on_hover_text("Distancia, rumbo, intersecciones y cotas entre puntos")
                                    .clicked();
                            });
                            grupo(ui, "Buscar puntos");
                            let filtro = (&mut self.filtro, &mut self.cotas_filtro, &self.filtrados);
                            if let Some(b) = buscar_puntos(ui, t, p, filtro) {
                                pedido = Some(b);
                            }
                            grupo(ui, "Cotas del GPS");
                            match self.retoques.geoide(ui, t, p) {
                                Some(Ok(e)) => pedido = Some(Pedido::Estado(Box::new(e))),
                                Some(Err(e)) => self.aviso = Some(("No se pudieron pasar las cotas", e)),
                                None => {}
                            }
                        }
                        Eleccion::Superficie => {
                            let e = p.resumen;
                            dato(ui, t, "Cantidad", &num(p.tin.caras.len() as f64, 0));
                            dato(ui, t, "Área en planta", &format!("{} m²", num(e.area, 0)));
                            dato(ui, t, "Área real", &format!("{} m²", num(e.area_real, 0)));
                            let pendiente = |v: f64| format!("{} %", num(v * 100.0, 1));
                            dato(ui, t, "Pend. media", &pendiente(e.pendiente_media));
                            dato(ui, t, "Pend. máxima", &pendiente(e.pendiente_maxima));
                            dato(ui, t, "Cota mínima", &format!("{} m", num(p.cota_min, 2)));
                            dato(ui, t, "Cota máxima", &format!("{} m", num(p.cota_max, 2)));
                            dato(ui, t, "Desnivel", &format!("{} m", num(p.cota_max - p.cota_min, 2)));
                            ui.horizontal(|ui| {
                                etiqueta(ui, t, "Color por");
                                let nombre = Color::TODOS.iter().find(|(c, _)| *c == self.ver.color);
                                egui::ComboBox::from_id_salt("color")
                                    .width(130.0)
                                    .selected_text(nombre.map_or("", |(_, n)| n))
                                    .show_ui(ui, |ui| {
                                        for (c, n) in Color::TODOS {
                                            if ui.selectable_value(&mut self.ver.color, c, n).changed() {
                                                self.en_3d = false;
                                            }
                                        }
                                    });
                            });
                            grupo(ui, "Borde del terreno");
                            let mut con_limite = p.lado_maximo.is_some();
                            if ui.checkbox(&mut con_limite, "Quitar triángulos largos").changed() {
                                p.lado_maximo = con_limite.then_some(lado_propuesto(&p.tin));
                                limite = true;
                            }
                            if let Some(l) = &mut p.lado_maximo {
                                limite |= campo(ui, t, "Lado máximo", l, " m", 1.0..=5000.0, 0.5);
                            }
                            grupo(ui, "Agua");
                            ui.horizontal(|ui| {
                                for (texto, que) in [("Seguir el agua", Que::Gota), ("Marcar una cuenca", Que::Cuenca)] {
                                    if ui.button(texto).clicked() {
                                        pedido = Some(Pedido::Dibujar(que));
                                    }
                                }
                            });
                            self.agua.mostrar(ui, t);
                            grupo(ui, "Corregir a mano");
                            ui.horizontal(|ui| {
                                for (texto, que) in [("Voltear lados", Que::Lado), ("Suavizar una zona", Que::Suavizar)] {
                                    if ui.button(texto).clicked() {
                                        pedido = Some(Pedido::Dibujar(que));
                                    }
                                }
                            });
                            let subido = self.retoques.subir(ui, t, p);
                            grupo(ui, "Simplificar");
                            let simple = self.retoques.simplificar(ui, t, p);
                            match simple.or(subido.map(Ok)) {
                                Some(Ok(e)) => pedido = Some(Pedido::Estado(Box::new(e))),
                                Some(Err(e)) => self.aviso = Some(("No se pudo simplificar", e)),
                                None => {}
                            }
                        }
                        Eleccion::Curvas => {
                            ui.horizontal(|ui| {
                                etiqueta(ui, t, "Equidistancia");
                                egui::ComboBox::from_id_salt("equidistancia")
                                    .width(110.0)
                                    .selected_text(format!("{} m", corto(p.equidistancia)))
                                    .show_ui(ui, |ui| {
                                        for e in EQUIDISTANCIAS {
                                            let texto = format!("{} m", corto(e));
                                            curvas |= ui.selectable_value(&mut p.equidistancia, e, texto).changed();
                                        }
                                    });
                            });
                            dato(ui, t, "Maestras", &format!("cada {} m", corto(5.0 * p.equidistancia)));
                            dato(ui, t, "Cotas", &num(p.curvas.len() as f64, 0));
                            ui.checkbox(&mut self.ver.redondas, "Redondear al dibujar")
                                .on_hover_text("Solo cambia cómo se ven acá. Lo que se exporta sigue siendo la curva exacta.");
                        }
                        Eleccion::Breaklines => {
                            let nota = "Marcan bordes, cunetas y pies de talud: ningún triángulo las cruza.";
                            ui.label(RichText::new(nota).color(t.texto_3));
                            let l = (0..p.lineas.len()).filter(|i| p.lineas[*i].clase == Clase::Breakline);
                            let largo: f64 = l.map(|i| largo(&p.trazos[i])).sum();
                            dato(ui, t, "Largo total", &format!("{} m", num(largo, 1)));
                            if ui.button("Dibujar una breakline").clicked() {
                                pedido = Some(Pedido::Dibujar(Que::Linea(Clase::Breakline)));
                            }
                            unir = ui
                                .button("Unir puntos por código…")
                                .on_hover_text("Arma las líneas solas con los códigos que anotaste en el campo")
                                .clicked();
                            if !p.cruces.is_empty() {
                                grupo(ui, "Cruces con cotas distintas");
                                let nota = "En cada cruce la superficie usa el promedio. Tocá uno para verlo.";
                                ui.label(RichText::new(nota).color(t.texto_3));
                                for c in &p.cruces {
                                    let texto = format!("Difieren {} m", num(c.diferencia, 2));
                                    if ui.button(texto).clicked() {
                                        pedido = Some(Pedido::Mirar(c.lugar));
                                    }
                                }
                            }
                        }
                        Eleccion::Contornos => {
                            let nota = "El contorno dice hasta dónde llega el terreno. Un hueco saca una zona de adentro, como un edificio.";
                            ui.label(RichText::new(nota).color(t.texto_3));
                            ui.add_space(4.0);
                            for (texto, clase) in [
                                ("Dibujar un contorno", Clase::Contorno),
                                ("Dibujar un hueco", Clase::Hueco),
                            ] {
                                if ui.button(texto).clicked() {
                                    pedido = Some(Pedido::Dibujar(Que::Linea(clase)));
                                }
                            }
                        }
                        Eleccion::Linea(i) => pedido = editar_linea(ui, t, p, i),
                        Eleccion::Plataforma(_) | Eleccion::Diferencias if p.plataformas.is_empty() => {
                            ui.label(RichText::new("Este terreno todavía no tiene plataformas.").color(t.texto_2));
                            ui.add_space(6.0);
                            agregar = ui.button("Agregar un rectángulo").clicked();
                            if ui.button("Dibujar un polígono").clicked() {
                                pedido = Some(Pedido::Dibujar(Que::Plataforma));
                            }
                        }
                        Eleccion::Plataforma(k) => pedido = editar_plataforma(ui, t, p, k, rechazo.as_deref()),
                        Eleccion::Eje(_) if p.ejes.is_empty() => {
                            ui.label(RichText::new("Todavía no hay ningún eje.").color(t.texto_2));
                            if ui.button("Dibujar un eje").clicked() {
                                pedido = Some(Pedido::Dibujar(Que::Eje));
                            }
                            if ui.button("Traer de un LandXML…").on_hover_text(TRAER_EJES).clicked() {
                                pedido = Some(Pedido::TraerEjes);
                            }
                            let nota = "Marcás sus vértices en la planta y Solum propone las curvas. Después ves el perfil del terreno, armás la rasante y cortás secciones.";
                            ui.label(RichText::new(nota).color(t.texto_3));
                        }
                        Eleccion::Eje(k) => pedido = camino::editar(ui, t, p, k, rechazo.as_deref()).map(Pedido::Camino),
                        Eleccion::Lote(k) => {
                            let rechazo = rechazo.as_deref();
                            pedido = if k < p.lotes.nombres.len() {
                                lotes::editar(ui, t, p, k, &mut self.lotes, rechazo)
                            } else {
                                lotes::empezar(ui, t, p, &mut self.lotes, rechazo)
                            }
                            .map(Pedido::Lote);
                            self.trazos = self.lotes.titulo.as_ref().map_or_else(Vec::new, |q| q.vista(p));
                        }
                        Eleccion::Red(k) => {
                            let rechazo = rechazo.as_deref();
                            pedido = if k < p.redes.len() {
                                redes::editar(ui, t, p, k, &mut self.redes, rechazo)
                            } else {
                                redes::empezar(ui, t, &mut self.redes, rechazo)
                            }
                            .map(Pedido::Red);
                        }
                        Eleccion::Comparacion => pedido = comparacion(ui, t, p),
                        Eleccion::Memoria => pedido = memoria(ui, t, p),
                        Eleccion::Codigos => {
                            let (a, _) = self.propuesta.get_or_insert_with(|| proponer(p, &mut self.biblioteca));
                            let (cambio, crear) = a.mostrar(ui, t, &mut self.biblioteca);
                            if crear {
                                pedido = Some(Pedido::Lineas([&p.lineas[..], &a.lineas].concat()));
                            }
                            if cambio || crear {
                                self.propuesta = None;
                            }
                        }
                        Eleccion::Calculos => {
                            let s = self.calculos.mostrar(ui, t, p);
                            self.trazos = s.trazos;
                            pedido = s.agregar.map(Pedido::Punto);
                        }
                        Eleccion::Diferencias => {
                            volumenes(ui, t, p, None);
                            grupo(ui, "Factores");
                            let f = &mut p.factores;
                            campo(ui, t, "Esponjamiento", &mut f.esponjamiento, "", 1.0..=2.5, 0.01)
                                .then(|| ui.ctx().request_repaint());
                            campo(ui, t, "Compactación", &mut f.compactacion, "", 0.5..=2.0, 0.01)
                                .then(|| ui.ctx().request_repaint());
                            let nota = "Esponjamiento: m³ sueltos de cada m³ cortado. Compactación: m³ de corte que pide cada m³ de relleno.";
                            ui.label(RichText::new(nota).color(t.texto_3));
                            grupo(ui, "Altura máxima");
                            dato(ui, t, "Corte", &format!("{} m", num(p.alturas[0], 2)));
                            dato(ui, t, "Relleno", &format!("{} m", num(p.alturas[1], 2)));
                            grupo(ui, "Superficie final");
                            if ui.button("Usarla como terreno").clicked() {
                                pedido = Some(Pedido::Terminar);
                            }
                            let nota = "Abre un proyecto nuevo donde el diseño ya es parte del terreno, para seguir con otra etapa.";
                            ui.label(RichText::new(nota).color(t.texto_3));
                        }
                    }
                });
        });
        if let Some(i) = recien_abierto(ui.ctx()).and_then(dibujo_de) {
            self.tabla = i;
        }
        if calcular {
            self.en_3d = false;
            self.eleccion = Eleccion::Calculos;
        }
        if !matches!(self.eleccion, Eleccion::Calculos | Eleccion::Lote(_)) {
            self.trazos.clear();
        }
        if unir {
            self.unir_por_codigo();
        }
        let vieja = |(a, _): &(Propuesta, _)| a.version != self.p.version;
        if self.eleccion != Eleccion::Codigos || self.propuesta.as_ref().is_some_and(vieja) {
            self.propuesta = None;
        }
        if curvas {
            self.p.trazar_curvas();
        }
        if limite {
            self.p.limitar();
        }
        match pedido {
            Some(Pedido::Alternar(i)) => {
                self.cambiar(self.p.usar(&[i], !self.p.usado[i]));
            }
            Some(Pedido::Dibujar(que)) => self.empezar(que),
            Some(Pedido::Estado(e)) => {
                self.cambiar(*e);
            }
            Some(Pedido::Punto(p)) => self.agregar_punto(p),
            Some(Pedido::Memoria) => self.exportar(Salidas::Memoria),
            Some(Pedido::Laminas) => self.exportar(Salidas::Laminas),
            Some(Pedido::Mirar(lugar)) => {
                self.en_3d = false;
                self.ver.breaklines = true;
                self.camara.centro = lugar;
                self.camara.escala = self.camara.escala.max(24.0);
                self.camara.encuadrada = false;
            }
            Some(Pedido::Lineas(l)) => {
                self.cambiar_lineas(l);
            }
            Some(Pedido::Plataformas(v)) => self.cambiar_plataformas(v),
            Some(Pedido::Camino(camino::Pedido::Ejes(v))) => self.cambiar_ejes(v),
            Some(Pedido::Camino(camino::Pedido::Borrar(k))) => self.borrar_eje(k),
            Some(Pedido::Lote(lotes::Pedido::Poner(l, k))) => self.cambiar_lotes(l, k),
            Some(Pedido::Lote(lotes::Pedido::Rechazo(e))) => self.rechazo = Some(e),
            Some(Pedido::Lote(lotes::Pedido::Mirar(lugar))) => {
                self.camara.centro = lugar;
                self.camara.encuadrada = false;
            }
            Some(Pedido::Lote(lotes::Pedido::Traer)) => self.traer_parcelas(),
            Some(Pedido::Lote(lotes::Pedido::Dibujar(que))) => self.empezar(que),
            Some(Pedido::Red(redes::Pedido::Poner(v, e))) => self.cambiar_redes(v, e),
            Some(Pedido::Red(redes::Pedido::Rechazo(e))) => self.rechazo = Some(e),
            Some(Pedido::Red(redes::Pedido::Traer)) => self.traer_redes(),
            Some(Pedido::Red(redes::Pedido::Elegir(e))) => self.redes.elegido = e,
            Some(Pedido::Red(redes::Pedido::Trazar(nueva))) => {
                self.redes.nueva = nueva;
                self.empezar(Que::Red);
            }
            Some(Pedido::BorrarPlataforma(k)) => self.borrar_plataforma(k),
            Some(Pedido::Terminar) => {
                let ctx = ui.ctx().clone();
                self.pedir(&ctx, Accion::Terminar);
            }
            Some(Pedido::Comparar) => self.comparar(),
            Some(Pedido::TraerEjes) => self.traer_ejes(),
            Some(Pedido::QuitarComparado) => {
                self.cambiar(Estado {
                    comparado: None,
                    ..self.p.estado()
                });
            }
            Some(Pedido::Equilibrar(k)) => self.equilibrar(k),
            Some(Pedido::Rampa(k, lado, ancho, pendiente)) => match self.p.agregar_rampa(k, lado, ancho, pendiente) {
                Ok(k) => {
                    self.rechazo = None;
                    self.eleccion = Eleccion::Plataforma(k);
                }
                Err(e) => self.rechazo = Some(e),
            },
            Some(Pedido::Borrar(i)) => self.borrar_linea(i),
            Some(Pedido::Filtrar) => self.filtrar(),
            Some(Pedido::Limpiar) => self.limpiar_filtro(),
            Some(Pedido::UsarFiltrados(si)) => self.usar_filtrados(si),
            None => {}
        }
        if agregar {
            self.agregar_plataforma();
        }
    }

    fn tablas(&mut self, ui: &mut Ui) {
        let t = self.t();
        if let Eleccion::Eje(k) = self.eleccion
            && k != self.eje
        {
            (self.eje, self.seccion_de_eje, self.vista_perfil) = (k, None, None);
        }
        self.eje = self.eje.min(self.p.ejes.len().saturating_sub(1));
        Frame::new()
            .inner_margin(Margin {
                left: 14,
                right: 14,
                top: 4,
                bottom: 0,
            })
            .show(ui, |ui| {
                // Si no entran en un renglón siguen abajo: estirar el panel cortaría el dibujo.
                let r = ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 20.0;
                    let con_eje = self.etapa == CAMINOS || !self.p.ejes.is_empty();
                    let con_lotes = !self.p.lotes.vacio();
                    let con_redes = self.etapa == REDES || !self.p.redes.is_empty();
                    let con_plataforma = !self.p.plataformas.is_empty();
                    if (self.tabla == LOTES && !con_lotes) || (self.tabla > LOTES && !con_redes) {
                        self.tabla = 0;
                    }
                    if self.tabla == PLATAFORMA && !con_plataforma {
                        self.tabla = 1;
                    }
                    for (i, n) in TABLAS.iter().enumerate() {
                        let va = match i {
                            PLATAFORMA => con_plataforma,
                            LOTES => con_lotes,
                            TUBOS.. => con_redes,
                            PERFIL.. => con_eje,
                            _ => true,
                        };
                        if va && pestana(ui, t, n, self.tabla == i).clicked() {
                            self.tabla = i;
                            // Su grupo se abre también, así los dos muestran lo mismo.
                            match i {
                                PERFIL => abrir(ui.ctx(), "Rasante"),
                                TIPO => abrir(ui.ctx(), "Sección tipo"),
                                _ => {}
                            }
                        }
                    }
                    let n = match self.tabla {
                        0 => {
                            let n = |v: usize| num(v as f64, 0);
                            let total = self.p.puntos.len();
                            match &self.filtrados {
                                Some(f) => format!("{} de {} puntos", n(f.len()), n(total)),
                                None => format!("{} puntos", n(total)),
                            }
                        }
                        1 => self.resumen_seccion(),
                        PLATAFORMA => (self.p.plataformas.get(self.plataforma()))
                            .map_or_else(String::new, |o| format!("{}, por el medio y a lo largo", o.nombre)),
                        PERFIL..LOTES => self.p.ejes.get(self.eje).map_or_else(String::new, |e| e.nombre.clone()),
                        LOTES => format!("{} m² en total", num(self.p.lotes.red.total(), 2)),
                        TUBOS | PERFIL_RED => {
                            (self.p.redes.get(self.red())).map_or_else(String::new, |r| r.nombre.clone())
                        }
                        _ if self.p.plataformas.is_empty() => String::new(),
                        _ => "Volumen exacto entre superficies".to_owned(),
                    };
                    (n, ui.cursor().left())
                });
                let (n, fin) = r.inner;
                let gal = ui.painter().layout_no_wrap(n, letra(13.0), t.texto_2);
                let lugar = pos2(
                    ui.max_rect().right() - gal.size().x,
                    r.response.rect.top() + 15.0 - gal.size().y / 2.0,
                );
                if r.response.rect.height() < 40.0 && lugar.x > fin {
                    ui.painter().galley(lugar, gal, t.texto_2);
                }
            });
        let y = ui.cursor().top() - 3.0;
        ui.painter()
            .hline(ui.max_rect().x_range(), y, Stroke::new(1.0, t.borde));
        (self.marca, self.marca_eje) = (None, None);
        match self.tabla {
            PLATAFORMA => self.corte_de_plataforma(ui),
            PERFIL => self.perfil_de_eje(ui),
            TIPO => self.seccion_tipo(ui),
            SECCIONES => self.secciones_de_eje(ui),
            MASAS => self.masas_de_eje(ui),
            LOTES => self.lotes(ui),
            TUBOS => self.tabla_tubos(ui),
            PERFIL_RED => self.perfil_de_red(ui),
            0 => self.tabla_puntos(ui),
            1 => {
                let [a, b] = self.seccion;
                let largo = (b[0] - a[0]).hypot(b[1] - a[1]);
                let v = self.visibles();
                let (diseno, nombres) = if v.comparacion {
                    (true, ["Antes", "Después"])
                } else {
                    (v.plataforma || v.mapa, ["Terreno natural", "Superficie final"])
                };
                let m = self.p.seccion(self.seccion, v.comparacion);
                let tubos = self.p.tubos_cortados(self.seccion);
                let puntas = seccion::Puntas {
                    nombres: ["A", "A′"],
                    desde: 0.0,
                };
                let d = seccion::mostrar(ui, t, &m, largo, diseno, nombres, &puntas, (&self.p, &tubos));
                self.marca = d.and_then(|d| d.marca);
            }
            _ => self.tabla_volumenes(ui),
        }
    }

    /// Largo, desnivel y pendiente media del terreno entre los extremos de la sección.
    fn resumen_seccion(&self) -> String {
        let [a, b] = self.seccion;
        let largo = (b[0] - a[0]).hypot(b[1] - a[1]);
        let z = |q: [f64; 2]| self.p.tin.cota(q[0], q[1]);
        match (z(a), z(b)) {
            (Some(za), Some(zb)) if largo > 0.0 => format!(
                "Largo {} m · Desnivel {} m · Pendiente media {} %",
                num(largo, 2),
                con_signo(zb - za, 2),
                con_signo((zb - za) / largo * 100.0, 1)
            ),
            _ => format!("Largo {} m", num(largo, 2)),
        }
    }

    fn tabla_puntos(&mut self, ui: &mut Ui) {
        let t = self.t();
        let elegido = match self.eleccion {
            Eleccion::Puntos(i) => i,
            _ => None,
        };
        let (p, filtrados) = (&self.p, self.filtrados.as_deref());
        let todos = p.excluidos.is_empty() && p.edicion.simplificados.is_empty();
        // La de uso solo si hay algo que decir.
        let columnas = ["Punto", "Norte (m)", "Este (m)", "Cota (m)", "Código", "Uso"];
        // Con filtro, la fila y el punto no coinciden.
        let punto = |fila: usize| filtrados.map_or(fila, |f| f[fila]);
        let fila = |i: usize| match filtrados {
            Some(f) => f.binary_search(&i).ok(),
            None => Some(i),
        };
        let clic = tabla(
            ui,
            t,
            &columnas[..columnas.len() - usize::from(todos)],
            filtrados.map_or(p.puntos.len(), <[usize]>::len),
            elegido.and_then(fila),
            self.ir_a_fila.take().and_then(fila),
            |k| {
                let i = punto(k);
                let (q, f) = (p.puntos[i], &p.fichas[i]);
                let mut celdas = vec![
                    f.nombre.clone(),
                    num(p.origen[1] + q.y, 3),
                    num(p.origen[0] + q.x, 3),
                    num(q.z, 3),
                    f.codigo.clone(),
                ];
                if !todos {
                    let uso = match (p.usado[i], p.a_la_vista(i)) {
                        (true, _) => "",
                        (_, true) => "Sin usar",
                        _ => "Simplificado",
                    };
                    celdas.push(uso.to_owned());
                }
                celdas
            },
        );
        let clic = clic.map(|k| (punto(k), p.puntos[punto(k)]));
        if let Some((i, q)) = clic {
            if self.eleccion == Eleccion::Calculos {
                self.calculos.tomar(&self.p, i);
                return;
            }
            self.eleccion = Eleccion::Puntos(Some(i));
            self.ver.puntos = true;
            self.camara.centro = [q.x, q.y];
            self.camara.escala = self.camara.escala.max(24.0);
            self.camara.encuadrada = false;
        }
    }

    fn tabla_volumenes(&mut self, ui: &mut Ui) {
        let t = self.t();
        let columnas = [
            "Parte",
            "Cota (m)",
            "Área (m²)",
            "Corte (m³)",
            "Relleno (m³)",
            "Corte suelto (m³)",
            "Corte para relleno (m³)",
            "Sobra o falta (m³)",
        ];
        // La grilla tarda más que el exacto: mientras se arrastra, espera.
        let quieto = !ui.input(|i| i.pointer.any_down());
        let control = if quieto { self.p.control() } else { None };
        let p = &self.p;
        let n = p.plataformas.len();
        let numeros = |v: anahi_geom::Volumen| {
            let m = p.movimiento(v);
            [
                num(m.corte, 1),
                num(m.relleno, 1),
                num(m.corte_suelto, 1),
                num(m.corte_para_relleno, 1),
                con_signo(m.neto, 1),
            ]
        };
        let elegida = match self.eleccion {
            Eleccion::Plataforma(k) => Some(k),
            _ => None,
        };
        // Plataformas, lo que comparten con los caminos, los caminos, el total y el control.
        let con_nombre = |nombre: &str| [nombre.to_owned(), String::new(), String::new()];
        let mut filas: Vec<([String; 3], [String; 5])> = (p.plataformas.iter().enumerate())
            .map(|(i, o)| {
                let f = &o.forma;
                let v = p.explanacion.volumenes.get(i).copied().unwrap_or_default();
                ([o.nombre.clone(), o.cota_escrita(2), num(f.area(), 1)], numeros(v))
            })
            .collect();
        if let Some(c) = &p.conjunto {
            if c.comun != anahi_geom::Volumen::default() {
                let quita = numeros(anahi_geom::Volumen {
                    corte: -c.comun.corte,
                    relleno: -c.comun.relleno,
                });
                filas.push((con_nombre("En común"), quita));
            }
            let caminos = p.ejes.iter().zip(&c.caminos);
            filas.extend(caminos.filter_map(|(e, v)| Some((con_nombre(&e.nombre), numeros((*v)?)))));
        }
        if !filas.is_empty() {
            let area: f64 = p.plataformas.iter().map(|o| o.forma.area()).sum();
            let area = if n > 0 { num(area, 1) } else { String::new() };
            let total = p.conjunto.as_ref().map_or_else(|| p.volumen(), |c| c.total);
            filas.push((["Total".to_owned(), String::new(), area], numeros(total)));
        }
        if n > 0 {
            let paso = control.map_or_else(String::new, |c| format!("celda {} m", num(c.paso, 2)));
            // La grilla controla las plataformas solas, sin los caminos.
            let de = if p.conjunto.is_some() { "plataformas" } else { "" };
            let v = control.map_or_else(|| ["…"; 5].map(str::to_owned), |c| numeros(c.volumen));
            filas.push((["Control".to_owned(), paso, de.to_owned()], v));
        }
        let clic = tabla(ui, t, &columnas, filas.len(), elegida, None, |i| {
            let (cabeza, v) = &filas[i];
            cabeza.iter().chain(v).cloned().collect()
        });
        if let Some(k) = clic {
            self.eleccion = if k < n {
                Eleccion::Plataforma(k)
            } else {
                Eleccion::Diferencias
            };
        }
    }

    /// El dibujo del lote a la izquierda y la tabla de todos a la derecha.
    fn lotes(&mut self, ui: &mut Ui) {
        let t = self.t();
        let (dibujo, lista) = ui.available_rect_before_wrap().split_left_right_at_fraction(0.5);
        let k = match self.eleccion {
            Eleccion::Lote(k) if k < self.p.lotes.nombres.len() => k,
            _ => 0,
        };
        let antes = self.lotes.lado;
        let pedido = ui
            .scope_builder(egui::UiBuilder::new().max_rect(dibujo), |ui| {
                lotes::plano(ui, t, &self.p, k, &mut self.lotes)
            })
            .inner;
        if self.lotes.lado != antes {
            (self.eleccion, self.rechazo) = (Eleccion::Lote(k), None);
        }
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(lista)
                .layout(Layout::top_down(Align::Min)),
            |ui| self.tabla_lotes(ui),
        );
        if let Some(lotes::Pedido::Poner(l, k)) = pedido {
            self.cambiar_lotes(l, k);
        }
    }

    /// La plataforma del corte: la elegida, o la primera.
    fn plataforma(&self) -> usize {
        match self.eleccion {
            Eleccion::Plataforma(k) => k,
            _ => 0,
        }
    }

    fn corte_de_plataforma(&mut self, ui: &mut Ui) {
        let k = self.plataforma();
        if let Some(v) = explanacion::mostrar(ui, self.t(), &self.p, k) {
            self.cambiar_plataformas(v);
            self.eleccion = Eleccion::Plataforma(k);
        }
    }

    fn seccion_tipo(&mut self, ui: &mut Ui) {
        let (t, k) = (self.t(), self.eje);
        let Some(s) = self.p.ejes.get(k).and_then(|e| e.tipo.as_ref()) else {
            ui.add_space(10.0);
            let texto = "   Agregá la sección tipo en Propiedades para verla acá con sus medidas.";
            ui.label(RichText::new(texto).color(t.texto_2));
            // Sin esto el panel se achica hasta el texto.
            ui.allocate_space(ui.available_size());
            return;
        };
        if let Some(s) = tipo::mostrar(ui, t, s) {
            let mut v = self.p.ejes.clone();
            v[k].tipo = Some(s);
            self.cambiar_ejes(v);
            self.eleccion = Eleccion::Eje(k);
        }
    }

    fn tabla_lotes(&mut self, ui: &mut Ui) {
        let t = self.t();
        let l = &self.p.lotes;
        let n = l.nombres.len();
        let elegido = match self.eleccion {
            Eleccion::Lote(k) => Some(k),
            _ => None,
        };
        let columnas = ["Lote", "Superficie (m²)", "Perímetro (m)", "Vértices"];
        let clic = tabla(ui, t, &columnas, n + 1, elegido, None, |i| {
            if i == n {
                return vec!["Total".to_owned(), num(l.red.total(), 2), String::new(), String::new()];
            }
            vec![
                l.nombres[i].clone(),
                num(l.red.area(i), 2),
                num(l.red.perimetro(i), 2),
                num(l.red.lotes[i].len() as f64, 0),
            ]
        });
        if let Some(k) = clic.filter(|k| *k < n) {
            self.elegir_lote(k);
        }
    }

    /// La red de las tablas: la elegida, o la primera.
    fn red(&self) -> usize {
        match self.eleccion {
            Eleccion::Red(k) => k,
            _ => 0,
        }
    }

    fn sin_red(ui: &mut Ui, t: &Tema) {
        ui.add_space(10.0);
        ui.label(RichText::new("   Trazá una red en la planta para ver sus tubos y su perfil.").color(t.texto_2));
        // Sin esto el panel se achica hasta el texto.
        ui.allocate_space(ui.available_size());
    }

    fn tabla_tubos(&mut self, ui: &mut Ui) {
        let (t, k, p) = (self.t(), self.red(), &self.p);
        let Some(r) = p.redes.get(k) else {
            return Self::sin_red(ui, t);
        };
        let elegido = match (self.eleccion, self.redes.elegido) {
            (Eleccion::Red(_), Elegido::Tubo(i)) => Some(i),
            _ => None,
        };
        let columnas = [
            "Tubo",
            "Medida",
            "Largo (m)",
            "Pendiente (%)",
            "Sale (m)",
            "Llega (m)",
            "Tapada (m)",
            "Llenado (%)",
            "Agua (m/s)",
        ];
        // A presión el tubo va lleno: no hay llenado que mirar.
        let presion = r.clase.a_presion();
        let columnas = &columnas[..if presion { 7 } else { 9 }];
        let clic = tabla(ui, t, columnas, r.tubos.len(), elegido, None, |i| {
            let (u, q) = (&r.tubos[i], &p.control_de_redes.revisiones[k].tramos[i]);
            let flujo = |f: fn(&anahi_redes::Flujo) -> String| q.flujo.as_ref().map_or_else(String::new, f);
            let mut fila = vec![
                redes::nombre_de_tubo(r, i),
                u.medida.nombre(),
                num(q.largo, 2),
                num(q.pendiente * 100.0, 2),
                num(u.cotas[0], 2),
                num(u.cotas[1], 2),
                (q.tapadas).map_or_else(String::new, |[a, b]| format!("{} a {}", num(a, 2), num(b, 2))),
            ];
            if !presion {
                fila.extend([flujo(|f| num(f.llenado * 100.0, 0)), flujo(|f| num(f.velocidad, 2))]);
            }
            fila.push(redes::mayuscula(&redes::faltas(p, k, i).join("; ")));
            fila
        });
        if let Some(i) = clic {
            self.elegir_red(k, Elegido::Tubo(i));
        }
    }

    fn perfil_de_red(&mut self, ui: &mut Ui) {
        let (t, k) = (self.t(), self.red());
        let Some(r) = self.p.redes.get(k).filter(|r| !r.tubos.is_empty()) else {
            return Self::sin_red(ui, t);
        };
        // Sin nada elegido, el recorrido más largo.
        let tubo = match self.redes.elegido {
            Elegido::Tubo(i) => Some(i),
            Elegido::Camara(c) => r.salen(c).next().or_else(|| r.llegan(c).next()),
            Elegido::Nada => None,
        };
        let elegido = tubo.filter(|i| *i < r.tubos.len());
        let clave = (
            self.p.version,
            self.p.version_ejes,
            self.p.redes.clone(),
            [k, elegido.map_or(0, |i| i + 1)],
        );
        let vigente =
            |(c, _): &(ClaveDePerfil, _)| (c.0, c.1, c.3) == (clave.0, clave.1, clave.3) && Arc::ptr_eq(&c.2, &clave.2);
        if !self.perfil_de_red.as_ref().is_some_and(vigente) {
            let perfil = self.p.perfil_de_red(k, elegido.unwrap_or_else(|| r.principal()));
            self.perfil_de_red = Some((clave, perfil));
        }
        let Some((_, perfil)) = &self.perfil_de_red else { return };
        match perfil_red::mostrar(ui, t, &self.p, k, perfil, self.redes.elegido) {
            Some(perfil_red::Evento::Elegir(e)) => self.elegir_red(k, e),
            Some(perfil_red::Evento::Cambiar(r)) => {
                let mut v = Vec::clone(&self.p.redes);
                v[k] = *r;
                self.eleccion = Eleccion::Red(k);
                self.cambiar_redes(v, self.redes.elegido);
            }
            None => {}
        }
    }

    /// Mueve o saca una cámara desde la planta.
    fn editar_red(&mut self, k: usize, ev: &planta::Eventos) {
        let mut v = Vec::clone(&self.p.redes);
        let Some(r) = v.get_mut(k) else { return };
        if let Some((a, (lugar, _))) = ev.vertice {
            let Some(c) = r.camaras.get_mut(a.vertice) else { return };
            c.lugar = lugar;
            self.cambiar_redes(v, Elegido::Camara(a.vertice));
        } else if let Some(c) = ev.borrar {
            r.borrar_camara(c);
            self.cambiar_redes(v, Elegido::Nada);
        }
    }

    fn elegir_lote(&mut self, k: usize) {
        if self.eleccion != Eleccion::Lote(k) {
            self.eleccion = Eleccion::Lote(k);
            (self.lotes.lado, self.rechazo) = (None, None);
        }
    }

    /// Lo mismo que [`Self::editar_vertices`], para un lote y todos los que comparten ese vértice.
    fn editar_lote(&mut self, k: usize, ev: &planta::Eventos) {
        let Some(v) = self.p.lotes.red.lotes.get(k) else { return };
        let mut l = Lotes::clone(&self.p.lotes);
        let hecho = if let Some((a, (lugar, _))) = ev.vertice {
            if a.nuevo {
                l.red.quebrar([v[a.vertice - 1], v[a.vertice % v.len()]], lugar)
            } else {
                l.red.mover(v[a.vertice], lugar)
            }
        } else if let Some(i) = ev.borrar {
            l.red.quitar(v[i])
        } else {
            return;
        };
        match hecho {
            Ok(()) => self.cambiar_lotes(l, k),
            Err(e) => self.rechazo = Some(e),
        }
    }

    fn lienzo(&mut self, ui: &mut Ui) {
        let t = self.t();
        let r = ui.max_rect();
        let visibles = self.visibles();
        if self.en_3d {
            let clave = (self.p.version, self.p.version_ejes, visibles.plataforma, visibles.ejes);
            if self.malla.as_ref().is_none_or(|(v, _)| *v != clave) {
                self.version_malla += 1;
                self.malla = Some((clave, Arc::new(Malla::nueva(&self.p, t, clave.2, clave.3))));
            }
            if let Some((_, m)) = &self.malla {
                vista3d::mostrar(ui, t, &mut self.orbita, m, self.version_malla, self.ver.curvas);
            }
            self.raton = None;
        } else {
            self.agua.revisar(&self.p);
            let clave = (self.p.version, self.ver.color);
            if self.ver.color == Color::Ninguno {
                self.leyenda = None;
            } else if self.leyenda.as_ref().is_none_or(|(k, _)| *k != clave) {
                self.leyenda = Some((clave, tematico::clases(&self.p, self.ver.color).into()));
            }
            let leyenda = self.leyenda.as_ref().map_or_else(Default::default, |(_, l)| l.clone());
            let encima = Encima {
                plataforma: match self.eleccion {
                    Eleccion::Plataforma(k) if self.trazo.is_none() && k < self.p.plataformas.len() => Some(k),
                    _ => None,
                },
                punto: match self.eleccion {
                    Eleccion::Puntos(i) => i,
                    _ => None,
                },
                linea: match self.eleccion {
                    Eleccion::Linea(i) if self.trazo.is_none() => Some(i),
                    _ => None,
                },
                eje: match self.eleccion {
                    Eleccion::Eje(k) if self.trazo.is_none() && k < self.p.ejes.len() => Some(k),
                    _ => None,
                },
                lote: match self.eleccion {
                    Eleccion::Lote(k) if self.trazo.is_none() && k < self.p.lotes.nombres.len() => {
                        Some((k, self.lotes.lado))
                    }
                    _ => None,
                },
                red: match self.eleccion {
                    Eleccion::Red(k) if self.trazo.is_none() && k < self.p.redes.len() && visibles.redes => {
                        Some((k, self.redes.elegido))
                    }
                    _ => None,
                },
                en_eje: (
                    self.eje,
                    self.marca_eje,
                    self.seccion_de_eje.filter(|_| self.tabla == SECCIONES),
                ),
                trazo: self.trazo.as_mut(),
                propuestas: self.propuesta.as_ref().map_or(&self.trazos, |(_, v)| v),
                filtrados: self.filtrados.as_deref(),
                seccion: (self.tabla == 1).then_some(&mut self.seccion),
                trazando: self.trazando,
                marca: self.marca,
                leyenda: &leyenda,
                agua: &self.agua,
            };
            let ev = planta::mostrar(ui, t, &self.p, &mut self.camara, &visibles, encima);
            self.raton = ev.raton;
            if let (Some(d), Eleccion::Plataforma(k)) = (ev.mover, self.eleccion) {
                let mut v = self.p.plataformas.clone();
                let inicio = self.arrastre.get_or_insert_with(|| v[k].forma.vertices.clone());
                v[k].forma.vertices = inicio.iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect();
                self.cambiar_plataformas(v);
            } else {
                self.arrastre = None;
            }
            if ev.trazo_listo {
                self.terminar_trazo();
            }
            if let Eleccion::Linea(i) = self.eleccion {
                self.editar_vertices(i, &ev);
            } else if let Eleccion::Plataforma(k) = self.eleccion {
                self.editar_esquinas(k, &ev);
            } else if let Eleccion::Eje(k) = self.eleccion {
                self.editar_eje(k, &ev);
                self.curva_en_la_planta(ui, k, r, ev.clic.is_some());
            } else if let Eleccion::Lote(k) = self.eleccion {
                self.editar_lote(k, &ev);
            } else if let Eleccion::Red(k) = self.eleccion {
                self.editar_red(k, &ev);
            }
            if ev.seccion_lista {
                self.trazando = false;
            }
            if ev.clic.is_some() {
                self.rechazo = None;
            }
            match ev.clic {
                Some(Clic::Punto(i)) if self.eleccion == Eleccion::Calculos => self.calculos.tomar(&self.p, i),
                // Tocar el terreno no cierra los cálculos.
                Some(_) if self.eleccion == Eleccion::Calculos => {}
                Some(Clic::Punto(i)) => {
                    self.eleccion = Eleccion::Puntos(Some(i));
                    self.tabla = 0;
                    self.ir_a_fila = Some(i);
                }
                Some(Clic::Lado(i)) => self.lotes.lado = Some(i),
                Some(Clic::Linea(i)) => self.eleccion = Eleccion::Linea(i),
                Some(Clic::Eje(k)) => self.eleccion = Eleccion::Eje(k),
                Some(Clic::Red(k, e)) => self.elegir_red(k, e),
                // Lo mismo con una red: tocar al lado la muestra entera.
                Some(_) if self.etapa == REDES => self.redes.elegido = Elegido::Nada,
                // Trabajando con un camino, tocar al lado no lo suelta.
                Some(_) if self.etapa == CAMINOS && !self.p.ejes.is_empty() => {}
                Some(Clic::Lote(k)) if self.etapa == LOTEAR || matches!(self.eleccion, Eleccion::Lote(_)) => {
                    self.elegir_lote(k);
                }
                // En las otras etapas los lotes acompañan y no estorban.
                Some(Clic::Lote(_)) => self.eleccion = Eleccion::Superficie,
                Some(Clic::Vacio) if self.etapa == LOTEAR => self.lotes.lado = None,
                Some(Clic::Plataforma(k)) => self.eleccion = Eleccion::Plataforma(k),
                Some(Clic::Vacio) => self.eleccion = Eleccion::Superficie,
                None => {}
            }
        }
        self.botones_de_vista(ui, r);
        let zona = Rect::from_min_size(r.right_top() + vec2(-112.0, 12.0), vec2(100.0, 36.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(zona), |ui| {
            grupo_sobre(ui, t, t.panel, |ui| {
                for (c, n, k) in [
                    ("acercar", "Acercar", 1.25),
                    ("alejar", "Alejar", 0.8),
                    ("encuadrar", "Encuadrar (F)", 0.0),
                ] {
                    if icono(ui, t, c, n, false, 28.0).clicked() {
                        if k == 0.0 {
                            self.encuadrar();
                        } else {
                            self.camara.acercar(k);
                            self.orbita.distancia /= k as f32;
                        }
                    }
                }
            });
        });
    }

    /// Tocar un vértice del eje muestra su curva al lado; tocar otra cosa la saca.
    fn curva_en_la_planta(&mut self, ui: &mut Ui, k: usize, r: Rect, clic: bool) {
        let (Some(e), None) = (self.p.ejes.get(k), &self.trazo) else {
            self.curva = None;
            return;
        };
        let lugar = |v: &slm::VerticeDeEje| {
            let q = [v.este - self.p.origen[0], v.norte - self.p.origen[1]];
            self.camara.a_pantalla(r, q)
        };
        // Los extremos no llevan curva.
        let interiores = 1..e.vertices.len().saturating_sub(1);
        if clic {
            let raton = ui.input(|i| i.pointer.interact_pos());
            let cerca = |i: &usize| raton.is_some_and(|m| lugar(&e.vertices[*i]).distance(m) < 10.0);
            self.curva = interiores.clone().find(cerca);
        }
        self.curva = self.curva.filter(|i| interiores.contains(i));
        let Some(i) = self.curva.filter(|_| self.camara.agarre.is_none()) else {
            return;
        };
        let vertice = lugar(&e.vertices[i]);
        if let Some(v) = camino::tarjeta(ui, self.t(), &self.p, k, i, vertice) {
            self.cambiar_ejes(v);
        }
    }

    /// Perfil del eje elegido, donde también se corrige la rasante.
    fn perfil_de_eje(&mut self, ui: &mut Ui) {
        let t = self.t();
        let k = self.eje;
        let (Some(e), Some(trazado)) = (self.p.ejes.get(k), self.p.trazados.get(k)) else {
            ui.add_space(10.0);
            ui.label(RichText::new("   Dibujá un eje en la planta para ver el perfil del terreno.").color(t.texto_2));
            // Sin esto el panel se achica hasta el texto.
            ui.allocate_space(ui.available_size());
            return;
        };
        let con_final = !self.p.plataformas.is_empty() && self.ver.plataforma;
        let ev = perfil::mostrar(ui, t, trazado, e, con_final, &mut self.vista_perfil);
        self.marca_eje = ev.marca;
        if let Some(r) = ev.rasante {
            let mut v = self.p.ejes.clone();
            v[k].rasante = anahi_proyecto::ejes::ajustar_rasante(&r);
            self.cambiar_ejes(v);
            self.eleccion = Eleccion::Eje(k);
        }
    }

    fn masas_de_eje(&mut self, ui: &mut Ui) {
        let t = self.t();
        let k = self.eje;
        let (Some(e), Some(trazado)) = (self.p.ejes.get(k), self.p.trazados.get(k)) else {
            ui.add_space(10.0);
            ui.label(RichText::new("   Dibujá un eje en la planta para ver cómo se mueve la tierra.").color(t.texto_2));
            // Sin esto el panel se achica hasta el texto.
            ui.allocate_space(ui.available_size());
            return;
        };
        let m = trazado.masas(e, self.p.factores.compactacion);
        let ev = masas::mostrar(ui, t, trazado, &m, e.acarreo.unwrap_or_default());
        self.marca_eje = ev.marca;
        if let Some(a) = ev.acarreo {
            let mut v = self.p.ejes.clone();
            v[k].acarreo = Some(a).filter(|a| *a != slm::Acarreo::default());
            self.cambiar_ejes(v);
        }
    }

    fn secciones_de_eje(&mut self, ui: &mut Ui) {
        let t = self.t();
        let (Some(e), Some(trazado)) = (self.p.ejes.get(self.eje), self.p.trazados.get(self.eje)) else {
            ui.add_space(10.0);
            ui.label(RichText::new("   Dibujá un eje en la planta para cortar secciones.").color(t.texto_2));
            // Sin esto el panel se achica hasta el texto.
            ui.allocate_space(ui.available_size());
            return;
        };
        let con_final = !self.p.plataformas.is_empty();
        let n = trazado.secciones.len();
        let k = self.seccion_de_eje.unwrap_or(0).min(n - 1);
        let elegida = secciones::mostrar(ui, t, &self.p, trazado, e.secciones, con_final, k);
        self.seccion_de_eje = Some(elegida.unwrap_or(k));
    }

    /// Lo mismo que [`Self::editar_vertices`], para un eje.
    fn editar_eje(&mut self, k: usize, ev: &planta::Eventos) {
        let mut v = self.p.ejes.clone();
        let Some(e) = v.get_mut(k) else { return };
        if let Some((a, ([x, y], _))) = ev.vertice {
            let en = |c: f64| (c * 1000.0).round() / 1000.0;
            let nuevo = slm::VerticeDeEje {
                peralte: None,
                sobreancho: None,
                norte: en(self.p.origen[1] + y),
                este: en(self.p.origen[0] + x),
                radio: 0.0,
                clotoides: [0.0; 2],
            };
            if a.nuevo {
                e.vertices.insert(a.vertice, nuevo);
            } else {
                let q = &mut e.vertices[a.vertice];
                (q.norte, q.este) = (nuevo.norte, nuevo.este);
            }
        } else if let Some(i) = ev.borrar.filter(|_| e.vertices.len() > 2) {
            e.vertices.remove(i);
            // Los extremos no llevan curva.
            let n = e.vertices.len() - 1;
            for i in [0, n] {
                (e.vertices[i].radio, e.vertices[i].clotoides) = (0.0, [0.0; 2]);
            }
        } else {
            return;
        }
        self.cambiar_ejes(v);
    }

    /// Lo mismo que [`Self::editar_vertices`], para una plataforma.
    fn editar_esquinas(&mut self, k: usize, ev: &planta::Eventos) {
        let mut v = self.p.plataformas.clone();
        if let Some((a, (lugar, _))) = ev.vertice {
            let f = &mut v[k].forma;
            if a.nuevo {
                f.insertar(a.vertice, lugar);
            } else {
                f.vertices[a.vertice] = lugar;
            }
        } else if let Some(i) = ev.borrar {
            v[k].forma.quitar(i);
        } else {
            return;
        }
        self.cambiar_plataformas(v);
    }

    /// Aplica el vértice que se movió, se insertó o se borró en la planta.
    fn editar_vertices(&mut self, i: usize, ev: &planta::Eventos) {
        let mut lineas = self.p.lineas.clone();
        let l = &mut lineas[i];
        if let Some((a, (lugar, punto))) = ev.vertice {
            let Some(v) = vertice(&self.p, l.clase, lugar, punto) else {
                self.aviso = Some((
                    "No se pudo mover",
                    "Ahí no hay terreno del que tomar la cota.".to_owned(),
                ));
                return;
            };
            if a.nuevo {
                l.vertices.insert(a.vertice, v);
            } else {
                l.vertices[a.vertice] = v;
            }
        } else if let Some(k) = ev.borrar {
            if l.vertices.len() <= if l.clase == Clase::Breakline { 2 } else { 3 } {
                self.borrar_linea(i);
                return;
            }
            l.vertices.remove(k);
        } else {
            return;
        }
        self.cambiar_lineas(lineas);
    }

    /// Planta o 3D, y lo propio de cada una: marcar una sección o exagerar la vertical.
    fn botones_de_vista(&mut self, ui: &mut Ui, r: Rect) {
        let t = self.t();
        let zona = Rect::from_min_size(r.min + vec2(12.0, 12.0), vec2(320.0, 36.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(zona), |ui| {
            grupo_sobre(ui, t, t.panel, |ui| {
                if icono(ui, t, "vista_planta", "Planta", !self.en_3d, 28.0).clicked() {
                    self.en_3d = false;
                }
                if icono(ui, t, "vista_3d", "Vista 3D", self.en_3d, 28.0).clicked() {
                    self.en_3d = true;
                    self.trazando = false;
                    self.trazo = None;
                }
                separador(ui, t);
                if self.en_3d {
                    ui.label(RichText::new("Vertical").color(t.texto_2));
                    for k in [1.0, 2.0, 5.0] {
                        ui.selectable_value(&mut self.orbita.vertical, k, format!("×{k}"));
                    }
                } else {
                    let elegir = !self.trazando && self.trazo.is_none();
                    if icono(ui, t, "seleccionar", "Seleccionar", elegir, 28.0).clicked() {
                        self.trazando = false;
                        self.trazo = None;
                    }
                    if icono(ui, t, "seccion", "Marcar una sección", self.trazando, 28.0).clicked() {
                        self.trazando = true;
                        self.trazo = None;
                        self.tabla = 1;
                    }
                    if self.etapa == 1 {
                        let activo = self.trazo.as_ref().is_some_and(|z| z.que == Que::Plataforma);
                        if icono(ui, t, "plataforma", "Dibujar una plataforma", activo, 28.0).clicked() {
                            self.empezar(Que::Plataforma);
                        }
                    }
                    if self.etapa == CAMINOS {
                        let activo = self.trazo.as_ref().is_some_and(|z| z.que == Que::Eje);
                        if icono(ui, t, "eje", "Dibujar un eje", activo, 28.0).clicked() {
                            self.empezar(Que::Eje);
                        }
                    }
                    if self.etapa == LOTEAR {
                        for (clave, nombre, que) in [
                            ("contorno", "Dibujar un terreno", Que::Lote),
                            ("lotes", "Dividir un lote con una línea", Que::Division),
                        ] {
                            let activo = self.trazo.as_ref().is_some_and(|z| z.que == que);
                            if icono(ui, t, clave, nombre, activo, 28.0).clicked() {
                                self.empezar(que);
                            }
                        }
                    }
                    if self.etapa == REDES {
                        let activo = self.trazo.as_ref().is_some_and(|z| z.que == Que::Red);
                        if icono(ui, t, "redes", "Trazar tubos", activo, 28.0).clicked() {
                            self.redes.nueva = None;
                            self.empezar(Que::Red);
                        }
                    }
                    if self.etapa == 0 {
                        for (clave, nombre, clase) in [
                            ("breakline", "Dibujar una breakline", Clase::Breakline),
                            ("contorno", "Dibujar un contorno", Clase::Contorno),
                            ("hueco", "Dibujar un hueco", Clase::Hueco),
                        ] {
                            let que = Que::Linea(clase);
                            let activo = self.trazo.as_ref().is_some_and(|z| z.que == que);
                            if icono(ui, t, clave, nombre, activo, 28.0).clicked() {
                                self.empezar(que);
                            }
                        }
                    }
                }
            });
        });
        let ayuda = match &self.trazo {
            Some(z) if z.de_un_clic() => Some(format!("{}. Esc sale", z.ayuda())),
            Some(z) if z.completo() => Some(format!("{}. Enter o doble clic termina", z.ayuda())),
            Some(z) if !z.marcas.is_empty() => Some(format!("{}. Retroceso borra el último", z.ayuda())),
            Some(z) => Some(format!("{}. Esc sale", z.ayuda())),
            None => self
                .trazando
                .then(|| "Arrastrá sobre la planta de A hasta A′".to_owned()),
        };
        if let Some(texto) = ayuda {
            let g = ui.painter();
            let gal = g.layout_no_wrap(texto, media(12.0), t.texto);
            let c = Rect::from_min_size(
                r.min + vec2([262.0, 202.0, 202.0, 232.0, 202.0, 170.0][self.etapa.min(5)], 17.0),
                gal.size() + vec2(20.0, 12.0),
            );
            g.rect(c, 6.0, t.panel, Stroke::new(1.0, t.acento), egui::StrokeKind::Inside);
            g.galley(c.min + vec2(10.0, 6.0), gal, t.texto);
        }
    }

    /// Sistema de coordenadas del proyecto: se toca para cambiarlo y ver el factor de cuadrícula.
    fn sistema(&mut self, ui: &mut Ui) {
        let t = self.t();
        let nombre = if self.p.sistema.is_empty() {
            sistema::SIN_DEFINIR.to_owned()
        } else {
            self.p.sistema.clone()
        };
        let boton = ui.add(egui::Button::new(RichText::new(&nombre).size(12.0).color(t.texto_2)).frame(false));
        egui::Popup::menu(&boton)
            .width(330.0)
            .layout(Layout::top_down(Align::Min))
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.label(RichText::new("Sistema de coordenadas").font(semi(13.0)));
                // Una lista y no un desplegable: abrir otro menú cerraría este.
                egui::ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for s in sistema::lista() {
                        ui.selectable_value(&mut self.p.sistema, s.clone(), s);
                    }
                });
                let nota = "Cambiarlo acá dice en qué sistema están los puntos y no los mueve. Para pasarlos a otro, usá Convertir a, al importar.";
                ui.label(RichText::new(nota).color(t.texto_3));
                let Some(c) = self.p.cuadricula() else { return };
                ui.add_space(6.0);
                ui.label(RichText::new("De la cuadrícula al terreno").font(media(12.0)).color(t.texto_3));
                dato(ui, t, "Escala", &num(c.factor_escala, 8));
                dato(ui, t, "Altura", &num(c.factor_altura, 8));
                dato(ui, t, "Combinado", &num(c.factor_combinado, 8));
                let k = c.factor_combinado;
                ui.label(format!(
                    "100 m medidos en el plano son {} m con cinta en la obra. Las áreas y los volúmenes reales difieren {} %.",
                    num(100.0 / k, 3),
                    num(100.0 * (1.0 / (k * k) - 1.0), 3)
                ));
                let nota = format!("En el centro del terreno, a {} m de altura.", num(c.altura, 0));
                ui.label(RichText::new(nota).color(t.texto_3));
            });
    }

    fn estado(&mut self, ui: &mut Ui) {
        let t = self.t();
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 18.0;
            let chico = |s: String| RichText::new(s).size(12.0).color(t.texto_2);
            self.sistema(ui);
            let origen = self.p.origen;
            if let Some(m) = self.raton {
                ui.label(chico(format!("N {}", num(origen[1] + m[1], 2))));
                ui.label(chico(format!("E {}", num(origen[0] + m[0], 2))));
                let v = self.visibles();
                if let Some((z, fin)) = self.p.cotas_de(m[0], m[1], v.comparacion) {
                    ui.label(chico(format!("Terreno {} m", num(z, 2))));
                    let dz = fin - z;
                    if (v.plataforma || v.mapa || v.comparacion) && dz.abs() > 1e-3 {
                        let (que, color) = if dz < 0.0 {
                            ("Corte", t.corte)
                        } else {
                            ("Relleno", t.relleno)
                        };
                        ui.label(chico(format!("Final {} m", num(fin, 2))));
                        ui.label(chico(format!("{que} {} m", num(dz.abs(), 2))).color(color));
                    }
                } else {
                    ui.label(chico("Fuera del levantamiento".to_owned()));
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(chico(if self.p.ejemplo {
                    "Terreno generado, no real · no apto para proyecto".to_owned()
                } else {
                    "Versión de prueba · no apta para proyecto".to_owned()
                }));
            });
        });
    }
}

/// Número editable, con coma o con punto decimal; los miles con punto, como se muestran.
pub fn numero(v: &mut f64, paso: f64) -> DragValue<'_> {
    DragValue::new(v)
        .speed(paso)
        .custom_parser(|s| texto::numero(s.trim(), true).or_else(|| s.trim().parse().ok()))
}

pub fn campo(
    ui: &mut Ui,
    t: &Tema,
    nombre: &str,
    v: &mut f64,
    unidad: &str,
    rango: std::ops::RangeInclusive<f64>,
    paso: f64,
) -> bool {
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size = vec2(CAMPO - 14.0, 26.0);
        etiqueta(ui, t, nombre);
        ui.add(
            numero(v, paso)
                .range(rango)
                .suffix(unidad)
                .custom_formatter(|n, _| num(n, 2)),
        )
        .changed()
    })
    .inner
}

fn proponer(p: &Proyecto, b: &mut Biblioteca) -> (Propuesta, Vec<Vec<[f64; 2]>>) {
    let a = Propuesta::nueva(p, b);
    let v = a.trazos(p);
    (a, v)
}

/// Datos de la carátula. Lo demás de la memoria sale del proyecto.
fn memoria(ui: &mut Ui, t: &Tema, p: &mut Proyecto) -> Option<Pedido> {
    let nombre = p.nombre.clone();
    let c = &mut p.caratula;
    for (que, v, ayuda) in [
        ("Obra", &mut c.obra, nombre.as_str()),
        ("Ubicación", &mut c.ubicacion, ""),
        ("Comitente", &mut c.comitente, ""),
        ("Profesional", &mut c.profesional, ""),
    ] {
        ui.horizontal(|ui| {
            etiqueta(ui, t, que);
            let ancho = ui.available_width();
            ui.add(egui::TextEdit::singleline(v).hint_text(ayuda).desired_width(ancho));
        });
    }
    ui.checkbox(&mut c.con_puntos, "Agregar la lista de puntos");
    ui.add_space(6.0);
    let mut pedido = ui
        .button("Guardar la memoria en PDF…")
        .clicked()
        .then_some(Pedido::Memoria);
    ui.add_space(4.0);
    let nota = "Trae avisos, bases del cálculo, terreno, plataformas, volúmenes con su control y planos a escala. Los números son los de esta pantalla.";
    ui.label(RichText::new(nota).color(t.texto_3));
    ui.add_space(12.0);
    ui.label(RichText::new("Láminas").font(semi(12.0)).color(t.texto_2));
    ui.add_space(4.0);
    laminas(ui, t, &mut p.caratula.laminas, !p.ejes.is_empty());
    ui.add_space(6.0);
    ui.label(RichText::new("Tablas en las láminas y en el DXF").color(t.texto_2));
    let q = &mut p.caratula.laminas.tablas;
    let (ejes, redes) = (!p.ejes.is_empty(), !p.redes.is_empty());
    for (va, v, nombre) in [
        (ejes || !p.plataformas.is_empty(), &mut q.volumenes, "Volúmenes"),
        (ejes, &mut q.curvas, "Curvas y rasante"),
        (ejes || redes, &mut q.materiales, "Materiales"),
        (!p.lotes.nombres.is_empty(), &mut q.lotes, "Lotes"),
        (true, &mut q.puntos, "Puntos"),
    ] {
        if va {
            ui.checkbox(v, nombre);
        }
    }
    ui.add_space(6.0);
    if ui.button("Guardar las láminas en PDF…").clicked() {
        pedido = Some(Pedido::Laminas);
    }
    ui.add_space(4.0);
    let nota = "Planta general y, de cada camino, planta con perfil y secciones. Al imprimir, elegí tamaño real o 100 %: así quedan a escala.";
    ui.label(RichText::new(nota).color(t.texto_3));
    pedido
}

/// Papel y escalas de las láminas.
fn laminas(ui: &mut Ui, t: &Tema, l: &mut slm::Laminas, con_ejes: bool) {
    use anahi_proyecto::laminas::{ESCALAS, VERTICALES};
    use slm::Papel;
    ui.horizontal(|ui| {
        etiqueta(ui, t, "Papel");
        egui::ComboBox::from_id_salt("papel")
            .width(130.0)
            .selected_text(format!("{:?} apaisado", l.papel))
            .show_ui(ui, |ui| {
                for p in [Papel::A4, Papel::A3, Papel::A2, Papel::A1, Papel::A0] {
                    ui.selectable_value(&mut l.papel, p, format!("{p:?} apaisado"));
                }
            });
    });
    if !con_ejes {
        return;
    }
    let escala = |e: u32| {
        if e == 0 {
            "Automática".to_owned()
        } else {
            format!("1:{}", num(f64::from(e), 0))
        }
    };
    for (nombre, v) in [("Caminos", &mut l.camino), ("Secciones", &mut l.secciones)] {
        ui.horizontal(|ui| {
            etiqueta(ui, t, nombre);
            egui::ComboBox::from_id_salt(nombre)
                .width(130.0)
                .selected_text(escala(*v))
                .show_ui(ui, |ui| {
                    for e in std::iter::once(0).chain(ESCALAS) {
                        ui.selectable_value(v, e, escala(e));
                    }
                });
        });
    }
    let veces = |v: u32| {
        if v == 0 {
            "Hasta 10 veces".to_owned()
        } else {
            format!("Hasta {v} veces")
        }
    };
    ui.horizontal(|ui| {
        etiqueta(ui, t, "Alto del perfil");
        egui::ComboBox::from_id_salt("vertical")
            .width(130.0)
            .selected_text(veces(l.vertical))
            .show_ui(ui, |ui| {
                for v in VERTICALES {
                    ui.selectable_value(&mut l.vertical, v, veces(v));
                }
            });
    });
}

/// Corte, relleno y qué sobra o falta, de una plataforma o de toda la obra.
fn volumenes(ui: &mut Ui, t: &Tema, p: &Proyecto, de: Option<usize>) {
    let v = match de {
        Some(k) => p.explanacion.volumenes.get(k).copied().unwrap_or_default(),
        None => p.conjunto.as_ref().map_or_else(|| p.volumen(), |c| c.total),
    };
    let m3 = |v: f64| format!("{} m³", num(v, 1));
    let f = p.factores;
    dato(ui, t, "Corte", &m3(v.corte));
    if f.esponjamiento != 1.0 {
        dato(ui, t, "Corte suelto", &m3(v.corte * f.esponjamiento));
    }
    dato(ui, t, "Relleno", &m3(v.relleno));
    if f.compactacion != 1.0 {
        dato(ui, t, "Pide de corte", &m3(v.relleno * f.compactacion));
    }
    let neto = v.corte - v.relleno * f.compactacion;
    dato(ui, t, if neto < 0.0 { "Falta" } else { "Sobra" }, &m3(neto.abs()));
    for texto in p.avisos(de) {
        ui.label(RichText::new(texto).color(t.corte));
    }
}

/// Volumen movido desde el terreno del proyecto hasta el otro levantamiento.
fn comparacion(ui: &mut Ui, t: &Tema, p: &Proyecto) -> Option<Pedido> {
    let (Some(o), Some(c)) = (&p.comparado, &p.comparacion) else {
        ui.label(RichText::new("No hay otro levantamiento.").color(t.texto_2));
        return None;
    };
    dato(ui, t, "Antes", &p.fuente.archivo);
    dato(ui, t, "Después", &o.fuente.archivo);
    if c.area == 0.0 {
        let texto = "Los dos levantamientos no se superponen: revisá que usen el mismo sistema de coordenadas.";
        ui.label(RichText::new(texto).color(t.corte));
    } else {
        let v = c.volumen;
        dato(ui, t, "Área común", &format!("{} m²", num(c.area, 1)));
        dato(ui, t, "Corte", &format!("{} m³", num(v.corte, 1)));
        dato(ui, t, "Relleno", &format!("{} m³", num(v.relleno, 1)));
        let neto = v.relleno - v.corte;
        dato(
            ui,
            t,
            if neto < 0.0 { "Salió" } else { "Entró" },
            &format!("{} m³", num(neto.abs(), 1)),
        );
        dato(ui, t, "Mayor corte", &format!("{} m", num(c.alturas[0], 2)));
        dato(ui, t, "Mayor relleno", &format!("{} m", num(c.alturas[1], 2)));
    }
    ui.add_space(6.0);
    let mut pedido = None;
    ui.horizontal(|ui| {
        if ui.button("Cambiar…").clicked() {
            pedido = Some(Pedido::Comparar);
        }
        if ui.button("Quitar").clicked() {
            pedido = Some(Pedido::QuitarComparado);
        }
    });
    pedido
}

/// Prende o apaga las banquetas de un talud y sus medidas.
fn banqueta(ui: &mut Ui, t: &Tema, nombre: &str, b: &mut Option<Banqueta>) -> bool {
    let mut hay = b.is_some();
    let mut cambio = ui.checkbox(&mut hay, nombre).changed();
    if cambio {
        *b = hay.then_some(Banqueta { cada: 5.0, ancho: 2.0 });
    }
    if let Some(b) = b {
        cambio |= campo(ui, t, "Cada", &mut b.cada, " m de alto", 0.5..=100.0, 0.1);
        cambio |= campo(ui, t, "Ancho", &mut b.ancho, " m", 0.1..=100.0, 0.05);
    }
    cambio
}

/// Lista de franjas que rodean la plataforma, de adentro hacia afuera.
fn franjas(ui: &mut Ui, t: &Tema, f: &mut Plataforma) -> bool {
    let mut cambio = false;
    let mut quitar = None;
    let perfil = f.perfil();
    let cota = perfil.last().map_or(f.cota, |n| n[1]);
    for (i, franja) in f.franjas.iter_mut().enumerate() {
        let tipos = [
            ("Hasta una cota", Franja::HastaCota { cota, talud: 1.5 }),
            ("Desnivel", Franja::Desnivel { sube: 1.0, talud: 1.5 }),
            (
                "Ancho fijo",
                Franja::Ancho {
                    ancho: 2.0,
                    pendiente: 0.0,
                },
            ),
        ];
        let igual = |a: &Franja, b: &Franja| std::mem::discriminant(a) == std::mem::discriminant(b);
        ui.horizontal(|ui| {
            let nombre = tipos.iter().find(|(_, q)| igual(q, franja)).map_or("", |(n, _)| n);
            egui::ComboBox::from_id_salt(("franja", i))
                .width(130.0)
                .selected_text(nombre)
                .show_ui(ui, |ui| {
                    for (n, q) in tipos {
                        if ui.selectable_label(igual(&q, franja), n).clicked() && !igual(&q, franja) {
                            (*franja, cambio) = (q, true);
                        }
                    }
                });
            if ui.button("Quitar").clicked() {
                quitar = Some(i);
            }
        });
        cambio |= match franja {
            Franja::HastaCota { cota, talud } => {
                campo(ui, t, "Cota", cota, " m", -1000.0..=9000.0, 0.05)
                    | campo(ui, t, "Talud", talud, " : 1", 0.0..=100.0, 0.05)
            }
            Franja::Desnivel { sube, talud } => {
                campo(ui, t, "Sube", sube, " m", -500.0..=500.0, 0.05)
                    | campo(ui, t, "Talud", talud, " : 1", 0.0..=100.0, 0.05)
            }
            Franja::Ancho { ancho, pendiente } => {
                let mut por_ciento = *pendiente * 100.0;
                let otro = campo(ui, t, "Pendiente", &mut por_ciento, " %", -100.0..=100.0, 0.1);
                if otro {
                    *pendiente = por_ciento / 100.0;
                }
                campo(ui, t, "Ancho", ancho, " m", 0.0..=1000.0, 0.05) | otro
            }
        };
        if let Franja::HastaCota { talud, .. } | Franja::Desnivel { talud, .. } = franja {
            *talud = talud.max(0.01);
        }
        ui.add_space(4.0);
    }
    if let Some(i) = quitar {
        f.franjas.remove(i);
        cambio = true;
    }
    if ui
        .button("Agregar una franja")
        .on_hover_text("Una banquina, un talud hasta otra cota o el piso de otro nivel. Se construye siempre, haya corte o relleno.")
        .clicked()
    {
        f.franjas.push(Franja::Ancho {
            ancho: 2.0,
            pendiente: 0.0,
        });
        cambio = true;
    }
    cambio
}

/// Lado, ancho y pendiente de una rampa nueva hasta el terreno, si la pidieron.
fn rampa(ui: &mut Ui, t: &Tema, f: &anahi_geom::Plataforma) -> Option<(usize, f64, f64)> {
    let id = ui.scope_id().with("rampa");
    let n = f.vertices.len();
    let (mut lado, mut ancho, mut por_ciento): (usize, f64, f64) =
        ui.data(|d| d.get_temp(id)).unwrap_or((0, 4.0, 12.0));
    lado = lado.min(n.saturating_sub(1));
    let nombre = |i: usize| format!("{} a {}", i + 1, (i + 1) % n + 1);
    ui.horizontal(|ui| {
        etiqueta(ui, t, "Desde el lado");
        egui::ComboBox::from_id_salt("lado-de-rampa")
            .selected_text(nombre(lado))
            .show_ui(ui, |ui| {
                for i in 0..n {
                    ui.selectable_value(&mut lado, i, nombre(i));
                }
            });
    });
    campo(ui, t, "Ancho", &mut ancho, " m", 0.5..=100.0, 0.1);
    campo(ui, t, "Pendiente", &mut por_ciento, " %", 0.5..=100.0, 0.1);
    ui.data_mut(|d| d.insert_temp(id, (lado, ancho, por_ciento)));
    ui.button("Agregar una rampa")
        .on_hover_text("Sale del medio de ese lado y sube o baja hasta el terreno.")
        .clicked()
        .then_some((lado, ancho, por_ciento / 100.0))
}

fn editar_plataforma(ui: &mut Ui, t: &Tema, p: &Proyecto, k: usize, rechazo: Option<&str>) -> Option<Pedido> {
    let mut lista = p.plataformas.clone();
    let o = &mut lista[k];
    let mut pedido = None;
    avisos(ui, t, rechazo);
    let mut cambio = false;
    let caida = match o.forma.caida {
        _ if o.forma.por_vertice() => "Una cota por vértice".to_owned(),
        Some(c) => format!("{}, cae {} %", num(o.forma.cota, 2), num(c.pendiente * 100.0, 2)),
        None => format!("{}, horizontal", num(o.forma.cota, 2)),
    };
    plegable(ui, t, "Cota y caída", "Cota y caída", caida, true, |ui| {
        cambio |= ui
            .horizontal(|ui| {
                etiqueta(ui, t, "Nombre");
                ui.add(
                    egui::TextEdit::singleline(&mut o.nombre)
                        .char_limit(40)
                        .desired_width(130.0),
                )
                .changed()
            })
            .inner;
        let f = &mut o.forma;
        let cotas = p.cota_min - 50.0..=p.cota_max + 50.0;
        let mut sueltas = f.por_vertice();
        if !sueltas {
            cambio |= campo(ui, t, "Cota", &mut f.cota, " m", cotas.clone(), 0.05);
        }
        let ayuda = "Para una rampa, un borde que sube o una superficie que no es un solo plano.";
        if ui
            .checkbox(&mut sueltas, "Una cota por vértice")
            .on_hover_text(ayuda)
            .changed()
        {
            if sueltas {
                // Arranca como está: con la caída que tenga.
                f.desniveles = f
                    .vertices
                    .iter()
                    .map(|v| ((f.cota_en(*v) - f.cota) * 1e3).round() / 1e3)
                    .collect();
                f.caida = None;
            } else {
                let [a, b] = f.cotas_de_vertices();
                f.cota = (f64::midpoint(a, b) * 1e3).round() / 1e3;
                f.desniveles.clear();
            }
            cambio = true;
        }
        if sueltas {
            for (i, d) in f.desniveles.iter_mut().enumerate() {
                let mut z = f.cota + *d;
                if campo(ui, t, &format!("Vértice {}", i + 1), &mut z, " m", cotas.clone(), 0.05) {
                    *d = z - f.cota;
                    cambio = true;
                }
            }
            if !f.franjas.is_empty() && f.con_rincones() {
                let nota =
                    "En los rincones, las franjas pueden quedar con un escalón: ahí cada lado llega con otra altura.";
                ui.label(RichText::new(nota).color(t.corte));
            }
        }
        let mut inclinada = f.caida.is_some();
        if !sueltas && ui.checkbox(&mut inclinada, "Con caída").changed() {
            f.caida = inclinada.then_some(Caida {
                pendiente: 0.02,
                acimut: 180.0,
            });
            cambio = true;
        }
        if let Some(c) = &mut f.caida {
            let mut por_ciento = c.pendiente * 100.0;
            if campo(ui, t, "Pendiente", &mut por_ciento, " %", 0.0..=50.0, 0.1) {
                c.pendiente = por_ciento / 100.0;
                cambio = true;
            }
            cambio |= campo(ui, t, "Baja hacia", &mut c.acimut, "° del norte", 0.0..=360.0, 1.0);
            let nota = "La cota es la del centro. Las franjas y los taludes acompañan la inclinación.";
            ui.label(RichText::new(nota).color(t.texto_3));
        }
        let ayuda = "Mueve esta plataforma hasta que el corte de toda la obra alcance justo para el relleno.";
        if ui.button("Cota de equilibrio").on_hover_text(ayuda).clicked() {
            pedido = Some(Pedido::Equilibrar(k));
        }
    });
    let f = &mut o.forma;
    let resumen = rectangulo(&f.vertices).map_or_else(
        || format!("{} m²", num(f.area(), 1)),
        |(_, largo, ancho, _)| format!("{} × {} m", corto(largo), corto(ancho)),
    );
    plegable(ui, t, "Medidas y lugar", "Medidas y lugar", resumen, true, |ui| {
        let en_este = |x: f64| p.origen[0] + x;
        let en_norte = |y: f64| p.origen[1] + y;
        if let Some((mut c, mut largo, mut ancho, giro)) = rectangulo(&f.vertices) {
            let mut grados = giro.to_degrees();
            let mut nuevo = campo(ui, t, "Largo", &mut largo, " m", 1.0..=5000.0, 0.1);
            nuevo |= campo(ui, t, "Ancho", &mut ancho, " m", 1.0..=5000.0, 0.1);
            nuevo |= campo(ui, t, "Giro", &mut grados, "°", -180.0..=180.0, 0.5);
            let (mut n, mut e) = (en_norte(c[1]), en_este(c[0]));
            nuevo |= campo(ui, t, "Norte", &mut n, " m", f64::MIN..=f64::MAX, 0.1);
            nuevo |= campo(ui, t, "Este", &mut e, " m", f64::MIN..=f64::MAX, 0.1);
            if nuevo {
                c = [e - p.origen[0], n - p.origen[1]];
                f.vertices = vertices_de(c, largo, ancho, grados.to_radians());
                cambio = true;
            }
        } else {
            dato(ui, t, "Área", &format!("{} m²", num(f.area(), 1)));
        }
    });
    let con = if f.banqueta_corte.is_some() || f.banqueta_relleno.is_some() {
        ", con banquetas"
    } else {
        ""
    };
    let resumen = format!(
        "Corte {} : 1, relleno {} : 1{con}",
        corto(f.talud_corte),
        corto(f.talud_relleno)
    );
    plegable(ui, t, "Taludes", "Taludes", resumen, false, |ui| {
        cambio |= campo(ui, t, "Corte", &mut f.talud_corte, " : 1", 0.05..=10.0, 0.05);
        cambio |= campo(ui, t, "Relleno", &mut f.talud_relleno, " : 1", 0.05..=10.0, 0.05);
        cambio |= banqueta(ui, t, "Banquetas en corte", &mut f.banqueta_corte);
        cambio |= banqueta(ui, t, "Banquetas en relleno", &mut f.banqueta_relleno);
    });
    let resumen = match f.franjas.len() {
        0 => "Sin franjas".to_owned(),
        1 => "1 franja antes de los taludes".to_owned(),
        n => format!("{n} franjas antes de los taludes"),
    };
    plegable(ui, t, "Alrededor", "Alrededor", resumen, false, |ui| {
        cambio |= franjas(ui, t, f);
    });
    plegable(ui, t, "Rampa", "Rampa", "Agregar una hasta el terreno", false, |ui| {
        if let Some((lado, ancho, pendiente)) = rampa(ui, t, f) {
            pedido = Some(Pedido::Rampa(k, lado, ancho, pendiente));
        }
    });
    let v = p.explanacion.volumenes.get(k).copied().unwrap_or_default();
    let resumen = Resumen {
        texto: format!("Corte {} m³, relleno {} m³", num(v.corte, 1), num(v.relleno, 1)),
        mal: !p.avisos(Some(k)).is_empty(),
    };
    plegable(ui, t, "Volumen", "Volumen", resumen, true, |ui| {
        volumenes(ui, t, p, Some(k))
    });
    let resumen = format!("{} vértices", f.vertices.len());
    plegable(ui, t, "Vértices", "Vértices", resumen, false, |ui| {
        let nota = "Arrastrá un vértice para moverlo o el medio de un lado para agregar uno. Clic derecho lo borra.";
        ui.label(RichText::new(nota).color(t.texto_3));
        for (i, q) in f.vertices.iter_mut().enumerate() {
            for (nombre, eje) in [("N", 1), ("E", 0)] {
                let mut v = p.origen[eje] + q[eje];
                if campo(
                    ui,
                    t,
                    &format!("{nombre} {}", i + 1),
                    &mut v,
                    " m",
                    f64::MIN..=f64::MAX,
                    0.1,
                ) {
                    q[eje] = v - p.origen[eje];
                    cambio = true;
                }
            }
        }
    });
    ui.add_space(8.0);
    if ui.button("Borrar (Supr)").clicked() {
        pedido = Some(Pedido::BorrarPlataforma(k));
    }
    if cambio {
        pedido = Some(Pedido::Plataformas(lista));
    }
    pedido
}

/// Tabla de filas iguales. Devuelve la fila tocada.
/// Una tabla. Si una fila trae un valor de más, va al final como nota de lo que hay para corregir.
pub fn tabla(
    ui: &mut Ui,
    t: &Tema,
    columnas: &[&str],
    filas: usize,
    elegida: Option<usize>,
    ir_a: Option<usize>,
    celda: impl Fn(usize) -> Vec<String>,
) -> Option<usize> {
    let ancho = ui.available_width();
    let mut tb = TableBuilder::new(ui)
        .striped(true)
        .sense(Sense::click())
        .cell_layout(Layout::right_to_left(Align::Center))
        .min_scrolled_height(0.0)
        .auto_shrink(false);
    if let Some(i) = ir_a {
        tb = tb.scroll_to_row(i, Some(Align::Center));
    }
    // Ancho de lectura: columnas estiradas a toda la pantalla separan cada dato de su nombre.
    // Si no entran, se angostan antes de quedar afuera.
    let aire = 8.0;
    // La nota se lee entera o casi.
    let nota = if filas > 0 && celda(0).len() > columnas.len() {
        280.0
    } else {
        0.0
    };
    let cada = (ancho - nota - 130.0) / columnas.len().saturating_sub(1).max(1) as f32 - aire;
    for i in 0..columnas.len() {
        let ancho = if i == 0 { 90.0 } else { cada.clamp(70.0, 150.0) };
        tb = tb.column(Column::initial(ancho).at_least(60.0));
    }
    let mut clic = None;
    tb.column(Column::remainder())
        .header(28.0, |mut h| {
            for c in columnas {
                h.col(|ui| {
                    ui.add_space(10.0);
                    ui.label(RichText::new(*c).font(media(12.0)).color(t.texto_3));
                });
            }
        })
        .body(|b| {
            b.rows(24.0, filas, |mut f| {
                let i = f.index();
                f.set_selected(elegida == Some(i));
                let mut valores = celda(i);
                let nota = (valores.len() > columnas.len()).then(|| valores.pop()).flatten();
                for valor in valores {
                    f.col(|ui| {
                        ui.add_space(10.0);
                        ui.add(egui::Label::new(valor).selectable(false));
                    });
                }
                f.col(|ui| {
                    if let Some(nota) = nota {
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add_space(18.0);
                            let nota = RichText::new(nota).color(t.corte);
                            ui.add(egui::Label::new(nota).selectable(false).truncate());
                        });
                    }
                });
                if f.response().clicked() {
                    clic = Some(i);
                }
            });
        });
    clic
}

/// Lo que se pide desde Propiedades y cambia el proyecto o la vista.
enum Pedido {
    TraerEjes,
    Alternar(usize),
    Dibujar(Que),
    Mirar([f64; 2]),
    Lineas(Vec<Linea>),
    Borrar(usize),
    Plataformas(Vec<Obra>),
    BorrarPlataforma(usize),
    Equilibrar(usize),
    Rampa(usize, usize, f64, f64),
    Comparar,
    Terminar,
    Camino(camino::Pedido),
    Lote(lotes::Pedido),
    Red(redes::Pedido),
    QuitarComparado,
    Filtrar,
    Limpiar,
    Memoria,
    Laminas,
    UsarFiltrados(bool),
    Estado(Box<Estado>),
    Punto(PuntoLeido),
}

fn clase_de(p: &Proyecto, i: usize) -> Eleccion {
    if p.lineas[i].clase == Clase::Breakline {
        Eleccion::Breaklines
    } else {
        Eleccion::Contornos
    }
}

/// Vértice para una línea de esa clase. Los polígonos no llevan cota ni quedan atados a un punto.
fn vertice(p: &Proyecto, clase: Clase, [x, y]: [f64; 2], punto: Option<usize>) -> Option<slm::Vertice> {
    if clase == Clase::Breakline {
        return p.vertice([x, y], punto);
    }
    Some(slm::Vertice {
        norte: p.origen[1] + y,
        este: p.origen[0] + x,
        cota: 0.0,
        punto: None,
    })
}

fn largo(trazo: &[(usize, anahi_geom::Punto)]) -> f64 {
    let lados = trazo.windows(2).map(|w| (w[0].1, w[1].1));
    lados.map(|(a, b)| (b.x - a.x).hypot(b.y - a.y)).sum()
}

/// Cómo actúa la línea sobre el terreno.
fn tipo_de_linea(ui: &mut Ui, t: &Tema, p: &Proyecto, i: usize) -> Option<Pedido> {
    let l = &p.lineas[i];
    let mut tipo = l.tipo;
    if l.clase != Clase::Breakline {
        let mut solo = tipo == Tipo::SoloVista;
        ui.checkbox(&mut solo, "Solo limita el dibujo");
        tipo = if solo { Tipo::SoloVista } else { Tipo::Normal };
        if solo {
            let nota = "Esconde curvas y triángulos en la planta y en los planos. Los volúmenes no cambian.";
            ui.label(RichText::new(nota).color(t.texto_3));
        }
    } else {
        let muro = match tipo {
            Tipo::Muro { .. } => tipo,
            _ => Tipo::Muro {
                alto: 2.0,
                izquierda: true,
            },
        };
        let tipos = [
            (Tipo::Normal, "Común", "Usa la cota de cada vértice."),
            (
                Tipo::Proximidad,
                "Por los puntos",
                "Pasa por el punto medido más cercano a cada vértice.",
            ),
            (
                muro,
                "Muro",
                "La línea va por el pie. El lado de las rayitas queda más alto.",
            ),
            (
                Tipo::SobreTerreno,
                "Sobre el terreno",
                "Sigue el terreno como está, sin cambiarle la forma.",
            ),
        ];
        let (_, nombre, nota) = *tipos.iter().find(|(q, ..)| *q == tipo)?;
        ui.horizontal(|ui| {
            etiqueta(ui, t, "Tipo");
            egui::ComboBox::from_id_salt(("tipo", i))
                .width(130.0)
                .selected_text(nombre)
                .show_ui(ui, |ui| {
                    for (q, nombre, _) in tipos {
                        ui.selectable_value(&mut tipo, q, nombre);
                    }
                });
        });
        if let Tipo::Muro { alto, izquierda } = &mut tipo {
            // El terreno se rehace al soltar, no con cada paso del arrastre.
            let id = ui.scope_id().with(("alto", i));
            let mut v = ui.data(|d| d.get_temp(id)).unwrap_or(*alto);
            let r = ui.horizontal(|ui| {
                ui.spacing_mut().interact_size = vec2(80.0, 24.0);
                etiqueta(ui, t, "Alto");
                let campo = numero(&mut v, 0.05).range(0.01..=200.0).suffix(" m");
                ui.add(campo.custom_formatter(|n, _| num(n, 2)))
            });
            let r = r.inner;
            if r.changed() {
                ui.data_mut(|d| d.insert_temp(id, v));
            }
            if r.drag_stopped() || r.lost_focus() {
                *alto = v;
            }
            if !r.dragged() && !r.has_focus() {
                ui.data_mut(|d| d.remove::<f64>(id));
            }
            if ui.button("Cambiar el lado alto").clicked() {
                *izquierda = !*izquierda;
            }
        }
        ui.label(RichText::new(nota).color(t.texto_3));
    }
    (tipo != l.tipo).then(|| {
        let mut lineas = p.lineas.clone();
        lineas[i].tipo = tipo;
        Pedido::Lineas(lineas)
    })
}

fn editar_linea(ui: &mut Ui, t: &Tema, p: &Proyecto, i: usize) -> Option<Pedido> {
    let (l, trazo) = (&p.lineas[i], &p.trazos[i]);
    let mut pedido = None;
    if l.clase == Clase::Breakline {
        dato(ui, t, "Largo", &format!("{} m", num(largo(trazo), 2)));
    } else {
        let lados = (0..trazo.len()).map(|k| (trazo[k].1, trazo[(k + 1) % trazo.len()].1));
        let o = trazo.first().map_or([0.0; 2], |(_, q)| [q.x, q.y]);
        let doble: f64 = lados
            .map(|(a, b)| (a.x - o[0]) * (b.y - o[1]) - (b.x - o[0]) * (a.y - o[1]))
            .sum();
        dato(ui, t, "Área", &format!("{} m²", num(doble.abs() / 2.0, 1)));
    }
    pedido = pedido.or(tipo_de_linea(ui, t, p, i));
    let nota = "Arrastrá un vértice para moverlo o el medio de un lado para agregar uno. Clic derecho lo borra.";
    ui.label(RichText::new(nota).color(t.texto_3));
    ui.add_space(4.0);
    if ui.button("Borrar (Supr)").clicked() {
        pedido = Some(Pedido::Borrar(i));
    }
    if l.clase != Clase::Breakline || !matches!(l.tipo, Tipo::Normal | Tipo::Muro { .. }) {
        return pedido;
    }
    ui.add_space(4.0);
    ui.label(RichText::new("Cota de cada vértice").font(media(12.0)).color(t.texto_3));
    for (k, v) in l.vertices.iter().enumerate() {
        if let Some(punto) = v.punto {
            let uso = if p.usado[punto] { "" } else { ", sin usar" };
            let texto = format!("{} m (punto {}{uso})", num(v.cota, 3), p.fichas[punto].nombre);
            dato(ui, t, &format!("{}", k + 1), &texto);
            continue;
        }
        // El terreno se rehace al soltar, no con cada paso del arrastre.
        let id = ui.scope_id().with(("cota", i, k));
        let mut cota = ui.data(|d| d.get_temp(id)).unwrap_or(v.cota);
        let r = ui.horizontal(|ui| {
            ui.spacing_mut().interact_size = vec2(CAMPO - 14.0, 24.0);
            etiqueta(ui, t, &format!("{}", k + 1));
            ui.add(numero(&mut cota, 0.01).suffix(" m").custom_formatter(|n, _| num(n, 3)))
        });
        let r = r.inner;
        if r.changed() {
            ui.data_mut(|d| d.insert_temp(id, cota));
        }
        if (r.drag_stopped() || r.lost_focus()) && cota != v.cota {
            let mut lineas = p.lineas.clone();
            lineas[i].vertices[k].cota = cota;
            pedido = Some(Pedido::Lineas(lineas));
        }
        if !r.dragged() && !r.has_focus() {
            ui.data_mut(|d| d.remove::<f64>(id));
        }
    }
    pedido
}

/// Filtro de puntos y qué hacer con los que lo pasan.
fn buscar_puntos(
    ui: &mut Ui,
    t: &Tema,
    p: &Proyecto,
    (f, cotas, filtrados): (&mut Filtro, &mut [String; 2], &Option<Vec<usize>>),
) -> Option<Pedido> {
    let mut cambio = false;
    let mut pedido = None;
    let texto = |ui: &mut Ui, nombre: &str, ayuda: &str, v: &mut String| {
        ui.horizontal(|ui| {
            etiqueta(ui, t, nombre);
            let campo = egui::TextEdit::singleline(v).hint_text(ayuda).desired_width(130.0);
            ui.add(campo).changed()
        })
        .inner
    };
    cambio |= texto(ui, "Número", "1-50, 73, BM*", &mut f.nombres);
    ui.horizontal(|ui| {
        etiqueta(ui, t, "Código");
        let nombre = |c: &str| {
            if c.is_empty() {
                "(vacío)".to_owned()
            } else {
                c.to_owned()
            }
        };
        egui::ComboBox::from_id_salt("codigo")
            .width(138.0)
            .selected_text(f.codigo.as_deref().map_or_else(|| "Todos".to_owned(), nombre))
            .show_ui(ui, |ui| {
                let mut codigos = std::collections::BTreeMap::<&str, usize>::new();
                for q in p.fichas.iter() {
                    *codigos.entry(&q.codigo).or_default() += 1;
                }
                cambio |= ui.selectable_value(&mut f.codigo, None, "Todos").changed();
                for (c, n) in codigos {
                    let texto = format!("{}  ({})", nombre(c), num(n as f64, 0));
                    cambio |= ui.selectable_value(&mut f.codigo, Some(c.to_owned()), texto).changed();
                }
            });
    });
    for (k, nombre) in ["Cota desde", "Cota hasta"].into_iter().enumerate() {
        if texto(ui, nombre, "m", &mut cotas[k]) {
            let v = texto::numero(cotas[k].trim(), true).or_else(|| cotas[k].trim().parse().ok());
            *(if k == 0 { &mut f.desde } else { &mut f.hasta }) = v;
            cambio = true;
        }
    }
    ui.horizontal(|ui| {
        etiqueta(ui, t, "Zona");
        if f.zona.is_none() {
            if ui.button("Marcar en la planta").clicked() {
                pedido = Some(Pedido::Dibujar(Que::Zona));
            }
        } else if ui.button("Quitar la zona").clicked() {
            f.zona = None;
            cambio = true;
        }
    });
    if cambio {
        pedido = Some(Pedido::Filtrar);
    }
    let Some(lista) = filtrados else {
        return pedido;
    };
    ui.add_space(6.0);
    let en_uso = lista.iter().filter(|i| p.usado[**i]).count();
    let n = |v: usize| num(v as f64, 0);
    dato(ui, t, "Encontrados", &n(lista.len()));
    if en_uso > 0 && ui.button(format!("No usar {}", n(en_uso))).clicked() {
        pedido = Some(Pedido::UsarFiltrados(false));
    }
    if en_uso < lista.len()
        && ui
            .button(format!("Volver a usar {}", n(lista.len() - en_uso)))
            .clicked()
    {
        pedido = Some(Pedido::UsarFiltrados(true));
    }
    if ui.button("Limpiar la búsqueda").clicked() {
        pedido = Some(Pedido::Limpiar);
    }
    pedido
}

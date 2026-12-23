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

use anahi_formato::slm;

use crate::Opciones;
use crate::archivo;
use crate::archivo::{Accion, Archivo};
use crate::controles::{dato, etapa, etiqueta, fila, grupo, grupo_sobre, icono, pestana, separador, titulo_grupo};
use crate::datos::{EQUIDISTANCIAS, Estado, Proyecto, lado_propuesto, paso_para};
use crate::estilo::{self, Tema, con_signo, corto, media, num, semi};
use crate::iconos;
use crate::importar::{self, Importar, Salida};
use crate::planta::{self, Camara, Clic, Encima, Mostrar};
use crate::seccion;
use crate::vista3d::{self, Malla, Orbita};

const ETAPAS: [&str; 4] = ["Terreno", "Explanación", "Volúmenes", "Memoria"];
const TABLAS: [&str; 3] = ["Puntos", "Sección A–A′", "Volúmenes"];

/// Lo elegido en el árbol o en la planta; decide qué muestra Propiedades.
#[derive(Clone, Copy, PartialEq)]
enum Eleccion {
    Puntos(Option<usize>),
    Superficie,
    Curvas,
    Breaklines,
    Plataforma,
    Diferencias,
}

/// Capas de cada etapa al entrar: cada una muestra lo suyo sin tapar el resto.
fn capas(etapa: usize) -> Mostrar {
    Mostrar {
        puntos: etapa == 0,
        triangulos: false,
        curvas: true,
        breaklines: etapa == 0,
        plataforma: etapa > 0,
        mapa: etapa == 2,
    }
}

fn eleccion(etapa: usize) -> Eleccion {
    [Eleccion::Superficie, Eleccion::Plataforma, Eleccion::Diferencias][etapa.min(2)]
}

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
    eleccion: Eleccion,
    /// Punto recién elegido en la planta: la tabla se desplaza hasta su fila.
    ir_a_fila: Option<usize>,
    seccion: [[f64; 2]; 2],
    marca: Option<f64>,
    camara: Camara,
    orbita: Orbita,
    ver: Mostrar,
    /// Con la versión de los datos y si incluye el diseño.
    malla: Option<((u64, bool), Arc<Malla>)>,
    paso_malla: Option<f64>,
    version_malla: u64,
    raton: Option<[f64; 2]>,
    medicion: Option<Medicion>,
}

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
            tabla: o.etapa,
            en_3d: o.en_3d,
            trazando: false,
            eleccion: eleccion(o.etapa),
            ir_a_fila: None,
            marca: None,
            camara: Camara {
                centro: [0.0; 2],
                escala: 1.0,
                encuadrada: true,
                moviendo: false,
            },
            ver: capas(o.etapa),
            malla: None,
            paso_malla: o.malla,
            version_malla: 0,
            raton: None,
            medicion: o.medir.map(|n| Medicion {
                cuadros: n,
                hechos: 0,
                inicio: Instant::now(),
            }),
        };
        if let Some(ruta) = o.importar {
            v.abrir_puntos(&ruta);
        }
        if let Some(ruta) = o.abrir {
            v.abrir_proyecto(&ruta);
        }
        Ok(v)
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
                Salida::Listo(p) => {
                    self.importar = None;
                    self.archivo = Archivo::sin_guardar(p.estado());
                    self.mostrar_proyecto(*p);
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

    fn mostrar_proyecto(&mut self, p: Proyecto) {
        self.p = p;
        self.seccion = self.p.seccion_inicial();
        self.orbita = Orbita::para(self.p.extension);
        self.malla = None;
        self.camara.encuadrada = true;
        // Con plataforma, se ve de entrada.
        self.ir_a(usize::from(self.p.hay_plataforma));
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
        }
    }

    fn deshacer(&mut self, adelante: bool) {
        let Some(e) = self.archivo.mover(adelante) else { return };
        self.cambiar(e);
    }

    /// Pasa a otro estado del proyecto; el punto elegido puede haber dejado de existir.
    fn cambiar(&mut self, e: Estado) {
        let otros_puntos = e.excluidos != self.p.excluidos;
        if let Err(e) = self.p.aplicar(e) {
            self.aviso = Some(("No se pudo cambiar", e));
        } else if otros_puntos && matches!(self.eleccion, Eleccion::Puntos(_)) {
            self.eleccion = Eleccion::Puntos(None);
        }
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
                self.archivo.anotar(self.p.estado());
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
        let hay = self.p.hay_plataforma;
        Mostrar {
            plataforma: self.ver.plataforma && hay,
            mapa: self.ver.mapa && hay,
            ..self.ver
        }
    }

    fn t(&self) -> &'static Tema {
        estilo::tema(self.oscuro)
    }

    fn ir_a(&mut self, etapa: usize) {
        self.etapa = etapa;
        self.tabla = etapa;
        self.eleccion = eleccion(etapa);
        self.ver = capas(etapa);
        self.trazando = false;
    }

    fn cambiar_tema(&mut self, ctx: &Context) {
        self.oscuro = !self.oscuro;
        estilo::aplicar(ctx, self.t());
        self.malla = None;
    }

    fn encuadrar(&mut self) {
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
            .show(ui, |ui| {
                Panel::bottom("propiedades")
                    .default_size(400.0)
                    .min_size(160.0)
                    .resizable(true)
                    .frame(marco(t, Margin::ZERO))
                    .show(ui, |ui| self.propiedades(ui));
                CentralPanel::default()
                    .frame(marco(t, Margin::ZERO))
                    .show(ui, |ui| self.arbol(ui));
            });
        Panel::bottom("tablas")
            .default_size(210.0)
            .size_range(110.0..=480.0)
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
            for (clave, nombre, adelante) in [
                ("deshacer", "Deshacer (Ctrl+Z)", false),
                ("rehacer", "Rehacer (Ctrl+Y)", true),
            ] {
                let hay = self.archivo.puede(adelante);
                let b = ui
                    .add_enabled_ui(hay, |ui| icono(ui, t, clave, nombre, false, 28.0))
                    .inner;
                if b.clicked() {
                    self.deshacer(adelante);
                }
            }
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
        let ancho = 372.0;
        let centro = Rect::from_center_size(pos2(r.center().x, r.center().y), vec2(ancho, 34.0));
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(centro)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                grupo(ui, t, |ui| {
                    for (i, nombre) in ETAPAS.iter().enumerate() {
                        let lista = i < 3;
                        let resp = etapa(ui, t, nombre, self.etapa == i, lista);
                        if lista && resp.clicked() {
                            self.ir_a(i);
                        } else if !lista {
                            resp.on_hover_text("Llega con el hito 6 de la Fase 1");
                        }
                    }
                });
            },
        );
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
        let mut agregar = false;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            Frame::new().inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                let boton = egui::Button::new("Importar puntos…").min_size(vec2(ui.available_width(), 30.0));
                elegir = ui.add(boton).on_hover_text("CSV, TXT o LandXML").clicked();
            });
            let n = |v: usize| num(v as f64, 0);
            titulo_grupo(ui, t, "Terreno natural");
            let elegido = matches!(e, Eleccion::Puntos(_));
            let capa = Some((&mut v.puntos, planta));
            if fila(ui, t, "puntos", "Puntos", &n(p.puntos.len()), elegido, capa).clicked() {
                *e = Eleccion::Puntos(None);
                tabla = Some(0);
            }
            let cada = format!("cada {} m", corto(p.equidistancia));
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
                    n(p.breaklines.len()),
                    Eleccion::Breaklines,
                    (&mut v.breaklines, planta),
                ),
            ] {
                if fila(ui, t, clave, nombre, &dato, *e == que, Some(capa)).clicked() {
                    *e = que;
                }
            }
            ui.add_space(6.0);
            titulo_grupo(ui, t, "Explanación");
            if !p.hay_plataforma {
                if fila(
                    ui,
                    t,
                    "plataforma",
                    "Agregar plataforma",
                    "",
                    *e == Eleccion::Plataforma,
                    None,
                )
                .clicked()
                {
                    agregar = true;
                }
                return;
            }
            let nivel = format!("cota {}", num(p.plataforma.cota, 2));
            let elegida = *e == Eleccion::Plataforma;
            let capa = Some((&mut v.plataforma, true));
            if fila(ui, t, "plataforma", "Plataforma P1", &nivel, elegida, capa).clicked() {
                *e = Eleccion::Plataforma;
            }
            let elegidas = *e == Eleccion::Diferencias;
            let capa = Some((&mut v.mapa, planta));
            if fila(ui, t, "mapa", "Corte y relleno", "", elegidas, capa).clicked() {
                *e = Eleccion::Diferencias;
                tabla = Some(2);
            }
        });
        if let Some(i) = tabla {
            self.tabla = i;
        }
        if agregar {
            self.agregar_plataforma();
        }
        if elegir {
            let ctx = ui.ctx().clone();
            self.pedir(&ctx, Accion::Importar(None));
        }
    }

    fn agregar_plataforma(&mut self) {
        self.p.agregar_plataforma(self.camara.centro);
        self.seccion = self.p.seccion_inicial();
        self.ir_a(1);
    }

    fn propiedades(&mut self, ui: &mut Ui) {
        let t = self.t();
        let titulo = match self.eleccion {
            Eleccion::Puntos(Some(i)) => format!("Punto {}", self.p.fichas[i].nombre),
            Eleccion::Puntos(None) => "Puntos".to_owned(),
            Eleccion::Superficie => "Triángulos".to_owned(),
            Eleccion::Curvas => "Curvas de nivel".to_owned(),
            Eleccion::Breaklines => "Breaklines".to_owned(),
            Eleccion::Plataforma => "Plataforma P1".to_owned(),
            Eleccion::Diferencias => "Corte y relleno".to_owned(),
        };
        Self::cabecera(ui, &titulo);
        let (mut cambio, mut curvas, mut limite, mut agregar) = (false, false, false, false);
        let mut excluidos = None;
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
                            let q = p.puntos[i];
                            dato(ui, t, "Norte", &num(p.origen[1] + q.y, 3));
                            dato(ui, t, "Este", &num(p.origen[0] + q.x, 3));
                            dato(ui, t, "Cota", &num(q.z, 3));
                            dato(ui, t, "Código", &p.fichas[i].codigo);
                            ui.add_space(6.0);
                            if ui.button("No usar este punto").clicked() {
                                let mut e = p.excluidos.clone();
                                e.push(p.indices[i]);
                                e.sort_unstable();
                                excluidos = Some(e);
                            }
                        }
                        Eleccion::Puntos(None) => {
                            dato(ui, t, "Cantidad", &num(p.puntos.len() as f64, 0));
                            dato(ui, t, "Cota mínima", &format!("{} m", num(p.cota_min, 2)));
                            dato(ui, t, "Cota máxima", &format!("{} m", num(p.cota_max, 2)));
                            ui.label(RichText::new("Tocá un punto en la planta para ver sus datos.").color(t.texto_3));
                            if !p.excluidos.is_empty() {
                                ui.add_space(6.0);
                                dato(ui, t, "Sin usar", &num(p.excluidos.len() as f64, 0));
                                if ui.button("Volver a usar todos").clicked() {
                                    excluidos = Some(Vec::new());
                                }
                            }
                        }
                        Eleccion::Superficie => {
                            dato(ui, t, "Área", &format!("{} m²", num(p.tin.area(), 0)));
                            dato(ui, t, "Cantidad", &num(p.tin.caras.len() as f64, 0));
                            dato(ui, t, "Cota mínima", &format!("{} m", num(p.cota_min, 2)));
                            dato(ui, t, "Cota máxima", &format!("{} m", num(p.cota_max, 2)));
                            dato(ui, t, "Desnivel", &format!("{} m", num(p.cota_max - p.cota_min, 2)));
                            grupo(ui, "Borde del terreno");
                            let mut con_limite = p.lado_maximo.is_some();
                            if ui.checkbox(&mut con_limite, "Quitar triángulos largos").changed() {
                                p.lado_maximo = con_limite.then_some(lado_propuesto(&p.tin));
                                limite = true;
                            }
                            if let Some(l) = &mut p.lado_maximo {
                                limite |= campo(ui, t, "Lado máximo", l, " m", 1.0..=5000.0, 0.5);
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
                        }
                        Eleccion::Breaklines => {
                            dato(ui, t, "Cantidad", &num(p.breaklines.len() as f64, 0));
                            let largo: f64 = p
                                .breaklines
                                .iter()
                                .flat_map(|l| l.windows(2))
                                .map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y))
                                .sum();
                            dato(ui, t, "Largo total", &format!("{} m", num(largo, 1)));
                        }
                        Eleccion::Plataforma | Eleccion::Diferencias if !p.hay_plataforma => {
                            ui.label(RichText::new("Este terreno todavía no tiene plataforma.").color(t.texto_2));
                            ui.add_space(6.0);
                            agregar = ui.button("Agregar plataforma").clicked();
                        }
                        Eleccion::Plataforma => {
                            let (o, e, d) = (p.origen, p.esquina, p.extension);
                            let cotas = p.cota_min - 50.0..=p.cota_max + 50.0;
                            let f = &mut p.plataforma;
                            cambio |= campo(ui, t, "Cota", &mut f.cota, " m", cotas, 0.05);
                            cambio |= campo(ui, t, "Largo", &mut f.largo, " m", 1.0..=1000.0, 0.1);
                            cambio |= campo(ui, t, "Ancho", &mut f.ancho, " m", 1.0..=1000.0, 0.1);
                            for (nombre, k) in [("Norte", 1), ("Este", 0)] {
                                let mut v = o[k] + f.centro[k];
                                let rango = o[k] + e[k]..=o[k] + e[k] + d[k];
                                if campo(ui, t, nombre, &mut v, " m", rango, 0.1) {
                                    f.centro[k] = v - o[k];
                                    cambio = true;
                                }
                            }
                            grupo(ui, "Taludes (H:V)");
                            cambio |= campo(ui, t, "Corte", &mut f.talud_corte, " : 1", 0.25..=4.0, 0.05);
                            cambio |= campo(ui, t, "Relleno", &mut f.talud_relleno, " : 1", 0.5..=4.0, 0.05);
                            grupo(ui, "Volumen");
                            volumenes(ui, t, p);
                        }
                        Eleccion::Diferencias => {
                            volumenes(ui, t, p);
                            let extremo = |signo: f64| {
                                let v = p.mapa.dz.iter().flatten().map(|d| d * signo).fold(0.0, f64::max);
                                format!("{} m", num(v, 2))
                            };
                            grupo(ui, "Altura máxima");
                            dato(ui, t, "Corte", &extremo(-1.0));
                            dato(ui, t, "Relleno", &extremo(1.0));
                        }
                    }
                });
        });
        if cambio {
            self.p.recalcular();
        }
        if curvas {
            self.p.trazar_curvas();
        }
        if limite {
            self.p.limitar();
        }
        if let Some(excluidos) = excluidos {
            let e = Estado {
                excluidos,
                ..self.p.estado()
            };
            self.cambiar(e);
        }
        if agregar {
            self.agregar_plataforma();
        }
    }

    fn tablas(&mut self, ui: &mut Ui) {
        let t = self.t();
        Frame::new()
            .inner_margin(Margin {
                left: 14,
                right: 14,
                top: 4,
                bottom: 0,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 20.0;
                    for (i, n) in TABLAS.iter().enumerate() {
                        if pestana(ui, t, n, self.tabla == i).clicked() {
                            self.tabla = i;
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let n = match self.tabla {
                            0 => format!("{} puntos", num(self.p.puntos.len() as f64, 0)),
                            1 => self.resumen_seccion(),
                            _ if !self.p.hay_plataforma => String::new(),
                            _ => format!("Método de grilla, celdas de {} m", num(self.p.paso_volumen, 2)),
                        };
                        ui.label(RichText::new(n).color(t.texto_2));
                    });
                });
            });
        let y = ui.cursor().top() - 3.0;
        ui.painter()
            .hline(ui.max_rect().x_range(), y, Stroke::new(1.0, t.borde));
        self.marca = None;
        match self.tabla {
            0 => self.tabla_puntos(ui),
            1 => {
                let [a, b] = self.seccion;
                let largo = (b[0] - a[0]).hypot(b[1] - a[1]);
                let diseno = self.visibles().plataforma || self.visibles().mapa;
                self.marca = seccion::mostrar(ui, t, &self.p.seccion(self.seccion), largo, diseno);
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
        let (puntos, fichas, origen) = (&self.p.puntos, &self.p.fichas, self.p.origen);
        let clic = tabla(
            ui,
            t,
            &["Punto", "Norte (m)", "Este (m)", "Cota (m)", "Código"],
            puntos.len(),
            elegido,
            self.ir_a_fila.take(),
            |i| {
                let q = puntos[i];
                vec![
                    fichas[i].nombre.clone(),
                    num(origen[1] + q.y, 3),
                    num(origen[0] + q.x, 3),
                    num(q.z, 3),
                    fichas[i].codigo.clone(),
                ]
            },
        );
        if let Some(i) = clic {
            self.eleccion = Eleccion::Puntos(Some(i));
            self.ver.puntos = true;
            self.camara.centro = [puntos[i].x, puntos[i].y];
            self.camara.escala = self.camara.escala.max(24.0);
            self.camara.encuadrada = false;
        }
    }

    fn tabla_volumenes(&mut self, ui: &mut Ui) {
        let (t, f, v) = (self.t(), self.p.plataforma, self.p.volumen);
        let columnas = [
            "Plataforma",
            "Cota (m)",
            "Área (m²)",
            "Corte (m³)",
            "Relleno (m³)",
            "Corte − relleno (m³)",
        ];
        let clic = tabla(ui, t, &columnas, usize::from(self.p.hay_plataforma), None, None, |_| {
            vec![
                "P1".to_owned(),
                num(f.cota, 2),
                num(f.largo * f.ancho, 1),
                num(v.corte, 1),
                num(v.relleno, 1),
                con_signo(v.corte - v.relleno, 1),
            ]
        });
        if clic.is_some() {
            self.eleccion = Eleccion::Plataforma;
        }
    }

    fn lienzo(&mut self, ui: &mut Ui) {
        let t = self.t();
        let r = ui.max_rect();
        let visibles = self.visibles();
        if self.en_3d {
            let clave = (self.p.version, visibles.plataforma);
            if self.malla.as_ref().is_none_or(|(v, _)| *v != clave) {
                self.version_malla += 1;
                let area = self.p.extension[0] * self.p.extension[1];
                let paso = self.paso_malla.unwrap_or_else(|| paso_para(area, 0.25, 2.5e5));
                self.malla = Some((clave, Arc::new(Malla::nueva(&self.p, t, paso, clave.1))));
            }
            if let Some((_, m)) = &self.malla {
                vista3d::mostrar(ui, t, &mut self.orbita, m, self.version_malla, self.ver.curvas);
            }
            self.raton = None;
        } else {
            let encima = Encima {
                plataforma: self.eleccion == Eleccion::Plataforma,
                punto: match self.eleccion {
                    Eleccion::Puntos(i) => i,
                    _ => None,
                },
                seccion: (self.tabla == 1).then_some(&mut self.seccion),
                trazando: self.trazando,
                marca: self.marca,
            };
            let ev = planta::mostrar(ui, t, &self.p, &mut self.camara, &visibles, encima);
            self.raton = ev.raton;
            if let Some(d) = ev.mover {
                let c = &mut self.p.plataforma.centro;
                *c = [c[0] + d[0], c[1] + d[1]];
                self.p.recalcular();
            }
            if ev.seccion_lista {
                self.trazando = false;
            }
            match ev.clic {
                Some(Clic::Punto(i)) => {
                    self.eleccion = Eleccion::Puntos(Some(i));
                    self.tabla = 0;
                    self.ir_a_fila = Some(i);
                }
                Some(Clic::Plataforma) => self.eleccion = Eleccion::Plataforma,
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
                }
                separador(ui, t);
                if self.en_3d {
                    ui.label(RichText::new("Vertical").color(t.texto_2));
                    for k in [1.0, 2.0, 5.0] {
                        ui.selectable_value(&mut self.orbita.vertical, k, format!("×{k}"));
                    }
                } else {
                    if icono(ui, t, "seleccionar", "Seleccionar", !self.trazando, 28.0).clicked() {
                        self.trazando = false;
                    }
                    if icono(ui, t, "seccion", "Marcar una sección", self.trazando, 28.0).clicked() {
                        self.trazando = true;
                        self.tabla = 1;
                    }
                }
            });
        });
        if self.trazando {
            let texto = "Arrastrá sobre la planta de A hasta A′";
            let g = ui.painter();
            let gal = g.layout_no_wrap(texto.to_owned(), media(12.0), t.texto);
            let c = Rect::from_min_size(r.min + vec2(170.0, 17.0), gal.size() + vec2(20.0, 12.0));
            g.rect(c, 6.0, t.panel, Stroke::new(1.0, t.acento), egui::StrokeKind::Inside);
            g.galley(c.min + vec2(10.0, 6.0), gal, t.texto);
        }
    }

    fn estado(&mut self, ui: &mut Ui) {
        let t = self.t();
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 18.0;
            let chico = |s: String| RichText::new(s).size(12.0).color(t.texto_2);
            ui.label(chico(self.p.sistema.clone()));
            let origen = self.p.origen;
            if let Some(m) = self.raton {
                ui.label(chico(format!("N {}", num(origen[1] + m[1], 2))));
                ui.label(chico(format!("E {}", num(origen[0] + m[0], 2))));
                if let Some((z, fin)) = self.p.cotas(m[0], m[1]) {
                    ui.label(chico(format!("Terreno {} m", num(z, 2))));
                    let dz = fin - z;
                    if (self.visibles().plataforma || self.visibles().mapa) && dz.abs() > 1e-3 {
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

fn campo(
    ui: &mut Ui,
    t: &Tema,
    nombre: &str,
    v: &mut f64,
    unidad: &str,
    rango: std::ops::RangeInclusive<f64>,
    paso: f64,
) -> bool {
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size = vec2(110.0, 26.0);
        etiqueta(ui, t, nombre);
        ui.add(
            DragValue::new(v)
                .speed(paso)
                .range(rango)
                .suffix(unidad)
                .custom_formatter(|n, _| num(n, 2))
                // Con coma o con punto decimal; los miles con punto, como se muestran.
                .custom_parser(|s| anahi_formato::texto::numero(s.trim(), true).or_else(|| s.trim().parse().ok())),
        )
        .changed()
    })
    .inner
}

/// Corte, relleno y qué sobra o falta.
fn volumenes(ui: &mut Ui, t: &Tema, p: &Proyecto) {
    let v = p.volumen;
    dato(ui, t, "Corte", &format!("{} m³", num(v.corte, 1)));
    dato(ui, t, "Relleno", &format!("{} m³", num(v.relleno, 1)));
    let neto = v.corte - v.relleno;
    let nombre = if neto < 0.0 { "Falta" } else { "Sobra" };
    dato(ui, t, nombre, &format!("{} m³", num(neto.abs(), 1)));
    if p.taludes.iter().any(|s| s.pie.is_none()) {
        ui.label(RichText::new("El talud sale del levantamiento: el volumen es parcial.").color(t.corte));
    }
}

/// Tabla de filas iguales. Devuelve la fila tocada.
fn tabla(
    ui: &mut Ui,
    t: &Tema,
    columnas: &[&str],
    filas: usize,
    elegida: Option<usize>,
    ir_a: Option<usize>,
    celda: impl Fn(usize) -> Vec<String>,
) -> Option<usize> {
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
    for i in 0..columnas.len() {
        tb = tb.column(Column::initial(if i == 0 { 90.0 } else { 150.0 }).at_least(60.0));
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
                for valor in celda(i) {
                    f.col(|ui| {
                        ui.add_space(10.0);
                        ui.add(egui::Label::new(valor).selectable(false));
                    });
                }
                f.col(|_| {});
                if f.response().clicked() {
                    clic = Some(i);
                }
            });
        });
    clic
}

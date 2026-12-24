// SPDX-License-Identifier: GPL-3.0-or-later
//! El terreno abierto con su plataforma, y el levantamiento de ejemplo, que es generado.

use std::collections::HashMap;
use std::sync::Arc;

use anahi_formato::slm::{
    self, Ajeno, Caratula, Clase, Documento, Edicion, Factores, Fuente, Linea, Origen, Tipo, Vertice,
};
use anahi_formato::{PuntoLeido, texto};
use anahi_geom::{
    Banqueta, Caida, Comparacion, Cruce, Estadisticas, Explanacion, Franja, Plataforma, Punto, Repetidos, Suelo, Talud,
    Tin, Volumen, comparar, control, cruce_propio, explanar, paralela, se_superponen, unificar,
};

pub mod codigos;
pub mod edicion;
pub mod ejes;
pub mod fecha;
pub mod gis;
pub mod historial;
pub mod ifc;
pub mod importacion;
pub mod laminas;
pub mod lotes;
pub mod memoria;
pub mod norma;
pub mod numeros;
pub mod redes;
pub mod salidas;
pub mod sistema;
pub mod tablas;
pub mod titulo;
pub mod traer_ejes;

use anahi_redes::Red;
use lotes::Lotes;
use numeros::num;

const ESQUINA: [f64; 2] = [102.0, 112.0];
const EXTENSION: [f64; 2] = [150.0, 83.0];
/// Dos puntos a menos de esto en planta son el mismo (ADR 2).
pub const TOLERANCIA: f64 = 0.001;
/// Equidistancias que se ofrecen, en metros.
pub const EQUIDISTANCIAS: [f64; 7] = [0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0];
/// Una curva de cada cinco es maestra, como en la cartografía topográfica.
const CADA_MAESTRA: i64 = 5;
/// Celdas de la grilla de control, y su lado más fino.
const CELDAS_CONTROL: f64 = 2.5e5;
const PASO_CONTROL: f64 = 0.1;

pub struct Curva {
    pub cota: f64,
    pub maestra: bool,
    pub lineas: Vec<Vec<[f64; 2]>>,
}

/// Una plataforma con su nombre.
#[derive(Clone, Debug, PartialEq)]
pub struct Obra {
    pub nombre: String,
    pub forma: Plataforma,
}

impl Obra {
    /// Su cota, o entre cuáles va si cada vértice tiene la suya.
    pub fn cota_escrita(&self, decimales: usize) -> String {
        if !self.forma.por_vertice() {
            return num(self.forma.cota, decimales);
        }
        let [a, b] = self.forma.cotas_de_vertices().map(|z| num(z, decimales));
        if a == b { a } else { format!("{a} a {b}") }
    }
}

/// Volumen por una grilla independiente, para poner al lado del exacto.
#[derive(Clone, Copy)]
pub struct Control {
    pub paso: f64,
    pub volumen: Volumen,
    version: u64,
}

/// Punto de una sección: distancia desde el inicio, terreno y superficie final.
#[derive(Clone, Copy)]
pub struct Muestra {
    pub d: f64,
    pub terreno: f64,
    pub fin: f64,
}

/// Otro levantamiento de la misma obra.
#[derive(Clone, Debug)]
pub struct Comparado {
    pub fuente: Arc<Fuente>,
    pub excluidos: Vec<usize>,
    pub repetidos: Repetidos,
}

impl PartialEq for Comparado {
    fn eq(&self, o: &Self) -> bool {
        // Se compara en cada cuadro: el puntero evita recorrer miles de puntos.
        (Arc::ptr_eq(&self.fuente, &o.fuente) || self.fuente == o.fuente)
            && self.excluidos == o.excluidos
            && self.repetidos == o.repetidos
    }
}

/// Lo que la persona puede cambiar después de importar. Deshacer vuelve a uno anterior.
#[derive(Clone, Debug, PartialEq)]
pub struct Estado {
    pub edicion: Arc<Edicion>,
    pub excluidos: Vec<usize>,
    pub lineas: Vec<Linea>,
    pub equidistancia: f64,
    pub lado_maximo: Option<f64>,
    pub plataformas: Vec<Obra>,
    pub factores: Factores,
    pub ejes: Vec<slm::Eje>,
    /// Compartidos: el estado se compara en cada cuadro.
    pub lotes: Arc<Lotes>,
    pub redes: Arc<Vec<Red>>,
    pub comparado: Option<Comparado>,
    /// Nombre del sistema de coordenadas. Cambiarlo no mueve nada.
    pub sistema: String,
    pub caratula: Caratula,
}

/// Nombre de la fuente generada: así un ejemplo guardado sigue diciendo que no es real.
const EJEMPLO: &str = "Terreno de ejemplo (generado).csv";

/// Origen local del levantamiento, múltiplo de 1.000 m: restarlo es exacto en f64.
///
/// Sale de la mediana y no del mínimo: un punto en 0,0 no puede arrastrarlo.
pub fn origen_de(puntos: &[PuntoLeido]) -> [f64; 2] {
    let eje = |f: fn(&PuntoLeido) -> f64| {
        let mut v: Vec<f64> = puntos.iter().map(f).collect();
        v.sort_by(f64::total_cmp);
        (v.get(v.len() / 2).copied().unwrap_or(0.0) / 1000.0).floor() * 1000.0
    };
    [eje(|p| p.este), eje(|p| p.norte)]
}

pub fn local(p: &PuntoLeido, origen: [f64; 2]) -> Punto {
    Punto {
        x: p.este - origen[0],
        y: p.norte - origen[1],
        z: p.cota,
    }
}

pub struct Proyecto {
    pub nombre: String,
    pub sistema: String,
    pub caratula: Caratula,
    /// `true` si es el terreno inventado con que arranca la prueba.
    pub ejemplo: bool,
    /// Archivo importado, que no cambia nunca.
    pub fuente: Arc<Fuente>,
    pub edicion: Arc<Edicion>,
    /// Los de la fuente con sus cambios y después los agregados: es lo que se muestra y se exporta.
    pub fichas: Arc<Vec<PuntoLeido>>,
    /// Puntos que se eligió no usar.
    pub excluidos: Vec<usize>,
    /// Breaklines, contornos y huecos, como se guardan.
    pub lineas: Vec<Linea>,
    repetidos: Repetidos,
    ajeno: Ajeno,
    pub origen: [f64; 2],
    pub esquina: [f64; 2],
    pub extension: [f64; 2],
    /// Los de `fichas`, en el mismo orden, y cuáles se usan.
    pub puntos: Vec<Punto>,
    pub usado: Vec<bool>,
    /// Vértices de cada línea que están en uso, con su lugar en la línea.
    pub trazos: Vec<Vec<(usize, Punto)>>,
    /// Breaklines que se cruzan con cotas distintas.
    pub cruces: Vec<Cruce>,
    pub tin: Tin,
    /// Contornos y huecos que solo limitan el dibujo.
    solo_vista: [Vec<Poligono>; 2],
    vista: Option<Tin>,
    pub resumen: Estadisticas,
    /// Lado exterior máximo de un triángulo del borde.
    pub lado_maximo: Option<f64>,
    pub curvas: Vec<Curva>,
    pub equidistancia: f64,
    pub cota_min: f64,
    pub cota_max: f64,
    /// Un terreno recién importado todavía no tiene ninguna.
    pub plataformas: Vec<Obra>,
    pub factores: Factores,
    /// Superficie final: de acá salen los volúmenes, el mapa, la sección y el 3D.
    pub explanacion: Explanacion,
    pub taludes: Vec<Talud>,
    /// Pie de los taludes, y si es de corte.
    pub pies: Vec<([[f64; 2]; 2], bool)>,
    /// Mayor altura de corte y de relleno.
    pub alturas: [f64; 2],
    /// Caja de lo que se mueve: `[x0, y0, x1, y1]`.
    pub movido: [f64; 4],
    control: Option<Control>,
    /// Como se guardan, y ya calculados en el mismo orden.
    pub ejes: Vec<slm::Eje>,
    pub lotes: Arc<Lotes>,
    /// En coordenadas locales.
    pub redes: Arc<Vec<Red>>,
    /// Lo que cumple y lo que no, con el terreno terminado de ahora.
    pub control_de_redes: redes::Control,
    pub trazados: Vec<ejes::Trazado>,
    pub comparado: Option<Comparado>,
    otro: Option<Tin>,
    /// Qué cambió desde este terreno hasta el comparado.
    pub comparacion: Option<Comparacion>,
    /// Cambia con cada recálculo, para que el visor sepa cuándo subir la malla.
    pub version: u64,
    /// Sube con cada cambio de los ejes, que no tocan la superficie.
    pub version_ejes: u64,
    /// Plataformas y caminos juntos. `None` si no hay ningún camino armado.
    pub conjunto: Option<ejes::Conjunto>,
}

fn relieve(x: f64, y: f64) -> f64 {
    let (u, v) = (x / EXTENSION[0], y / EXTENSION[1]);
    104.4
        + 11.0 * u * u.sqrt()
        + 2.6 * (3.1 * u + 1.7 * v).sin() * (2.4 * v - 0.6).cos()
        + 2.2 * (-((u - 0.86).powi(2) * 18.0 + (v - 0.85).powi(2) * 9.0)).exp()
        - 1.8 * (-((u - 0.62).powi(2) * 26.0 + (v - 0.08).powi(2) * 12.0)).exp()
}

/// Generador congruencial: el mismo terreno en cada corrida.
struct Azar(u64);
impl Azar {
    fn sig(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 40) as f64 / (1u64 << 24) as f64
    }
}

fn de_franja(f: slm::Franja) -> Franja {
    match f {
        slm::Franja::HastaCota { cota, talud } => Franja::HastaCota { cota, talud },
        slm::Franja::Desnivel { sube, talud } => Franja::Desnivel { sube, talud },
        slm::Franja::Ancho { ancho, pendiente } => Franja::Ancho { ancho, pendiente },
    }
}

fn a_franja(f: Franja) -> slm::Franja {
    match f {
        Franja::HastaCota { cota, talud } => slm::Franja::HastaCota { cota, talud },
        Franja::Desnivel { sube, talud } => slm::Franja::Desnivel { sube, talud },
        Franja::Ancho { ancho, pendiente } => slm::Franja::Ancho { ancho, pendiente },
    }
}

/// Vértices en coordenadas locales.
type Poligono = Vec<[f64; 2]>;

/// Separación en planta entre el pie y la parte de arriba de un muro: una superficie no puede ser vertical.
const ESPESOR_MURO: f64 = 0.01;

/// Breaklines con cota propia. Un muro son dos: el pie y la parte de arriba.
fn quiebres(lineas: &[Linea], trazos: &[Vec<(usize, Punto)>]) -> Vec<Vec<Punto>> {
    let propias = (lineas.iter().zip(trazos))
        .filter(|(l, _)| l.clase == Clase::Breakline && l.tipo != Tipo::SobreTerreno)
        .map(|(l, t)| {
            let mut v: Vec<Punto> = t.iter().map(|(_, p)| *p).collect();
            v.dedup_by_key(|p| (p.x.to_bits(), p.y.to_bits()));
            (l.tipo, v)
        });
    propias
        .flat_map(|(tipo, pie)| {
            let arriba = match tipo {
                Tipo::Muro { alto, izquierda } => {
                    let d = if izquierda { ESPESOR_MURO } else { -ESPESOR_MURO };
                    Some(paralela(&pie, d, alto))
                }
                _ => None,
            };
            [Some(pie), arriba].into_iter().flatten()
        })
        .collect()
}

impl Proyecto {
    pub fn ejemplo() -> Result<Self, String> {
        let mut azar = Azar(7);
        let en = |u: f64, v: f64| {
            let (x, y) = (u * EXTENSION[0], v * EXTENSION[1]);
            // Milímetros, como los entrega una estación total.
            let r = |a: f64| (a * 1000.0).round() / 1000.0;
            Punto {
                x: r(ESQUINA[0] + x),
                y: r(ESQUINA[1] + y),
                z: r(relieve(x, y)),
            }
        };
        let (nx, ny) = (50_u32, 28_u32);
        let mut puntos = Vec::new();
        for j in 0..ny {
            for i in 0..nx {
                let borde = |k: u32, n: u32| if k == 0 || k == n - 1 { 0.0 } else { 0.8 };
                let u = (f64::from(i) + borde(i, nx) * (azar.sig() - 0.5)) / f64::from(nx - 1);
                let v = (f64::from(j) + borde(j, ny) * (azar.sig() - 0.5)) / f64::from(ny - 1);
                puntos.push(en(u, v));
            }
        }
        for _ in 0..20 {
            let (u, v) = (azar.sig(), azar.sig());
            puntos.push(en(u, v));
        }
        let origen = [435_000.0, 7_240_000.0];
        let lineas: Vec<Linea> = [
            [[0.03, 0.10], [0.12, 0.30], [0.15, 0.55], [0.10, 0.90]],
            [[0.20, 0.06], [0.30, 0.10], [0.44, 0.07], [0.60, 0.12]],
            [[0.80, 0.10], [0.84, 0.30], [0.82, 0.55], [0.88, 0.80]],
            [[0.25, 0.92], [0.40, 0.88], [0.55, 0.93], [0.72, 0.90]],
        ]
        .iter()
        .map(|l| {
            // Un punto cada 3 m, más o menos: una cuerda larga se despega del relieve.
            let mut v = Vec::new();
            for w in l.windows(2) {
                for k in 0..8 {
                    let f = f64::from(k) / 8.0;
                    v.push(en(w[0][0] + f * (w[1][0] - w[0][0]), w[0][1] + f * (w[1][1] - w[0][1])));
                }
            }
            Linea {
                clase: Clase::Breakline,
                tipo: Tipo::Normal,
                vertices: v
                    .iter()
                    .map(|p: &Punto| Vertice {
                        norte: origen[1] + p.y,
                        este: origen[0] + p.x,
                        cota: p.z,
                        punto: None,
                    })
                    .collect(),
            }
        })
        .collect();
        let mut csv = "Punto,Norte,Este,Cota,Código\n".to_owned();
        for (i, p) in puntos.iter().enumerate() {
            let (n, e) = (origen[1] + p.y, origen[0] + p.x);
            csv += &format!("{},{n:.3},{e:.3},{:.3},TN\n", i + 1, p.z);
        }
        let ajuste = texto::detectar(&csv).ajuste;
        let fuente = Fuente {
            archivo: EJEMPLO.to_owned(),
            puntos: Arc::new(texto::leer(&csv, &ajuste)?.puntos),
            caras: Vec::new(),
            origen: Origen::Texto(ajuste),
            sistema_original: None,
            original: csv.into_bytes(),
        };
        let mut p = Self::armar(
            Arc::new(fuente),
            Arc::default(),
            Vec::new(),
            lineas,
            Repetidos::Promedio,
        )?;
        p.nombre = "Terreno de ejemplo".to_owned();
        p.sistema = "WGS 84 / UTM 21S".to_owned();
        p.lado_maximo = None;
        p.plataformas.push(Obra {
            nombre: "P1".to_owned(),
            forma: Plataforma {
                vertices: Plataforma::rectangulo([ESQUINA[0] + 78.0, ESQUINA[1] + 42.0], 40.0, 26.0),
                cota: 109.5,
                talud_corte: 1.0,
                talud_relleno: 1.5,
                ..Plataforma::default()
            },
        });
        p.limitar();
        Ok(p)
    }

    /// Terreno recién importado, todavía sin plataforma.
    pub fn importado(
        fuente: Fuente,
        excluidos: Vec<usize>,
        lineas: Vec<Linea>,
        repetidos: Repetidos,
        sistema: &str,
    ) -> Result<Self, String> {
        let mut p = Self::armar(Arc::new(fuente), Arc::default(), excluidos, lineas, repetidos)?;
        sistema.clone_into(&mut p.sistema);
        p.limitar();
        Ok(p)
    }

    /// Proyecto guardado. `nombre` es el del archivo.
    pub fn desde(d: Documento, nombre: &str) -> Result<Self, String> {
        let repetidos = Repetidos::de_clave(&d.superficie.duplicados)
            .ok_or_else(|| format!("Regla de puntos repetidos desconocida: «{}».", d.superficie.duplicados))?;
        let mut p = Self::armar(Arc::new(d.fuente), d.edicion, d.excluidos, d.lineas, repetidos)?;
        nombre.clone_into(&mut p.nombre);
        p.ajeno = d.ajeno;
        let plataformas: Vec<Obra> = d
            .plataformas
            .into_iter()
            .map(|f| Obra {
                nombre: f.nombre,
                forma: Plataforma {
                    vertices: f
                        .vertices
                        .iter()
                        .map(|[n, e]| [e - p.origen[0], n - p.origen[1]])
                        .collect(),
                    cota: f.cota,
                    talud_corte: f.talud_corte,
                    talud_relleno: f.talud_relleno,
                    caida: f.caida.map(|c| Caida {
                        pendiente: c.pendiente,
                        acimut: c.acimut,
                    }),
                    desniveles: f.desniveles,
                    franjas: f.franjas.into_iter().map(de_franja).collect(),
                    banqueta_corte: f.banqueta_corte.map(|b| Banqueta {
                        cada: b.cada,
                        ancho: b.ancho,
                    }),
                    banqueta_relleno: f.banqueta_relleno.map(|b| Banqueta {
                        cada: b.cada,
                        ancho: b.ancho,
                    }),
                },
            })
            .collect();
        // Medidas absurdas no fallan: tardarían horas. Mejor decirlo.
        let sensata = plataformas.iter().all(|Obra { forma: f, .. }| {
            f.vertices.len() <= 2000
                && f.vertices.iter().flatten().all(|v| v.abs() < 1.0e6)
                && [f.talud_corte, f.talud_relleno]
                    .iter()
                    .all(|t| (0.01..=100.0).contains(t))
                && f.cota.abs() < 1.0e5
                && f.desniveles.iter().all(|z| z.abs() < 1.0e5)
                && (f.banqueta_corte.iter().chain(&f.banqueta_relleno)).all(|b| b.cada >= 0.1 && b.ancho >= 0.01)
                && f.franjas.len() <= 100
                && f.contorno()[0] < 1.0e5
                && f.cotas().iter().all(|z| z.abs() < 1.0e5)
        });
        let comparado = match d.comparado {
            Some(c) => Some(Comparado {
                repetidos: Repetidos::de_clave(&c.duplicados)
                    .ok_or_else(|| format!("Regla de puntos repetidos desconocida: «{}».", c.duplicados))?,
                fuente: Arc::new(c.fuente),
                excluidos: c.excluidos,
            }),
            None => None,
        };
        let lotes = Lotes::de_archivo(d.lotes, p.origen)?;
        let redes = redes::de_archivo(d.redes, p.origen)?;
        let curvas = (p.cota_max - p.cota_min) / d.superficie.equidistancia;
        if !sensata || curvas > 5000.0 {
            return Err("El proyecto trae medidas fuera de lo razonable.".to_owned());
        }
        p.aplicar(Estado {
            edicion: p.edicion.clone(),
            excluidos: p.excluidos.clone(),
            lineas: p.lineas.clone(),
            equidistancia: d.superficie.equidistancia,
            lado_maximo: d.superficie.lado_maximo,
            plataformas,
            factores: d.factores,
            ejes: d.ejes,
            lotes: Arc::new(lotes),
            redes: Arc::new(redes),
            comparado,
            sistema: d.sistema,
            caratula: d.caratula,
        })?;
        Ok(p)
    }

    pub fn documento(&self) -> Documento {
        Documento {
            sistema: self.sistema.clone(),
            caratula: self.caratula.clone(),
            fuente: Fuente::clone(&self.fuente),
            edicion: self.edicion.clone(),
            excluidos: self.excluidos.clone(),
            lineas: self.lineas.clone(),
            superficie: slm::Superficie {
                nombre: "Terreno natural".to_owned(),
                duplicados: self.repetidos.clave().to_owned(),
                lado_maximo: self.lado_maximo,
                equidistancia: self.equidistancia,
            },
            plataformas: self
                .plataformas
                .iter()
                .map(|Obra { nombre, forma: f }| slm::Plataforma {
                    nombre: nombre.clone(),
                    vertices: f
                        .vertices
                        .iter()
                        .map(|[x, y]| [self.origen[1] + y, self.origen[0] + x])
                        .collect(),
                    cota: f.cota,
                    talud_corte: f.talud_corte,
                    talud_relleno: f.talud_relleno,
                    caida: f.caida.map(|c| slm::Caida {
                        pendiente: c.pendiente,
                        acimut: c.acimut,
                    }),
                    desniveles: f.desniveles.clone(),
                    franjas: f.franjas.iter().copied().map(a_franja).collect(),
                    banqueta_corte: f.banqueta_corte.map(|b| slm::Banqueta {
                        cada: b.cada,
                        ancho: b.ancho,
                    }),
                    banqueta_relleno: f.banqueta_relleno.map(|b| slm::Banqueta {
                        cada: b.cada,
                        ancho: b.ancho,
                    }),
                })
                .collect(),
            factores: self.factores,
            ejes: self.ejes.clone(),
            lotes: self.lotes.a_archivo(self.origen),
            redes: redes::a_archivo(&self.redes, self.origen),
            comparado: self.comparado.as_ref().map(|c| slm::Comparado {
                fuente: Fuente::clone(&c.fuente),
                excluidos: c.excluidos.clone(),
                duplicados: c.repetidos.clave().to_owned(),
            }),
            ajeno: self.ajeno.clone(),
        }
    }

    pub fn estado(&self) -> Estado {
        Estado {
            edicion: self.edicion.clone(),
            excluidos: self.excluidos.clone(),
            lineas: self.lineas.clone(),
            equidistancia: self.equidistancia,
            lado_maximo: self.lado_maximo,
            plataformas: self.plataformas.clone(),
            factores: self.factores,
            ejes: self.ejes.clone(),
            lotes: self.lotes.clone(),
            redes: self.redes.clone(),
            comparado: self.comparado.clone(),
            sistema: self.sistema.clone(),
            caratula: self.caratula.clone(),
        }
    }

    /// Pasa a otro estado y recalcula. Si no se puede, deja todo como estaba.
    pub fn aplicar(&mut self, e: Estado) -> Result<(), String> {
        self.revisar(&e.plataformas)?;
        ejes::revisar(&e.ejes, self.origen)?;
        if e.lotes != self.lotes {
            e.lotes.revisar()?;
        }
        if e.redes != self.redes {
            redes::revisar(&e.redes)?;
        }
        let otro = match &e.comparado {
            Some(c) if self.comparado.as_ref() != Some(c) => Some(self.levantar(c)?),
            Some(_) => self.otro.take(),
            None => None,
        };
        if e.edicion != self.edicion || e.excluidos != self.excluidos || e.lineas != self.lineas {
            let nuevo = match Self::armar(self.fuente.clone(), e.edicion, e.excluidos, e.lineas, self.repetidos) {
                Ok(n) => n,
                Err(m) => {
                    if self.comparado == e.comparado {
                        self.otro = otro;
                    }
                    return Err(m);
                }
            };
            let anterior = std::mem::replace(self, nuevo);
            self.nombre = anterior.nombre;
            self.ajeno = anterior.ajeno;
            self.version = anterior.version;
        }
        self.sistema = e.sistema;
        self.caratula = e.caratula;
        self.equidistancia = e.equidistancia;
        self.lado_maximo = e.lado_maximo;
        self.plataformas = e.plataformas;
        self.factores = e.factores;
        self.ejes = e.ejes;
        self.lotes = e.lotes;
        self.redes = e.redes;
        (self.comparado, self.otro) = (e.comparado, otro);
        self.limitar();
        Ok(())
    }

    /// Triangula y propone la equidistancia y el límite de lado según los datos.
    fn armar(
        fuente: Arc<Fuente>,
        edicion: Arc<Edicion>,
        mut excluidos: Vec<usize>,
        lineas: Vec<Linea>,
        repetidos: Repetidos,
    ) -> Result<Self, String> {
        excluidos.sort_unstable();
        excluidos.dedup();
        let origen = origen_de(&fuente.puntos);
        let fichas = edicion::fichas(&fuente, &edicion);
        let puntos: Vec<Punto> = fichas.iter().map(|p| local(p, origen)).collect();
        let mut usado = vec![true; puntos.len()];
        for i in excluidos.iter().chain(&edicion.simplificados) {
            usado[*i] = false;
        }
        let en_uso: Vec<Punto> = (0..puntos.len()).filter(|i| usado[*i]).map(|i| puntos[i]).collect();
        let unicos = unificar(&en_uso, TOLERANCIA, repetidos);
        // Si varios puntos comparten el lugar, una línea que pasa por ahí usa la cota ya resuelta.
        let lugar = |p: &Punto| (p.x.to_bits(), p.y.to_bits());
        let resueltas: HashMap<_, f64> = if unicos.len() < en_uso.len() {
            unicos.iter().map(|p| (lugar(p), p.z)).collect()
        } else {
            HashMap::new()
        };
        let mut trazos: Vec<Vec<(usize, Punto)>> = lineas
            .iter()
            .map(|l| {
                let en = |(i, v): (usize, &Vertice)| match v.punto {
                    Some(k) if !usado[k] => None,
                    Some(k) => {
                        let p = puntos[k];
                        let z = resueltas.get(&lugar(&p)).copied().unwrap_or(p.z);
                        Some((i, Punto { z, ..p }))
                    }
                    None => Some((
                        i,
                        Punto {
                            x: v.este - origen[0],
                            y: v.norte - origen[1],
                            z: v.cota,
                        },
                    )),
                };
                l.vertices.iter().enumerate().filter_map(en).collect()
            })
            .collect();
        for (_, t) in (lineas.iter().zip(&mut trazos)).filter(|(l, _)| l.tipo == Tipo::Proximidad) {
            for (_, p) in t.iter_mut() {
                let lejos = |q: &Punto| (q.x - p.x).powi(2) + (q.y - p.y).powi(2);
                let cerca = unicos.iter().min_by(|a, b| lejos(a).total_cmp(&lejos(b)));
                *p = cerca.copied().unwrap_or(*p);
            }
            t.dedup_by_key(|(_, p)| lugar(p));
        }
        let breaklines = quiebres(&lineas, &trazos);
        let poligonos = |clase: Clase| -> Result<Vec<(bool, Poligono)>, String> {
            (0..lineas.len())
                .filter(|i| lineas[*i].clase == clase)
                .map(|i| {
                    let v: Vec<[f64; 2]> = trazos[i].iter().map(|(_, p)| [p.x, p.y]).collect();
                    let nombre = if clase == Clase::Hueco { "hueco" } else { "contorno" };
                    if v.len() < 3 {
                        return Err(format!("El {nombre} necesita al menos tres vértices."));
                    }
                    match cruce_propio(&v) {
                        Some([x, y]) => Err(format!(
                            "El {nombre} se cruza a sí mismo cerca de N {}, E {}.",
                            num(origen[1] + y, 2),
                            num(origen[0] + x, 2)
                        )),
                        None => Ok(v),
                    }
                    .map(|v| (lineas[i].tipo == Tipo::SoloVista, v))
                })
                .collect()
        };
        let separar = |v: Vec<(bool, Poligono)>| -> [Vec<Poligono>; 2] {
            let (vista, recorte): (Vec<_>, Vec<_>) = v.into_iter().partition(|(solo_vista, _)| *solo_vista);
            [recorte, vista].map(|v| v.into_iter().map(|(_, p)| p).collect())
        };
        let ([contornos, ver_contornos], [huecos, ver_huecos]) =
            (separar(poligonos(Clase::Contorno)?), separar(poligonos(Clase::Hueco)?));
        if unicos.len() < 3 {
            return Err("Hacen falta al menos tres puntos en lugares distintos.".to_owned());
        }
        let (mut tin, cruces) = Tin::nuevo(&unicos, &breaklines).map_err(|e| e.to_string())?;
        if tin.caras.is_empty() {
            return Err("Todos los puntos están sobre una misma recta: no forman una superficie.".to_owned());
        }
        let lados = |[a, b]: [[f64; 2]; 2]| [a, b].map(|[n, e]| [e - origen[0], n - origen[1]]);
        let lados: Vec<_> = edicion.lados.iter().map(|l| lados(*l)).collect();
        tin.fijar(&lados).map_err(|e| e.to_string())?;
        if !fuente.caras.is_empty() {
            tin.respetar(&en_planta(&fuente, &puntos)).map_err(|e| e.to_string())?;
        }
        let apoyadas: Vec<usize> = (0..lineas.len())
            .filter(|i| lineas[*i].tipo == Tipo::SobreTerreno)
            .collect();
        if !apoyadas.is_empty() {
            let v: Vec<Vec<[f64; 2]>> = (apoyadas.iter())
                .map(|i| trazos[*i].iter().map(|(_, p)| [p.x, p.y]).collect())
                .collect();
            tin.apoyar(&v).map_err(|e| e.to_string())?;
            for i in apoyadas {
                for (_, p) in &mut trazos[i] {
                    p.z = tin.cota(p.x, p.y).unwrap_or(p.z);
                }
            }
        }
        tin.recortar(contornos, huecos).map_err(|e| e.to_string())?;
        if tin.caras.is_empty() {
            return Err("Así no queda nada de terreno: revisá el contorno y los huecos.".to_owned());
        }
        // Una superficie que vino hecha ya dice hasta dónde llega.
        let lado = fuente.caras.is_empty().then(|| lado_propuesto(&tin));
        tin.limitar(lado);
        let caja = |eje: fn(&Punto) -> f64| {
            tin.vertices
                .iter()
                .filter(|p| p.z.is_finite())
                .map(eje)
                .fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)))
        };
        let ((x0, x1), (y0, y1), (cota_min, cota_max)) = (caja(|p| p.x), caja(|p| p.y), caja(|p| p.z));
        let equidistancia = EQUIDISTANCIAS
            .into_iter()
            .find(|e| (cota_max - cota_min) / e <= 30.0)
            .unwrap_or(10.0);
        Ok(Self {
            nombre: fuente.archivo.clone(),
            sistema: String::new(),
            caratula: Caratula::default(),
            ejemplo: fuente.archivo == EJEMPLO,
            fuente,
            edicion,
            fichas,
            excluidos,
            repetidos,
            lineas,
            ajeno: Ajeno::default(),
            origen,
            esquina: [x0, y0],
            extension: [x1 - x0, y1 - y0],
            puntos,
            usado,
            trazos,
            cruces,
            tin,
            solo_vista: [ver_contornos, ver_huecos],
            vista: None,
            resumen: Estadisticas::default(),
            lado_maximo: lado,
            curvas: Vec::new(),
            equidistancia,
            cota_min,
            cota_max,
            plataformas: Vec::new(),
            factores: Factores::default(),
            explanacion: Explanacion::default(),
            taludes: Vec::new(),
            pies: Vec::new(),
            alturas: [0.0; 2],
            movido: [0.0; 4],
            control: None,
            ejes: Vec::new(),
            lotes: Arc::default(),
            redes: Arc::default(),
            control_de_redes: redes::Control::default(),
            trazados: Vec::new(),
            comparado: None,
            otro: None,
            comparacion: None,
            version: 0,
            version_ejes: 0,
            conjunto: None,
        })
    }

    /// La parte de la superficie que se dibuja: toda, si ningún contorno la limita.
    pub fn a_dibujar(&self) -> &Tin {
        self.vista.as_ref().unwrap_or(&self.tin)
    }

    /// Rehace las curvas de nivel con la equidistancia elegida.
    pub fn trazar_curvas(&mut self) {
        let [contornos, huecos] = &self.solo_vista;
        self.vista = if contornos.is_empty() && huecos.is_empty() {
            None
        } else {
            // Si no se pudiera recortar, se dibuja todo.
            self.tin.recortada(contornos.clone(), huecos.clone()).ok()
        };
        if let Some(v) = &mut self.vista {
            v.limitar(self.lado_maximo);
        }
        let e = self.equidistancia;
        // El número de curva es entero: así ni la cota ni la maestra acumulan error.
        let (desde, hasta) = ((self.cota_min / e).ceil() as i64, (self.cota_max / e).ceil() as i64);
        self.curvas = (desde..hasta)
            .map(|k| Curva {
                cota: k as f64 * e,
                maestra: k % CADA_MAESTRA == 0,
                lineas: self.a_dibujar().curva(k as f64 * e),
            })
            .collect();
        self.version += 1;
    }

    /// Superficie del otro levantamiento, en las coordenadas locales de este.
    fn levantar(&self, c: &Comparado) -> Result<Tin, String> {
        let puntos: Vec<Punto> = c
            .fuente
            .puntos
            .iter()
            .enumerate()
            .filter(|(i, _)| !c.excluidos.contains(i))
            .map(|(_, p)| local(p, self.origen))
            .collect();
        let (mut tin, _) = Tin::nuevo(&unificar(&puntos, TOLERANCIA, c.repetidos), &[]).map_err(|e| e.to_string())?;
        if tin.caras.is_empty() {
            return Err("Con esos puntos no se forma una superficie.".to_owned());
        }
        if c.fuente.caras.is_empty() {
            let lado = lado_propuesto(&tin);
            tin.limitar(Some(lado));
        } else {
            let todos: Vec<Punto> = c.fuente.puntos.iter().map(|p| local(p, self.origen)).collect();
            tin.respetar(&en_planta(&c.fuente, &todos)).map_err(|e| e.to_string())?;
        }
        Ok(tin)
    }

    /// Las plataformas no se cruzan a sí mismas ni se pisan entre ellas.
    fn revisar(&self, plataformas: &[Obra]) -> Result<(), String> {
        for (i, Obra { nombre, forma }) in plataformas.iter().enumerate() {
            if forma.vertices.len() < 3 || forma.area() < 0.01 {
                return Err(format!("La plataforma {nombre} no tiene superficie."));
            }
            if let Some([x, y]) = cruce_propio(&forma.vertices) {
                return Err(format!(
                    "La plataforma {nombre} se cruza a sí misma cerca de N {}, E {}.",
                    num(self.origen[1] + y, 2),
                    num(self.origen[0] + x, 2)
                ));
            }
            if let Some(otra) = plataformas[..i].iter().find(|o| se_superponen(&o.forma, forma)) {
                return Err(format!("Las plataformas {} y {nombre} se superponen.", otra.nombre));
            }
        }
        Ok(())
    }

    /// Cambia las plataformas sin tocar el terreno. Si no se puede, deja las que estaban.
    pub fn poner_plataformas(&mut self, mut v: Vec<Obra>) -> Result<(), String> {
        self.redondear(&mut v);
        self.revisar(&v)?;
        let anteriores = std::mem::replace(&mut self.plataformas, v);
        if let Err(e) = self.recalcular() {
            self.plataformas = anteriores;
            return self.recalcular().and(Err(e));
        }
        Ok(())
    }

    /// Plataforma nueva con ese polígono, a nivel del terreno. Devuelve su lugar en la lista.
    pub fn agregar_plataforma(&mut self, vertices: Vec<[f64; 2]>) -> Result<usize, String> {
        // La cota media del terreno en los vértices es la que menos tierra mueve, más o menos.
        let cotas: Vec<f64> = vertices.iter().filter_map(|v| self.tin.cota(v[0], v[1])).collect();
        if cotas.is_empty() {
            return Err("La plataforma queda fuera del terreno.".to_owned());
        }
        let z = cotas.iter().sum::<f64>() / cotas.len() as f64;
        let nombre = (1..)
            .map(|k| format!("P{k}"))
            .find(|n| self.plataformas.iter().all(|o| o.nombre != *n))
            .unwrap_or_default();
        let mut v = self.plataformas.clone();
        // Los taludes de la última: en una obra suelen ser los mismos.
        let taludes = v
            .last()
            .map_or((1.0, 1.5), |o| (o.forma.talud_corte, o.forma.talud_relleno));
        v.push(Obra {
            nombre,
            forma: Plataforma {
                vertices,
                cota: (z * 20.0).round() / 20.0,
                talud_corte: taludes.0,
                talud_relleno: taludes.1,
                ..Plataforma::default()
            },
        });
        self.poner_plataformas(v)?;
        Ok(self.plataformas.len() - 1)
    }

    /// Rampa desde el medio de un lado de la plataforma `k` hasta el terreno, para arriba o para abajo según haga
    /// falta. `pendiente` es tangente. Queda como una plataforma más, con una cota por vértice.
    pub fn agregar_rampa(&mut self, k: usize, lado: usize, ancho: f64, pendiente: f64) -> Result<usize, String> {
        let o = self.plataformas.get(k).ok_or("Esa plataforma ya no está.")?;
        let f = &o.forma;
        let n = f.vertices.len();
        let (Some(a), Some(b)) = (
            f.vertices.get(lado).copied(),
            f.vertices.get((lado + 1) % n.max(1)).copied(),
        ) else {
            return Err("Ese lado ya no está.".to_owned());
        };
        let largo = (b[0] - a[0]).hypot(b[1] - a[1]);
        if !(ancho > 0.0 && pendiente > 0.0) || ancho > largo + 1e-9 {
            return Err(format!("La rampa no entra: ese lado mide {} m.", num(largo, 2)));
        }
        let eje = [(b[0] - a[0]) / largo, (b[1] - a[1]) / largo];
        let adentro = f.contiene([
            f64::midpoint(a[0], b[0]) - 1e-4 * eje[1],
            f64::midpoint(a[1], b[1]) + 1e-4 * eje[0],
        ]);
        let giro = if adentro { 1.0 } else { -1.0 };
        let afuera = [giro * eje[1], -giro * eje[0]];
        // Sale de donde terminan las franjas.
        let [corre, z_fin] = f.contorno();
        let (za, zb) = (f.cota_en(a) + z_fin - f.cota, f.cota_en(b) + z_fin - f.cota);
        let punta = |s: f64, d: f64| {
            let q = [0, 1].map(|i| a[i] + s * eje[i] + (corre + d) * afuera[i]);
            (q, za + (zb - za) * s / largo)
        };
        let medio = |d: f64| punta(largo / 2.0, d);
        let falta = |d: f64| -> Option<f64> {
            let ([x, y], z) = medio(d);
            Some(self.tin.cota(x, y)? - z)
        };
        let fuera = || "La rampa sale del terreno antes de llegar: probá con más pendiente u otro lado.".to_owned();
        let sube = falta(0.0).ok_or_else(fuera)?;
        if sube.abs() < 0.02 {
            return Err("Ahí el terreno ya está a la altura de la plataforma: no hace falta una rampa.".to_owned());
        }
        let signo = sube.signum();
        let queda = |d: f64| falta(d).map(|z| signo * z - pendiente * d);
        let (mut d0, mut d1) = (0.0, 0.25);
        while queda(d1).ok_or_else(fuera)? > 0.0 {
            (d0, d1) = (d1, d1 + 0.25);
        }
        for _ in 0..40 {
            let m = f64::midpoint(d0, d1);
            if queda(m).is_some_and(|z| z > 0.0) {
                d0 = m
            } else {
                d1 = m
            }
        }
        let (s0, s1) = ((largo - ancho) / 2.0, f64::midpoint(largo, ancho));
        let esquinas = [(s0, 0.0), (s1, 0.0), (s1, d1), (s0, d1)].map(|(s, d)| {
            let (q, z) = punta(s, d);
            (q, z + signo * pendiente * d)
        });
        let nombre = (1..)
            .map(|k| format!("Rampa {k}"))
            .find(|n| self.plataformas.iter().all(|o| o.nombre != *n))
            .unwrap_or_default();
        let rampa = Obra {
            nombre,
            forma: Plataforma {
                vertices: esquinas.map(|e| e.0).to_vec(),
                cota: z_fin,
                desniveles: esquinas.map(|e| e.1 - z_fin).to_vec(),
                talud_corte: f.talud_corte,
                talud_relleno: f.talud_relleno,
                ..Plataforma::default()
            },
        };
        let mut v = self.plataformas.clone();
        v.push(rampa);
        self.poner_plataformas(v)?;
        Ok(self.plataformas.len() - 1)
    }

    /// Rectángulo de tamaño razonable para este terreno, en `cerca` si ahí hay terreno libre.
    pub fn rectangulo_nuevo(&self, cerca: [f64; 2]) -> Vec<[f64; 2]> {
        let lado = |maximo: f64| {
            let l = maximo.min(0.3 * self.extension[0].min(self.extension[1]));
            (l * 2.0).round().max(2.0) / 2.0
        };
        let (largo, ancho) = (lado(40.0), lado(26.0));
        let libre = |c: &[f64; 2]| {
            let f = Plataforma {
                vertices: Plataforma::rectangulo(*c, largo, ancho),
                cota: 0.0,
                talud_corte: 1.0,
                talud_relleno: 1.0,
                ..Plataforma::default()
            };
            self.tin.cota(c[0], c[1]).is_some() && !self.plataformas.iter().any(|o| se_superponen(&o.forma, &f))
        };
        let en_caras = self
            .tin
            .caras
            .iter()
            .step_by((self.tin.caras.len() / 200).max(1))
            .map(|c| {
                let [a, b, d] = c.map(|i| self.tin.vertices[i]);
                [(a.x + b.x + d.x) / 3.0, (a.y + b.y + d.y) / 3.0]
            });
        let centro = [cerca, self.centro()].into_iter().chain(en_caras).find(libre);
        Plataforma::rectangulo(centro.unwrap_or(cerca), largo, ancho)
    }

    /// Cambia el límite de lado del borde y rehace lo que depende de la superficie.
    pub fn limitar(&mut self) {
        self.tin.limitar(self.lado_maximo);
        self.resumen = self.tin.estadisticas();
        if !self.tin.caras.is_empty() {
            (self.cota_min, self.cota_max) = (self.resumen.cota_min, self.resumen.cota_max);
        }
        self.comparacion = self.otro.as_ref().map(|o| comparar(&self.tin, o));
        self.trazar_curvas();
        // Lo que podía fallar ya se revisó antes de llegar acá; si igual falla, no hay diseño que mostrar.
        if self.recalcular().is_err() {
            self.explanacion = Explanacion::default();
        }
    }

    /// Los vértices se guardan en coordenadas del sistema: se redondean a lo que ahí se puede
    /// escribir, y un proyecto abierto da los mismos números que antes de guardarlo.
    fn redondear(&self, v: &mut [Obra]) {
        for q in v.iter_mut().flat_map(|o| &mut o.forma.vertices) {
            for (c, o) in q.iter_mut().zip(self.origen) {
                *c = (o + *c) - o;
            }
        }
    }

    pub fn formas(&self) -> Vec<Plataforma> {
        self.plataformas.iter().map(|o| o.forma.clone()).collect()
    }

    fn recalcular(&mut self) -> Result<(), String> {
        self.version += 1;
        let mut v = std::mem::take(&mut self.plataformas);
        self.redondear(&mut v);
        self.plataformas = v;
        let formas = self.formas();
        self.explanacion = explanar(&self.tin, &formas).map_err(|k| {
            format!(
                "No pude calcular los taludes de la plataforma {}: revisá sus vértices.",
                self.plataformas[k].nombre
            )
        })?;
        self.taludes = self.explanacion.taludes(&formas, 1.0);
        self.pies.clear();
        self.alturas = [0.0; 2];
        self.movido = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for q in self.explanacion.piezas.iter().filter(|q| q.suelo != Suelo::Natural) {
            let corte = q.suelo == Suelo::Corte;
            for (i, a) in q.vertices.iter().enumerate() {
                let b = &q.vertices[(i + 1) % q.vertices.len()];
                let alto = &mut self.alturas[usize::from(!corte)];
                *alto = alto.max((a[3] - a[2]).abs());
                let m = &mut self.movido;
                *m = [m[0].min(a[0]), m[1].min(a[1]), m[2].max(a[0]), m[3].max(a[1])];
                let llega = |v: &[f64; 4]| (v[3] - v[2]).abs() < 1e-9;
                if q.lado.is_some() && llega(a) && llega(b) {
                    self.pies.push(([[a[0], a[1]], [b[0], b[1]]], corte));
                }
            }
        }
        self.recorrer_ejes();
        self.controlar_redes();
        Ok(())
    }

    /// Cota del terreno y, según se pida, la del otro levantamiento o la final.
    pub fn cotas_de(&self, x: f64, y: f64, comparada: bool) -> Option<(f64, f64)> {
        if comparada {
            Some((self.tin.cota(x, y)?, self.otro.as_ref()?.cota(x, y)?))
        } else {
            self.cotas(x, y)
        }
    }

    pub fn volumen(&self) -> Volumen {
        self.explanacion.total()
    }

    /// Volumen por grilla; se calcula la primera vez que se pide después de cada cambio.
    pub fn control(&mut self) -> Option<Control> {
        if self.control.is_none_or(|c| c.version != self.version) {
            let [x0, y0, x1, y1] = self.movido;
            if x1 <= x0 {
                return None;
            }
            let paso = ((x1 - x0) * (y1 - y0) / CELDAS_CONTROL).sqrt().max(PASO_CONTROL);
            let paso = (paso * 100.0).ceil() / 100.0;
            // Con una celda de margen, para que lo de afuera también se controle.
            let zona = [x0 - paso, y0 - paso, x1 + paso, y1 + paso];
            self.control = control(&self.tin, &self.formas(), zona, paso).map(|volumen| Control {
                paso,
                volumen,
                version: self.version,
            });
        }
        self.control
    }

    /// Cota del terreno y de la superficie final.
    pub fn cotas(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        self.tin
            .cota(x, y)
            .map(|z| (z, z + self.explanacion.en(x, y).map_or(0.0, |(_, dz)| dz)))
    }

    /// Sección recta entre dos puntos. Fuera del levantamiento no hay muestra.
    ///
    /// Con `comparada`, la superficie final es la del otro levantamiento.
    pub fn seccion(&self, [a, b]: [[f64; 2]; 2], comparada: bool) -> Vec<Muestra> {
        const TRAMOS: u32 = 600;
        let largo = (b[0] - a[0]).hypot(b[1] - a[1]);
        (0..=TRAMOS)
            .filter_map(|i| {
                let t = f64::from(i) / f64::from(TRAMOS);
                self.cotas_de(a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1]), comparada)
                    .map(|(terreno, fin)| Muestra {
                        d: t * largo,
                        terreno,
                        fin,
                    })
            })
            .collect()
    }

    /// Sección inicial: de oeste a este por el medio de la primera plataforma o del terreno.
    pub fn seccion_inicial(&self) -> [[f64; 2]; 2] {
        let Some(o) = self.plataformas.first() else {
            let (c, m) = (self.centro(), self.extension[0] / 2.0);
            return [[c[0] - m, c[1]], [c[0] + m, c[1]]];
        };
        let ([x0, y0], [x1, y1]) = extremos(&o.forma.vertices);
        let y = f64::midpoint(y0, y1);
        [[x0 - 20.0, y], [x1 + 20.0, y]]
    }

    pub fn en_uso(&self) -> usize {
        self.usado.iter().filter(|u| **u).count()
    }

    /// Vértice de breakline en un punto o en un lugar del terreno; `None` si ahí no hay cota.
    pub fn vertice(&self, lugar: [f64; 2], punto: Option<usize>) -> Option<Vertice> {
        let p = match punto {
            Some(i) => self.puntos[i],
            None => Punto {
                x: lugar[0],
                y: lugar[1],
                z: self.tin.cota(lugar[0], lugar[1])?,
            },
        };
        Some(Vertice {
            norte: self.origen[1] + p.y,
            este: self.origen[0] + p.x,
            // Al milímetro, como un punto medido.
            cota: (p.z * 1000.0).round() / 1000.0,
            punto,
        })
    }

    pub fn centro(&self) -> [f64; 2] {
        [
            self.esquina[0] + self.extension[0] / 2.0,
            self.esquina[1] + self.extension[1] / 2.0,
        ]
    }
}

/// Triángulos de la fuente, en coordenadas locales.
fn en_planta(f: &Fuente, puntos: &[Punto]) -> Vec<[[f64; 2]; 3]> {
    let caras = f.caras.iter();
    caras.map(|c| c.map(|i| [puntos[i].x, puntos[i].y])).collect()
}

/// Cuatro lados típicos, redondeados a 5 m: deja pasar los huecos normales y corta los
/// entrantes del borde.
pub fn lado_propuesto(tin: &Tin) -> f64 {
    (4.0 * tin.lado_mediano() / 5.0).ceil().max(1.0) * 5.0
}

/// Esquinas de la caja de unos puntos.
pub fn extremos(v: &[[f64; 2]]) -> ([f64; 2], [f64; 2]) {
    v.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(a, b), q| {
        ([a[0].min(q[0]), a[1].min(q[1])], [b[0].max(q[0]), b[1].max(q[1])])
    })
}

/// Centro, largo, ancho y giro en radianes si el polígono es un rectángulo.
pub fn rectangulo(v: &[[f64; 2]]) -> Option<([f64; 2], f64, f64, f64)> {
    let [a, b, c, d] = v else { return None };
    let (u, w) = ([b[0] - a[0], b[1] - a[1]], [d[0] - a[0], d[1] - a[1]]);
    let (largo, ancho) = (u[0].hypot(u[1]), w[0].hypot(w[1]));
    let cierra = (a[0] + c[0] - b[0] - d[0]).hypot(a[1] + c[1] - b[1] - d[1]) < 1e-6;
    let recto = (u[0] * w[0] + u[1] * w[1]).abs() < 1e-6 * largo * ancho;
    let centro = [f64::midpoint(a[0], c[0]), f64::midpoint(a[1], c[1])];
    (cierra && recto).then(|| (centro, largo, ancho, u[1].atan2(u[0])))
}

/// Rectángulo con el largo girado desde el este hacia el norte.
pub fn vertices_de(centro: [f64; 2], largo: f64, ancho: f64, giro: f64) -> Vec<[f64; 2]> {
    let (s, c) = giro.sin_cos();
    Plataforma::rectangulo([0.0; 2], largo, ancho)
        .iter()
        .map(|[x, y]| [centro[0] + x * c - y * s, centro[1] + x * s + y * c])
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use super::*;

    #[test]
    fn el_control_por_grilla_da_lo_mismo() {
        let mut p = Proyecto::ejemplo().unwrap();
        let (v, c) = (p.volumen(), p.control().unwrap());
        assert!((c.volumen.corte / v.corte - 1.0).abs() < 2e-3, "{v:?} {:?}", c.volumen);
        assert!((c.volumen.relleno / v.relleno - 1.0).abs() < 2e-3);
        assert!(p.pies.len() > 20 && p.explanacion.abiertos.is_empty());
    }

    #[test]
    fn rectangulos_girados() {
        let v = vertices_de([10.0, 20.0], 40.0, 26.0, 0.3);
        let (c, largo, ancho, giro) = rectangulo(&v).unwrap();
        for (a, b) in [(c[0], 10.0), (c[1], 20.0), (largo, 40.0), (ancho, 26.0), (giro, 0.3)] {
            assert!((a - b).abs() < 1e-9);
        }
        assert!(rectangulo(&v[..3]).is_none());
        assert!(rectangulo(&[[0.0, 0.0], [4.0, 0.0], [5.0, 2.0], [1.0, 2.0]]).is_none());
    }

    #[test]
    fn plataformas_que_no_valen_dejan_las_que_estaban() {
        let mut p = Proyecto::ejemplo().unwrap();
        let (antes, volumen) = (p.estado(), p.volumen());
        assert!(p.agregar_plataforma(p.plataformas[0].forma.vertices.clone()).is_err());
        assert!(p.agregar_plataforma(vec![[0.0, 0.0], [5.0, 0.0], [5.0, 5.0]]).is_err());
        let m = |v: [[f64; 2]; 4]| v.map(|[x, y]| [130.0 + x, 130.0 + y]).to_vec();
        assert!(
            p.agregar_plataforma(m([[0.0, 0.0], [9.0, 9.0], [9.0, 0.0], [0.0, 9.0]]))
                .is_err()
        );
        assert_eq!((p.estado(), p.volumen()), (antes, volumen));
        let k = p
            .agregar_plataforma(m([[0.0, 0.0], [9.0, 0.0], [9.0, 9.0], [0.0, 9.0]]))
            .unwrap();
        assert_eq!(
            (k, p.plataformas[1].nombre.as_str(), p.explanacion.volumenes.len()),
            (1, "P2", 2)
        );
        assert!(p.rectangulo_nuevo(p.centro()) != p.rectangulo_nuevo([1e6, 0.0]) || !p.plataformas.is_empty());
    }

    #[test]
    fn una_curva_de_cada_cinco_es_maestra() {
        let mut p = Proyecto::ejemplo().unwrap();
        for e in EQUIDISTANCIAS {
            p.equidistancia = e;
            p.trazar_curvas();
            for c in &p.curvas {
                let k = c.cota / (5.0 * e);
                assert_eq!(c.maestra, (k - k.round()).abs() < 1e-9);
                assert!(!c.lineas.is_empty());
            }
        }
    }

    #[test]
    fn la_seccion_sigue_al_terreno_y_a_la_plataforma() {
        let p = Proyecto::ejemplo().unwrap();
        let m = p.seccion(p.seccion_inicial(), false);
        assert!((m[m.len() - 1].d - 80.0).abs() < 1e-9);
        assert!((m[0].fin - m[0].terreno).abs() < 1e-9);
        assert!((m[m.len() / 2].fin - 109.5).abs() < 1e-9);
    }

    fn terreno(puntos: Vec<Punto>) -> Result<Proyecto, String> {
        let puntos = puntos
            .iter()
            .map(|p| PuntoLeido {
                linea: 1,
                nombre: String::new(),
                norte: p.y,
                este: p.x,
                cota: p.z,
                codigo: String::new(),
            })
            .collect();
        let fuente = Fuente {
            archivo: "prueba.csv".to_owned(),
            original: Vec::new(),
            origen: Origen::LandXml,
            sistema_original: None,
            puntos: Arc::new(puntos),
            caras: Vec::new(),
        };
        Proyecto::importado(fuente, Vec::new(), Vec::new(), Repetidos::Promedio, "")
    }

    /// Las del ejemplo, una breakline por puntos, un contorno y un hueco.
    fn con_lineas(p: &Proyecto) -> Vec<Linea> {
        let mut l = p.lineas.clone();
        let en = |x: f64, y: f64| Vertice {
            norte: p.origen[1] + y,
            este: p.origen[0] + x,
            cota: 0.0,
            punto: None,
        };
        l.push(Linea {
            clase: Clase::Breakline,
            tipo: Tipo::Normal,
            vertices: [60, 700, 1300].map(|i| p.vertice([0.0; 2], Some(i)).unwrap()).to_vec(),
        });
        l.push(Linea {
            clase: Clase::Contorno,
            tipo: Tipo::Normal,
            vertices: vec![en(110.0, 115.0), en(240.0, 120.0), en(235.0, 190.0), en(105.0, 188.0)],
        });
        l.push(Linea {
            clase: Clase::Hueco,
            tipo: Tipo::Normal,
            vertices: vec![en(120.0, 130.0), en(135.0, 130.0), en(135.0, 145.0)],
        });
        l
    }

    #[test]
    fn contorno_hueco_y_puntos_enlazados() {
        let mut p = Proyecto::ejemplo().unwrap();
        let area = p.resumen.area;
        let lineas = con_lineas(&p);
        p.aplicar(Estado {
            lineas: lineas.clone(),
            ..p.estado()
        })
        .unwrap();
        // Los dos polígonos están enteros adentro de lo medido: el área sale de la fórmula.
        let gauss = |v: &[Vertice]| {
            (0..v.len())
                .map(|i| (v[i], v[(i + 1) % v.len()]))
                .map(|(a, b)| {
                    (a.este - v[0].este) * (b.norte - v[0].norte) - (b.este - v[0].este) * (a.norte - v[0].norte)
                })
                .sum::<f64>()
                .abs()
                / 2.0
        };
        let esperada = gauss(&lineas[5].vertices) - gauss(&lineas[6].vertices);
        assert!(
            (p.resumen.area - esperada).abs() < 1e-6,
            "{} {esperada}",
            p.resumen.area
        );
        assert!(p.cotas(130.0, 133.0).is_none() && p.cotas(104.0, 150.0).is_none());
        // Al sacar un punto, la breakline que lo usaba lo saltea; al volver, lo recupera.
        let trazo = p.trazos[4].clone();
        assert_eq!(trazo.len(), 3);
        p.aplicar(Estado {
            excluidos: vec![700],
            ..p.estado()
        })
        .unwrap();
        assert_eq!(p.trazos[4].iter().map(|(i, _)| *i).collect::<Vec<_>>(), [0, 2]);
        p.aplicar(Estado {
            excluidos: Vec::new(),
            ..p.estado()
        })
        .unwrap();
        assert_eq!(p.trazos[4], trazo);
        // Sin líneas nuevas, el terreno del principio.
        p.aplicar(Estado {
            lineas: lineas[..4].to_vec(),
            ..p.estado()
        })
        .unwrap();
        assert_eq!(p.resumen.area, area);
        // Un contorno en moño o que no deja nada se rechaza sin romper lo que había.
        for orden in [[0, 2, 1, 3], [0, 0, 1, 2]] {
            let mut malas = lineas.clone();
            malas[5].vertices = orden.map(|i| lineas[5].vertices[i]).to_vec();
            assert!(
                p.aplicar(Estado {
                    lineas: malas,
                    ..p.estado()
                })
                .is_err()
            );
        }
        assert_eq!((p.resumen.area, p.lineas.len()), (area, 4));
    }

    #[test]
    fn una_breakline_usa_la_cota_resuelta_de_los_repetidos() {
        let p = |x: f64, y: f64, z: f64| Punto { x, y, z };
        let mut t = terreno(vec![
            p(0.0, 0.0, 1.0),
            p(10.0, 0.0, 1.0),
            p(10.0, 10.0, 1.0),
            p(0.0, 10.0, 1.0),
            p(5.0, 5.0, 1.0),
            p(5.0, 5.0, 3.0),
        ])
        .unwrap();
        assert_eq!(t.cotas(5.0, 5.0).unwrap().0, 2.0);
        let vertices = [0, 4, 2].map(|i| t.vertice([0.0; 2], Some(i)).unwrap()).to_vec();
        t.aplicar(Estado {
            lineas: vec![Linea {
                clase: Clase::Breakline,
                tipo: Tipo::Normal,
                vertices,
            }],
            ..t.estado()
        })
        .unwrap();
        assert_eq!(t.cotas(5.0, 5.0).unwrap().0, 2.0);
    }

    #[test]
    fn abrir_lo_guardado_da_los_mismos_numeros() {
        let mut p = Proyecto::ejemplo().unwrap();
        p.plataformas[0].forma.vertices = vertices_de([180.0 + 1.0 / 3.0, 154.123_456_789_1], 40.0, 26.0, 0.2);
        p.plataformas.push(Obra {
            nombre: "Playón".to_owned(),
            forma: Plataforma {
                vertices: vec![[140.1, 140.2], [160.3, 141.0], [150.0, 150.0 + 1.0 / 7.0]],
                ..p.plataformas[0].forma.clone()
            },
        });
        p.comparado = None;
        let otro = Comparado {
            fuente: p.fuente.clone(),
            excluidos: vec![5, 900],
            repetidos: Repetidos::Ultimo,
        };
        p.factores = Factores {
            esponjamiento: 1.3,
            compactacion: 1.1,
        };
        p.equidistancia = 0.25;
        p.aplicar(Estado {
            excluidos: vec![3, 700],
            lineas: con_lineas(&p),
            lado_maximo: Some(12.5),
            comparado: Some(otro),
            ..p.estado()
        })
        .unwrap();
        let b = slm::escribir(&p.documento()).unwrap();
        let q = Proyecto::desde(slm::leer(&b).unwrap(), "obra").unwrap();
        assert_eq!(q.estado(), p.estado());
        assert_eq!(q.documento(), p.documento());
        // Idénticos, no parecidos.
        let (a, b) = (q.comparacion.as_ref().unwrap(), p.comparacion.as_ref().unwrap());
        assert_eq!((a.volumen, a.area), (b.volumen, b.area));
        assert!(b.volumen.corte + b.volumen.relleno > 0.0);
        assert_eq!(q.explanacion.volumenes, p.explanacion.volumenes);
        assert!(p.volumen().corte > 0.0);
        assert_eq!(q.tin.vertices, p.tin.vertices);
        assert_eq!(q.tin.caras, p.tin.caras);
        assert_eq!((q.en_uso(), q.nombre.as_str(), q.ejemplo), (1418, "obra", true));
    }

    #[test]
    fn excluir_y_volver_atras() {
        let mut p = Proyecto::ejemplo().unwrap();
        let (antes, volumen, version) = (p.estado(), p.volumen(), p.version);
        let terreno = (p.tin.vertices.clone(), p.tin.caras.clone());
        // El punto más cercano al centro de la plataforma: sacarlo tiene que cambiar el volumen.
        let c = rectangulo(&p.plataformas[0].forma.vertices).unwrap().0;
        let d = |i: usize| (p.puntos[i].x - c[0]).hypot(p.puntos[i].y - c[1]);
        let dentro = (0..p.puntos.len()).min_by(|a, b| d(*a).total_cmp(&d(*b))).unwrap();
        p.aplicar(Estado {
            excluidos: vec![dentro],
            ..antes.clone()
        })
        .unwrap();
        assert_eq!((p.en_uso(), p.usado[dentro]), (1419, false));
        assert_ne!(p.volumen(), volumen);
        p.aplicar(antes.clone()).unwrap();
        assert_eq!((p.estado(), p.volumen()), (antes, volumen));
        // El terreno exacto, no uno parecido.
        assert!(p.tin.vertices == terreno.0 && p.tin.caras == terreno.1);
        assert!(p.version > version);
        // Un cambio imposible no rompe lo que había.
        let todos = Estado {
            excluidos: (0..1420).collect(),
            lineas: Vec::new(),
            ..p.estado()
        };
        assert!(p.aplicar(todos).is_err());
        assert_eq!((p.en_uso(), p.lineas.len()), (1420, 4));
    }

    #[test]
    fn puntos_que_no_forman_superficie_dan_un_mensaje() {
        let p = |x: f64, y: f64| Punto { x, y, z: 1.0 };
        for v in [
            vec![],
            vec![p(0.0, 0.0), p(0.0, 0.0), p(1.0, 0.0)],
            vec![p(0.0, 0.0), p(1.0, 1.0), p(2.0, 2.0)],
        ] {
            assert!(terreno(v).is_err());
        }
    }

    /// La rampa sale de la plataforma a su cota y termina en el terreno, para arriba y para abajo.
    #[test]
    fn una_rampa_va_de_la_plataforma_al_terreno() {
        for (cota, signo) in [(-3.0, 1.0), (3.0, -1.0)] {
            let mut p = Proyecto::ejemplo().unwrap();
            let c = rectangulo(&p.plataformas[0].forma.vertices).unwrap().0;
            let mut v = p.plataformas.clone();
            v[0].forma.vertices = vertices_de(c, 20.0, 14.0, 0.3);
            v[0].forma.cota = p.tin.cota(c[0], c[1]).unwrap() + cota;
            p.poner_plataformas(v).unwrap();
            let antes = p.volumen();
            assert!(p.agregar_rampa(0, 1, 30.0, 0.15).is_err());
            let k = p.agregar_rampa(0, 1, 4.0, 0.15).unwrap();
            let f = p.plataformas[k].forma.clone();
            let z: Vec<f64> = f.vertices.iter().map(|v| f.cota_en(*v)).collect();
            assert!((z[0] - p.plataformas[0].forma.cota).abs() < 1e-9 && (z[1] - z[0]).abs() < 1e-9);
            let largo = (f.vertices[2][0] - f.vertices[1][0]).hypot(f.vertices[2][1] - f.vertices[1][1]);
            assert!(((z[2] - z[1]) / largo - signo * 0.15).abs() < 1e-9);
            let fin = [0, 1].map(|i| f64::midpoint(f.vertices[2][i], f.vertices[3][i]));
            assert!((p.tin.cota(fin[0], fin[1]).unwrap() - z[2]).abs() < 1e-6);
            // Mueve más tierra, y no deja un escalón contra la plataforma.
            let v = p.volumen();
            assert!(if signo > 0.0 {
                v.corte > antes.corte
            } else {
                v.relleno > antes.relleno
            });
            assert!(p.explanacion.apretadas.is_empty());
            // Va y vuelve del archivo.
            let q = Proyecto::desde(slm::leer(&slm::escribir(&p.documento()).unwrap()).unwrap(), "x").unwrap();
            assert_eq!((&q.plataformas, q.volumen()), (&p.plataformas, v));
            assert!(p.plataformas[k].cota_escrita(2).contains(" a "));
        }
    }

    #[test]
    fn plataforma_nueva_en_un_terreno_plano_no_mueve_tierra() {
        let v = (0..400).map(|k| Punto {
            x: f64::from(k % 20) * 10.0,
            y: f64::from(k / 20) * 10.0,
            z: 50.0,
        });
        let mut p = terreno(v.collect()).unwrap();
        assert_eq!(p.volumen(), Volumen::default());
        p.agregar_plataforma(p.rectangulo_nuevo([1.0e6, 0.0])).unwrap();
        assert!(p.volumen().corte + p.volumen().relleno < 1e-9);
        let mut v = p.plataformas.clone();
        v[0].forma.cota = 49.0;
        p.poner_plataformas(v).unwrap();
        // Prismoide de excavación con ingletes: 1 m de hondo y taludes 1:1.
        let (_, a, b, _) = rectangulo(&p.plataformas[0].forma.vertices).unwrap();
        let exacto = a * b + (a + b) + 4.0 / 3.0;
        assert!(
            (p.volumen().corte - exacto).abs() < 1e-6,
            "{} {exacto}",
            p.volumen().corte
        );
    }

    /// Un terreno plano a cota 10 con un punto alto, para ver qué hace cada tipo de línea.
    fn con_linea(clase: Clase, tipo: Tipo, v: &[[f64; 3]]) -> Proyecto {
        let puntos = (0..11).flat_map(|i| (0..11).map(move |j| (f64::from(i) * 10.0, f64::from(j) * 10.0)));
        let p = terreno(
            puntos
                .map(|(x, y)| Punto {
                    x,
                    y,
                    z: 10.0 + (x / 17.0).sin(),
                })
                .collect(),
        )
        .unwrap();
        let vertices = v.iter().map(|[x, y, z]| Vertice {
            norte: p.origen[1] + y,
            este: p.origen[0] + x,
            cota: *z,
            punto: None,
        });
        let linea = Linea {
            clase,
            tipo,
            vertices: vertices.collect(),
        };
        let mut p = p;
        let e = Estado {
            lineas: vec![linea],
            ..p.estado()
        };
        p.aplicar(e).unwrap();
        // Guardar y abrir da lo mismo.
        let q = Proyecto::desde(slm::leer(&slm::escribir(&p.documento()).unwrap()).unwrap(), "x").unwrap();
        assert!(q.lineas == p.lineas && q.tin.vertices == p.tin.vertices && q.tin.caras == p.tin.caras);
        p
    }

    #[test]
    fn cada_tipo_de_linea_hace_lo_suyo() {
        let v = [[12.0, 48.0, 50.0], [52.0, 53.0, 50.0], [88.0, 49.0, 50.0]];
        let z = |x: f64| 10.0 + (x / 17.0_f64).sin();
        let comun = con_linea(Clase::Breakline, Tipo::Normal, &v);
        assert!((comun.tin.cota(52.0, 53.0).unwrap() - 50.0).abs() < 1e-9);
        // Por los puntos: pasa por los vecinos (10, 50), (50, 50) y (90, 50) y no inventa cotas.
        let p = con_linea(Clase::Breakline, Tipo::Proximidad, &v);
        let lugares: Vec<_> = p.trazos[0]
            .iter()
            .map(|(_, q)| [q.x.round(), q.y.round(), q.z])
            .collect();
        assert_eq!(lugares, [10.0, 50.0, 90.0].map(|x| [x, 50.0, z(x)]));
        assert_eq!(p.tin.vertices.len(), 121);
        // Sobre el terreno: mismo volumen contra un plano y misma área real.
        let p = con_linea(Clase::Breakline, Tipo::SobreTerreno, &v);
        let sin = Estado {
            lineas: Vec::new(),
            ..p.estado()
        };
        let area = p.resumen.area_real;
        let vertices = p.tin.vertices.len();
        let cota = p.tin.cota(52.0, 53.0).unwrap();
        assert!((p.trazos[0][1].1.z - cota).abs() < 1e-9);
        let mut q = p;
        q.aplicar(sin).unwrap();
        assert!((q.resumen.area_real - area).abs() < 1e-6 && vertices > q.tin.vertices.len() + 10);
        assert!((q.tin.cota(52.0, 53.0).unwrap() - cota).abs() < 1e-9);
        // Muro: del pie a lo alto en un centímetro, hacia el lado elegido.
        let pie = [[0.0, 45.0, 10.0], [100.0, 45.0, 10.0]];
        for izquierda in [true, false] {
            let p = con_linea(Clase::Breakline, Tipo::Muro { alto: 3.0, izquierda }, &pie);
            let [sur, norte] = [44.98, 45.02].map(|y| p.tin.cota(33.0, y).unwrap());
            let (alto, bajo) = if izquierda { (norte, sur) } else { (sur, norte) };
            assert!(
                (alto - 13.0).abs() < 0.02 && (bajo - 10.0).abs() < 0.02,
                "{alto} {bajo}"
            );
        }
        // Solo vista: el dibujo se achica y el terreno no.
        let c = [
            [20.0, 20.0, 0.0],
            [60.0, 20.0, 0.0],
            [60.0, 60.0, 0.0],
            [20.0, 60.0, 0.0],
        ];
        let p = con_linea(Clase::Contorno, Tipo::SoloVista, &c);
        assert!((p.resumen.area - 10_000.0).abs() < 1e-6);
        assert!((p.a_dibujar().estadisticas().area - 1600.0).abs() < 1e-6);
        let mut puntos = p.curvas.iter().flat_map(|c| c.lineas.iter().flatten());
        assert!(puntos.all(|[x, y]| [x, y].iter().all(|v| (19.999..60.001).contains(*v))));
        let p = con_linea(Clase::Contorno, Tipo::Normal, &c);
        assert!((p.resumen.area - 1600.0).abs() < 1e-6);
    }

    #[test]
    fn pasar_las_cotas_del_gps_va_y_vuelve() {
        let v = [[12.0, 48.0, 50.0], [52.0, 53.0, 50.0]];
        let mut p = con_linea(Clase::Breakline, Tipo::Normal, &v);
        let modelo = anahi_grilla::Geoide::egm2008().unwrap();
        assert!(p.con_geoide(&modelo).is_err_and(|e| e.contains("UTM")));
        // El terreno de prueba está en 0,0: se lo lleva cerca de Asunción.
        let mut d = p.documento();
        for q in Arc::make_mut(&mut d.fuente.puntos) {
            (q.norte, q.este) = (q.norte + 7_202_000.0, q.este + 436_000.0);
        }
        for q in &mut d.lineas[0].vertices {
            (q.norte, q.este) = (q.norte + 7_202_000.0, q.este + 436_000.0);
        }
        d.sistema = "WGS 84 / UTM 21S".to_owned();
        p = Proyecto::desde(d, "x").unwrap();
        let mut nuevo = p.fichas[60].clone();
        nuevo.cota = 30.0;
        nuevo.norte += 3.0;
        p.aplicar(p.agregar_puntos([nuevo])).unwrap();
        p.aplicar(p.cambiar_cotas([(5, 12.5)])).unwrap();
        let antes: Vec<f64> = p.tin.vertices.iter().map(|q| q.z).collect();
        let e = p.con_geoide(&modelo).unwrap();
        p.aplicar(e).unwrap();
        // Con PROJ, en el centro del terreno la altura del geoide es 16,1 m; en 100 m cambia milímetros.
        for (a, q) in antes.iter().zip(&p.tin.vertices) {
            assert!((a - q.z - 16.0819).abs() < 0.01, "{}", a - q.z);
        }
        let q = Proyecto::desde(slm::leer(&slm::escribir(&p.documento()).unwrap()).unwrap(), "x").unwrap();
        assert!(q.edicion == p.edicion && q.tin.vertices == p.tin.vertices);
        // Pasar dos veces no resta dos veces.
        assert!(q.con_geoide(&modelo).unwrap().edicion.cotas[0].1 - p.edicion.cotas[0].1 < 1e-3);
        p.aplicar(p.sin_geoide()).unwrap();
        for (a, q) in antes.iter().zip(&p.tin.vertices) {
            assert!((a - q.z).abs() < 1e-3);
        }
    }

    #[test]
    fn franjas_y_banquetas_se_guardan_y_salen() {
        let mut p = Proyecto::ejemplo().unwrap();
        let sin = p.volumen();
        let mut v = p.plataformas.clone();
        v[0].forma.franjas = vec![
            Franja::Ancho {
                ancho: 2.0,
                pendiente: -0.02,
            },
            Franja::Desnivel { sube: 0.5, talud: 1.0 },
            Franja::HastaCota {
                cota: 110.5,
                talud: 2.0,
            },
        ];
        v[0].forma.caida = Some(Caida {
            pendiente: 0.02,
            acimut: 45.0,
        });
        v[0].forma.banqueta_corte = Some(Banqueta { cada: 1.0, ancho: 0.8 });
        p.poner_plataformas(v).unwrap();
        assert!(p.volumen() != sin && !p.explanacion.bordes.is_empty());
        let b = slm::escribir(&p.documento()).unwrap();
        let q = Proyecto::desde(slm::leer(&b).unwrap(), "x").unwrap();
        assert_eq!(q.plataformas, p.plataformas);
        assert_eq!(q.volumen(), p.volumen());
        let r = p.resultados();
        let f = &r.plataformas[0];
        assert!((f.franjas[1][1] - (109.5 - 0.04 + 0.5)).abs() < 1e-9 && f.franjas[2][1] == 110.5);
        assert!(String::from_utf8_lossy(&p.dxf().unwrap()).contains("SOLUM-BANQUETAS"));
        // El control por grilla da lo mismo.
        let c = r.control.unwrap();
        assert!(
            (c.corte - r.total.corte).abs() < 0.01 * r.total.corte,
            "{} {}",
            c.corte,
            r.total.corte
        );
    }
}

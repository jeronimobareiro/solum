// SPDX-License-Identifier: GPL-3.0-or-later
//! Láminas para imprimir a escala: planta general, planta y perfil de cada camino, y sus secciones.
//!
//! Acá se decide qué va y dónde, en milímetros de papel. El marco, el rótulo y el PDF los pone `anahi-memoria`.

use anahi_eje::{Cara, curvas};
use anahi_formato::slm::{self, Clase as Linea, Papel, Tipo};
use anahi_memoria::lamina::{EnPapel, Lamina, Laminas, Letrero, Pluma, Tono, area_de_dibujo};
use anahi_memoria::{Clase, Fecha};

use crate::Proyecto;
use crate::ejes::{Seccion, Trazado, en_corte};
use crate::numeros::{con_signo, corto, num};
use crate::tablas::{self, Pieza};

/// Escalas de una lámina: las de siempre.
pub const ESCALAS: [u32; 11] = [100, 200, 250, 500, 750, 1000, 1500, 2000, 2500, 5000, 10_000];
/// Cuántas veces se estira el perfil en vertical.
pub const VERTICALES: [u32; 5] = [10, 5, 4, 2, 1];
/// Más láminas que estas en un juego es un descuido con la escala.
const TOPE: usize = 400;
/// Nombres de las bandas del perfil.
const NOMBRES: f64 = 27.0;
const CHICA: f64 = 1.9;
const LETRA_DE_TABLA: f64 = 2.2;
/// Lo que se separan las tablas del marco.
const AIRE_DE_TABLA: f64 = 6.0;

/// Ancho y alto, siempre apaisado.
pub fn medidas(p: Papel) -> [f64; 2] {
    match p {
        Papel::A4 => [297.0, 210.0],
        Papel::A3 => [420.0, 297.0],
        Papel::A2 => [594.0, 420.0],
        Papel::A1 => [841.0, 594.0],
        Papel::A0 => [1189.0, 841.0],
    }
}

/// Lo que se va dibujando.
#[derive(Default)]
struct Hoja(Vec<EnPapel>);

impl Hoja {
    fn linea(&mut self, pluma: Pluma, puntos: Vec<[f64; 2]>) {
        self.0.push(EnPapel::Linea {
            pluma,
            puntos,
            cerrada: false,
        });
    }

    fn marco(&mut self, [x, y, w, h]: [f64; 4]) {
        self.0.push(EnPapel::Linea {
            pluma: Pluma::Marco,
            puntos: vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]],
            cerrada: true,
        });
    }

    fn texto(&mut self, en: [f64; 2], ancla: f64, texto: impl Into<String>) -> &mut Letrero {
        let i = self.0.len();
        self.0.push(EnPapel::Texto(Letrero {
            en,
            texto: texto.into(),
            tam: 2.2,
            negrita: false,
            ancla,
            giro: 0.0,
            pluma: Pluma::Texto,
            halo: false,
        }));
        match &mut self.0[i] {
            EnPapel::Texto(t) => t,
            _ => unreachable!("se acaba de agregar"),
        }
    }
}

fn en_papel(p: Pieza) -> EnPapel {
    let correr = |q: [f64; 2]| q.map(|v| v + AIRE_DE_TABLA);
    match p {
        Pieza::Linea { puntas, fuerte } => EnPapel::Linea {
            pluma: if fuerte { Pluma::Fina } else { Pluma::Rejilla },
            puntos: puntas.map(correr).into(),
            cerrada: false,
        },
        Pieza::Texto {
            en,
            termina,
            texto,
            tam,
            negrita,
        } => EnPapel::Texto(Letrero {
            en: correr(en),
            texto,
            tam,
            negrita,
            ancla: if termina { 1.0 } else { 0.0 },
            giro: 0.0,
            pluma: Pluma::Texto,
            halo: false,
        }),
    }
}

/// Grados para que un texto a lo largo de `d`, en el papel, se lea sin dar vuelta la hoja.
fn derecho(d: [f64; 2]) -> f64 {
    let g = (-d[1]).atan2(d[0]).to_degrees();
    if g > 90.0 + 1e-6 {
        g - 180.0
    } else if g <= -90.0 + 1e-6 {
        g + 180.0
    } else {
        g
    }
}

/// Primer valor redondo que llega a `minimo`.
fn redondo(minimo: f64) -> f64 {
    let k = 10f64.powf(minimo.max(1e-6).log10().floor());
    let v = [1.0, 2.0, 5.0, 10.0]
        .iter()
        .map(|m| m * k)
        .find(|v| *v >= minimo - 1e-9);
    v.unwrap_or(10.0 * k)
}

/// Ventana del papel que muestra un pedazo del terreno, tal vez girado.
struct Vista {
    caja: [f64; 4],
    /// Lugar del terreno en el medio de la caja.
    centro: [f64; 2],
    /// Hacia dónde va el papel de izquierda a derecha.
    rumbo: [f64; 2],
    /// Milímetros por metro.
    k: f64,
}

impl Vista {
    fn papel(&self, q: [f64; 2]) -> [f64; 2] {
        let d = [q[0] - self.centro[0], q[1] - self.centro[1]];
        let [c, s] = self.rumbo;
        let [x, y, w, h] = self.caja;
        [
            x + w / 2.0 + (d[0] * c + d[1] * s) * self.k,
            y + h / 2.0 - (d[1] * c - d[0] * s) * self.k,
        ]
    }

    /// Caja del terreno que se ve, con los lados al norte.
    fn terreno(&self) -> [f64; 4] {
        let [c, s] = self.rumbo.map(f64::abs);
        let [w, h] = [self.caja[2] / self.k / 2.0, self.caja[3] / self.k / 2.0];
        let (a, b) = (w * c + h * s, w * s + h * c);
        let [x, y] = self.centro;
        [x - a, y - b, x + a, y + b]
    }

    /// Los pedazos de una línea del terreno que pasan por la caja, ya en el papel.
    fn pedazos(&self, linea: impl IntoIterator<Item = [f64; 2]>) -> Vec<Vec<[f64; 2]>> {
        let [x, y, w, h] = self.caja;
        let (mut salida, mut actual): (Vec<Vec<[f64; 2]>>, Vec<[f64; 2]>) = (Vec::new(), Vec::new());
        let mut antes: Option<[f64; 2]> = None;
        for q in linea.into_iter().map(|q| self.papel(q)) {
            if let Some(p) = antes {
                let afuera =
                    p[0].max(q[0]) < x || p[0].min(q[0]) > x + w || p[1].max(q[1]) < y || p[1].min(q[1]) > y + h;
                if afuera {
                    salida.push(std::mem::take(&mut actual));
                } else {
                    if actual.is_empty() {
                        actual.push(p);
                    }
                    actual.push(q);
                }
            }
            antes = Some(q);
        }
        salida.push(actual);
        salida.retain(|v| v.len() > 1);
        salida
    }
}

/// Un tramo de camino que entra en una lámina.
struct Corte {
    desde: f64,
    hasta: f64,
    centro: [f64; 2],
    rumbo: [f64; 2],
}

/// Reparto del área de una lámina de planta y perfil.
struct Reparto {
    planta: [f64; 4],
    /// Donde se dibuja el perfil, sin las bandas.
    perfil: [f64; 4],
    /// Bandas, de arriba a abajo: nombre y alto.
    bandas: Vec<(&'static str, f64)>,
}

fn reparto(area: [f64; 2], t: &Trazado) -> Reparto {
    let mut bandas = vec![("Progresiva", 13.0), ("Terreno (m)", 13.0)];
    if t.rasante.is_some() {
        bandas.extend([("Rasante (m)", 13.0), ("Corte / relleno (m)", 11.0)]);
    }
    bandas.push(("Curvatura", 7.0));
    if t.peralte.is_some() {
        bandas.push(("Peralte", 8.0));
    }
    // En una hoja chica las bandas se ajustan al texto, para dejarle lugar al perfil.
    if area[1] < 200.0 {
        for b in &mut bandas {
            b.1 *= 0.8;
        }
    }
    let alto_bandas: f64 = bandas.iter().map(|b| b.1).sum();
    let planta = [0.0, 0.0, area[0], area[1] * if area[1] < 200.0 { 0.42 } else { 0.45 }];
    let y = planta[3] + 5.0;
    Reparto {
        planta,
        perfil: [NOMBRES, y, area[0] - NOMBRES - 8.0, area[1] - y - alto_bandas],
        bandas,
    }
}

/// Parte el eje en láminas: en cada una entra a lo largo, y a lo ancho con lo que ocupan sus secciones.
fn partir(t: &Trazado, r: &Reparto, ancho: slm::Secciones, escala: f64) -> Vec<Corte> {
    let k = 1000.0 / escala;
    let largo = t.eje.largo();
    let mejor = (r.perfil[2] / k).min(largo);
    let alto = (r.planta[3] - 6.0) / k;
    let mut salida = Vec::new();
    let mut s0 = 0.0;
    while s0 < largo - 1e-6 && salida.len() <= TOPE {
        let mut s1 = (s0 + mejor).min(largo);
        loop {
            let v: Vec<[f64; 2]> = (0..=60)
                .filter_map(|i| t.eje.en(s0 + (s1 - s0) * f64::from(i) / 60.0).map(|l| l.punto))
                .collect();
            let (a, b) = (v[0], v[v.len() - 1]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let m = d[0].hypot(d[1]);
            // Si vuelve sobre sí mismo no hay cuerda: alcanza con ponerlo al norte.
            let rumbo = if m > 0.1 { [d[0] / m, d[1] / m] } else { [1.0, 0.0] };
            let propia = |q: &[f64; 2]| {
                let e = [q[0] - a[0], q[1] - a[1]];
                [e[0] * rumbo[0] + e[1] * rumbo[1], e[1] * rumbo[0] - e[0] * rumbo[1]]
            };
            let [x0, y0, x1, y1] = v
                .iter()
                .map(propia)
                .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |c, q| {
                    [c[0].min(q[0]), c[1].min(q[1]), c[2].max(q[0]), c[3].max(q[1])]
                });
            let costados = ancho.izquierda.max(ancho.derecha).min(alto / 3.0);
            let entra = y1 - y0 + 2.0 * costados <= alto && (x1 - x0) * k <= r.planta[2] - 12.0;
            if entra || s1 - s0 < mejor * 0.1 {
                let [u, w] = [f64::midpoint(x0, x1), f64::midpoint(y0, y1)];
                salida.push(Corte {
                    desde: s0,
                    hasta: s1,
                    centro: [a[0] + u * rumbo[0] - w * rumbo[1], a[1] + u * rumbo[1] + w * rumbo[0]],
                    rumbo,
                });
                break;
            }
            s1 = s0 + (s1 - s0) * 0.95;
        }
        s0 = s1;
    }
    salida
}

/// La escala elegida, o la que deja leer bien el camino sin gastar muchas hojas.
fn escala_de_camino(pedida: u32, hojas: impl Fn(f64) -> usize) -> f64 {
    if pedida > 0 {
        return f64::from(pedida);
    }
    let entera = [200, 250].into_iter().find(|e| hojas(f64::from(*e)) == 1);
    let e = entera.or_else(|| {
        ESCALAS
            .into_iter()
            .filter(|e| *e >= 500)
            .find(|e| hojas(f64::from(*e)) <= 12)
    });
    f64::from(e.unwrap_or(10_000))
}

fn escrita(e: f64) -> String {
    format!("1:{}", num(e, 0))
}

/// La línea de cada clase de red en los planos.
pub(crate) fn de_red(c: anahi_redes::Clase) -> Clase {
    match c {
        anahi_redes::Clase::Cloacal => Clase::RedCloacal,
        anahi_redes::Clase::Pluvial => Clase::RedPluvial,
        anahi_redes::Clase::Agua => Clase::RedDeAgua,
        anahi_redes::Clase::Incendio => Clase::RedDeIncendio,
    }
}

impl Proyecto {
    /// El juego completo. Para el PDF, [`anahi_memoria::lamina::escribir`].
    pub fn laminas(&self, fecha: Fecha) -> Result<Laminas, String> {
        let c = self.caratula.laminas;
        let papel = medidas(c.papel);
        let area = area_de_dibujo(papel);
        let mut laminas = vec![self.planta_general(area)];
        for (e, t) in self.ejes.iter().zip(&self.trazados) {
            let r = reparto(area, t);
            let escala = escala_de_camino(c.camino, |s| partir(t, &r, e.secciones, s).len());
            let cortes = partir(t, &r, e.secciones, escala);
            if laminas.len() + cortes.len() > TOPE {
                return Err(format!(
                    "Con esa escala {} necesita demasiadas láminas: elegí una escala más chica o un papel más grande.",
                    e.nombre
                ));
            }
            let vertical = vertical(t, &cortes, &r, escala, c.vertical);
            for (i, corte) in cortes.iter().enumerate() {
                laminas.push(self.planta_y_perfil(e, t, &r, &cortes, i, [escala, vertical]));
                debug_assert!(corte.hasta > corte.desde);
            }
            laminas.extend(secciones(e, t, area, c.secciones)?);
            if laminas.len() > TOPE {
                return Err(format!(
                    "Las secciones de {} necesitan demasiadas láminas: elegí una escala más chica o separalas más.",
                    e.nombre
                ));
            }
        }
        let tablas = tablas::acomodar(
            &self.tablas(),
            LETRA_DE_TABLA,
            0.6,
            area.map(|v| v - 2.0 * AIRE_DE_TABLA),
        );
        if laminas.len() + tablas.len() > TOPE {
            return Err(
                "Las tablas necesitan demasiadas láminas: sacá la de puntos o elegí un papel más grande.".to_owned(),
            );
        }
        let n = tablas.len();
        laminas.extend(tablas.into_iter().zip(1..).map(|(piezas, i)| Lamina {
            titulo: if n > 1 {
                format!("Tablas, hoja {i} de {n}")
            } else {
                "Tablas".to_owned()
            },
            escala: "Sin escala".to_owned(),
            trazos: piezas.into_iter().map(en_papel).collect(),
        }));
        let mut nota =
            "Tiene que ser revisada por un profesional habilitado, que es quien firma y responde.".to_owned();
        if self.ejemplo {
            nota.insert_str(0, "TERRENO GENERADO, NO REAL. ");
        }
        Ok(Laminas {
            papel,
            proyecto: self.obra(),
            datos: self.datos_de_la_obra(),
            fecha,
            sistema: self.sistema_escrito(),
            generador: format!("Solum {}", env!("CARGO_PKG_VERSION")),
            nota,
            laminas,
        })
    }

    /// Curvas, plataformas y caminos. Devuelve las clases que se vieron, para las referencias.
    fn planta(&self, h: &mut Hoja, v: &Vista, con_lineas: bool) -> Vec<Clase> {
        let mut clases = Vec::new();
        let mut poner = |h: &mut Hoja, clase: Clase, linea: &mut dyn Iterator<Item = [f64; 2]>| {
            let p = v.pedazos(linea);
            if !p.is_empty() && !clases.contains(&clase) {
                clases.push(clase);
            }
            for q in p {
                h.linea(Pluma::De(clase), q);
            }
        };
        let mut cotas = Vec::new();
        for c in &self.curvas {
            let clase = if c.maestra { Clase::CurvaMaestra } else { Clase::Curva };
            for l in &c.lineas {
                poner(h, clase, &mut l.iter().copied());
                if c.maestra {
                    cotas.extend(
                        v.pedazos(l.iter().copied())
                            .into_iter()
                            .filter_map(|p| medio(&p, 30.0))
                            .map(|m| (c.cota, m)),
                    );
                }
            }
        }
        for (l, puntos) in self
            .lineas
            .iter()
            .zip(&self.trazos)
            .filter(|(l, _)| con_lineas && l.tipo != Tipo::SoloVista)
        {
            let clase = match l.clase {
                Linea::Breakline => Clase::Breakline,
                Linea::Contorno => Clase::Contorno,
                Linea::Hueco => Clase::Hueco,
            };
            let cierra = puntos.first().filter(|_| l.clase != Linea::Breakline);
            poner(h, clase, &mut puntos.iter().chain(cierra).map(|(_, p)| [p.x, p.y]));
        }
        for o in &self.plataformas {
            let f = &o.forma.vertices;
            poner(h, Clase::Plataforma, &mut f.iter().chain(f.first()).copied());
        }
        for ([a, b], corte) in &self.pies {
            poner(
                h,
                if *corte { Clase::PieCorte } else { Clase::PieRelleno },
                &mut [*a, *b].into_iter(),
            );
        }
        for l in &self.explanacion.bordes {
            poner(h, Clase::Banqueta, &mut l.iter().copied());
        }
        for b in self.lotes.red.bordes() {
            let mut puntas = b.map(|i| self.lotes.red.vertices[i]).into_iter();
            poner(h, Clase::Lote, &mut puntas);
        }
        for r in self.redes.iter() {
            for t in &r.tubos {
                let mut puntas = [t.desde, t.hasta].map(|c| r.camaras[c].lugar).into_iter();
                poner(h, de_red(r.clase), &mut puntas);
            }
        }
        for t in &self.trazados {
            for (cara, a, b) in t.lineas() {
                let clase = match cara {
                    Cara::Muro => Clase::Muro,
                    Cara::Corte => Clase::PieCorte,
                    Cara::Relleno => Clase::PieRelleno,
                    Cara::Parte(_) => Clase::BordeDeCamino,
                    Cara::CorteAlto(_) | Cara::RellenoAlto(_) | Cara::Banqueta(_) => Clase::Banqueta,
                };
                poner(h, clase, &mut [a, b].into_iter());
            }
            for b in &t.bordes {
                poner(h, Clase::BordeDeCamino, &mut b.iter().copied());
            }
            poner(h, Clase::Eje, &mut t.linea.iter().copied());
        }
        for (cota, (en, giro)) in cotas {
            let l = h.texto(en, 0.5, corto(cota));
            (l.tam, l.giro, l.halo, l.pluma) = (2.0, giro, true, Pluma::De(Clase::CurvaMaestra));
        }
        for o in &self.plataformas {
            let en = v.papel(self.dentro_de(&o.forma.vertices));
            for (i, s) in [o.nombre.clone(), num(o.forma.cota, 2)].into_iter().enumerate() {
                let l = h.texto([en[0], en[1] + 3.2 * i as f64], 0.5, s);
                (l.tam, l.negrita, l.halo, l.pluma) = (2.4, i == 0, true, Pluma::De(Clase::Plataforma));
            }
        }
        for (k, nombre) in self.lotes.nombres.iter().enumerate() {
            let borde = self.lotes.red.poligono(k);
            let en = v.papel(anahi_parcelas::centro(&borde));
            let superficie = format!("{} m²", num(self.lotes.red.area(k), 2));
            // Lo que no entra en el lote no se escribe.
            let ancho = |i: usize| {
                let (a, b) = (borde.iter()).fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q[i]), b.max(q[i])));
                (b - a) * v.k
            };
            for (i, s) in [nombre.clone(), superficie].into_iter().enumerate() {
                if s.chars().count() as f64 * 1.0 < ancho(0) && ancho(1) > 5.0 {
                    let l = h.texto([en[0], en[1] + 2.6 * i as f64], 0.5, s);
                    (l.tam, l.negrita, l.halo, l.pluma) = (1.9, i == 0, true, Pluma::De(Clase::Lote));
                }
            }
        }
        for (r, c) in self.redes.iter().flat_map(|r| r.camaras.iter().map(move |c| (r, c))) {
            let en = v.papel(c.lugar);
            let l = h.texto([en[0], en[1] - 1.2], 0.5, c.nombre.clone());
            (l.tam, l.halo, l.pluma) = (1.9, true, Pluma::De(de_red(r.clase)));
        }
        clases
    }

    /// Cruces de coordenadas redondas con su norte y su este.
    fn cruces(&self, h: &mut Hoja, v: &Vista) {
        let paso = redondo(75.0 / v.k);
        let dec = usize::from(paso < 1.0);
        let [x0, y0, x1, y1] = v.terreno();
        let [ox, oy] = self.origen;
        let multiplos =
            |a: f64, b: f64| ((a / paso).ceil() as i64..=(b / paso).floor() as i64).map(move |i| i as f64 * paso);
        for este in multiplos(ox + x0, ox + x1) {
            for norte in multiplos(oy + y0, oy + y1) {
                let en = |de: f64, dn: f64| v.papel([este - ox + de / v.k, norte - oy + dn / v.k]);
                let c = en(0.0, 0.0);
                let [x, y, w, a] = v.caja;
                if c[0] < x + 3.0 || c[0] > x + w - 3.0 || c[1] < y + 3.0 || c[1] > y + a - 3.0 {
                    continue;
                }
                h.linea(Pluma::Fina, vec![en(-2.0, 0.0), en(2.0, 0.0)]);
                h.linea(Pluma::Fina, vec![en(0.0, -2.0), en(0.0, 2.0)]);
                for (i, s) in [format!("E {}", num(este, dec)), format!("N {}", num(norte, dec))]
                    .into_iter()
                    .enumerate()
                {
                    let l = h.texto([c[0] + 2.6, c[1] + 1.8 + 2.2 * i as f64], 0.0, s);
                    (l.tam, l.pluma, l.halo) = (1.7, Pluma::Tenue, true);
                }
            }
        }
    }

    fn planta_general(&self, area: [f64; 2]) -> Lamina {
        /// Alto de la franja de referencias.
        const PIE: f64 = 12.0;
        let caja = [0.0, 0.0, area[0], area[1] - PIE];
        let mut c = [
            self.esquina[0],
            self.esquina[1],
            self.esquina[0] + self.extension[0],
            self.esquina[1] + self.extension[1],
        ];
        for q in self
            .trazados
            .iter()
            .flat_map(|t| &t.linea)
            .chain(&self.lotes.red.vertices)
        {
            c = [c[0].min(q[0]), c[1].min(q[1]), c[2].max(q[0]), c[3].max(q[1])];
        }
        let lado = [(c[2] - c[0]).max(0.1), (c[3] - c[1]).max(0.1)];
        let entra = |e: f64| lado[0] * 1000.0 / e <= caja[2] - 12.0 && lado[1] * 1000.0 / e <= caja[3] - 12.0;
        let escala = (0..12)
            .flat_map(|p| [1.0, 1.25, 1.5, 2.0, 2.5, 5.0, 7.5].map(|m| m * 100.0 * 10f64.powi(p)))
            .find(|e| entra(*e))
            .unwrap_or(1e12);
        let v = Vista {
            caja,
            centro: [f64::midpoint(c[0], c[2]), f64::midpoint(c[1], c[3])],
            rumbo: [1.0, 0.0],
            k: 1000.0 / escala,
        };
        let mut h = Hoja::default();
        h.0.push(EnPapel::Recorte(caja));
        self.cruces(&mut h, &v);
        let clases = self.planta(&mut h, &v, true);
        for (e, t) in self.ejes.iter().zip(&self.trazados) {
            progresivas(&mut h, &v, t, [0.0, t.eje.largo()]);
            if let Some(l) = t.eje.en(0.0) {
                // Por detrás del comienzo, para no pisar su progresiva.
                let (s, c) = l.acimut.sin_cos();
                let en = v.papel([l.punto[0] - 7.0 / v.k * s, l.punto[1] - 7.0 / v.k * c]);
                let l = h.texto(en, 0.5, e.nombre.clone());
                (l.negrita, l.halo, l.pluma) = (true, true, Pluma::De(Clase::Eje));
            }
        }
        norte(&mut h, [caja[2] - 10.0, 14.0], v.rumbo);
        h.0.push(EnPapel::Fin);
        h.linea(Pluma::Fina, vec![[0.0, caja[3]], [area[0], caja[3]]]);
        let y = caja[3] + PIE / 2.0;
        let inicio = barra(&mut h, [6.0, y], v.k) + 12.0;
        let ancho = |c: &Clase| 14.0 + c.nombre().chars().count() as f64 * 1.15;
        let total: f64 = clases.iter().map(ancho).sum();
        // En dos filas si no entran en una.
        let filas = if inicio + total > area[0] { 2 } else { 1 };
        for (i, fila) in clases.chunks(clases.len().div_ceil(filas).max(1)).enumerate() {
            let y = if filas == 1 { y } else { y - 2.4 + 4.8 * i as f64 };
            let mut x = inicio;
            for c in fila {
                h.linea(Pluma::De(*c), vec![[x, y], [x + 7.0, y]]);
                h.texto([x + 8.5, y], 0.0, c.nombre()).tam = 2.1;
                x += ancho(c);
            }
        }
        Lamina {
            titulo: "Planta general".to_owned(),
            escala: escrita(escala),
            trazos: h.0,
        }
    }

    fn planta_y_perfil(
        &self,
        e: &slm::Eje,
        t: &Trazado,
        r: &Reparto,
        cortes: &[Corte],
        i: usize,
        [escala, vertical]: [f64; 2],
    ) -> Lamina {
        let c = &cortes[i];
        let k = 1000.0 / escala;
        let v = Vista {
            caja: r.planta,
            centro: c.centro,
            rumbo: c.rumbo,
            k,
        };
        let mut h = Hoja::default();
        h.0.push(EnPapel::Recorte(r.planta));
        self.cruces(&mut h, &v);
        self.planta(&mut h, &v, false);
        progresivas(&mut h, &v, t, [c.desde, c.hasta]);
        datos_de_curvas(&mut h, &v, t, [c.desde, c.hasta]);
        for (s, otra, hay) in [(c.desde, i, i > 0), (c.hasta, i + 2, i + 1 < cortes.len())] {
            let Some(l) = t.eje.en(s).filter(|_| hay) else { continue };
            // La numeración de este eje: la lámina entera se numera en el rótulo.
            let d = 24.0 / k;
            h.linea(
                Pluma::Cortada,
                vec![v.papel(l.al_costado(-d)), v.papel(l.al_costado(d))],
            );
            let [x, y] = v.papel(l.al_costado(-d));
            let l = h.texto(
                [x.clamp(24.0, r.planta[2] - 24.0), y.clamp(3.0, r.planta[3] - 3.0)],
                0.5,
                format!("Sigue en la hoja {otra} de {}", e.nombre),
            );
            (l.halo, l.negrita) = (true, true);
        }
        norte(&mut h, [r.planta[2] - 10.0, 14.0], c.rumbo);
        barra(&mut h, [6.0, r.planta[3] - 5.0], k);
        h.0.push(EnPapel::Fin);
        h.linea(Pluma::Fina, vec![[0.0, r.planta[3]], [r.planta[2], r.planta[3]]]);
        perfil(&mut h, e, t, r, c, [k, k * vertical]);
        let hoja = if cortes.len() > 1 {
            format!(", hoja {} de {}", i + 1, cortes.len())
        } else {
            String::new()
        };
        Lamina {
            titulo: format!(
                "{}: planta y perfil, {} a {}{hoja}",
                e.nombre,
                t.escrita(c.desde, 0),
                t.escrita(c.hasta, 0)
            ),
            escala: format!("H {} · V {}", escrita(escala), escrita(escala / vertical)),
            trazos: h.0,
        }
    }
}

/// El medio de una línea del papel y su giro para leer, si es más larga que `minimo`.
fn medio(l: &[[f64; 2]], minimo: f64) -> Option<([f64; 2], f64)> {
    let largo = |w: &[[f64; 2]]| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
    let total: f64 = l.windows(2).map(largo).sum();
    if total < minimo {
        return None;
    }
    let mut va = 0.0;
    let w = l.windows(2).find(|w| {
        va += largo(w);
        va >= total / 2.0
    })?;
    let en = [f64::midpoint(w[0][0], w[1][0]), f64::midpoint(w[0][1], w[1][1])];
    Some((en, derecho([w[1][0] - w[0][0], w[1][1] - w[0][1]])))
}

/// Flecha al norte, con el papel girado según `rumbo`.
fn norte(h: &mut Hoja, en: [f64; 2], rumbo: [f64; 2]) {
    // El norte del terreno en el papel, que tiene la vertical para abajo.
    let n = [rumbo[1], -rumbo[0]];
    let p = |a: f64, b: f64| [en[0] + n[0] * a - n[1] * b, en[1] + n[1] * a + n[0] * b];
    h.0.push(EnPapel::Relleno {
        tono: Tono::Tinta,
        puntos: vec![p(6.0, 0.0), p(-4.0, 2.4), p(-2.0, 0.0)],
    });
    h.0.push(EnPapel::Linea {
        pluma: Pluma::Fina,
        puntos: vec![p(6.0, 0.0), p(-4.0, 2.4), p(-2.0, 0.0), p(-4.0, -2.4)],
        cerrada: true,
    });
    let l = h.texto(p(8.4, 0.0), 0.5, "N");
    (l.negrita, l.tam, l.halo) = (true, 3.2, true);
}

/// Barra de escala. Devuelve dónde termina.
fn barra(h: &mut Hoja, [x, y]: [f64; 2], k: f64) -> f64 {
    let paso = redondo(10.0 / k);
    let dec = usize::from(paso < 1.0);
    for i in 0..4 {
        let (a, b) = (x + f64::from(i) * paso * k, x + f64::from(i + 1) * paso * k);
        let caja = vec![[a, y - 0.7], [b, y - 0.7], [b, y + 0.7], [a, y + 0.7]];
        if i % 2 == 0 {
            h.0.push(EnPapel::Relleno {
                tono: Tono::Tinta,
                puntos: caja.clone(),
            });
        }
        h.0.push(EnPapel::Linea {
            pluma: Pluma::Fina,
            puntos: caja,
            cerrada: true,
        });
    }
    for i in [0, 2, 4] {
        let l = h.texto(
            [x + f64::from(i) * paso * k, y - 2.4],
            0.5,
            num(f64::from(i) * paso, dec),
        );
        (l.tam, l.halo) = (1.8, true);
    }
    let fin = x + 4.0 * paso * k;
    let l = h.texto([fin + 1.5, y], 0.0, "m");
    (l.tam, l.halo) = (1.8, true);
    fin + 4.0
}

/// Marcas y progresivas a lo largo del eje.
fn progresivas(h: &mut Hoja, v: &Vista, t: &Trazado, [s0, s1]: [f64; 2]) {
    let paso = redondo(24.0 / v.k).max(1.0);
    for s in t.progresivas.redondas(paso / 2.0) {
        let Some(l) = t.eje.en(s).filter(|_| s >= s0 - 1e-6 && s <= s1 + 1e-6) else {
            continue;
        };
        let p = |d: f64| v.papel(l.al_costado(d / v.k));
        let entera = ((t.progresivas.en(s) / paso).round() * paso - t.progresivas.en(s)).abs() < 1e-6;
        let largo = if entera { 1.6 } else { 0.8 };
        h.linea(Pluma::De(Clase::Eje), vec![p(-largo), p(largo)]);
        if entera {
            let (a, b) = (p(0.0), p(1.0));
            let l = h.texto(p(-3.0), 0.5, t.escrita(s, 0));
            // A lo largo del eje, que es perpendicular a la marca.
            (l.tam, l.halo, l.giro) = (CHICA, true, derecho([b[1] - a[1], a[0] - b[0]]));
        }
    }
}

/// Dónde empieza y termina cada curva, y sus datos del lado de afuera.
fn datos_de_curvas(h: &mut Hoja, v: &Vista, t: &Trazado, [s0, s1]: [f64; 2]) {
    let ve = |s: f64| s >= s0 - 1e-6 && s <= s1 + 1e-6;
    for c in curvas(&t.eje) {
        let [a, b, d, f] = c.lugares;
        let lugares: Vec<(&str, f64)> = if b - a > 1e-6 || f - d > 1e-6 {
            vec![("TE", a), ("EC", b), ("CE", d), ("ET", f)]
        } else {
            vec![("PC", b), ("PT", d)]
        };
        // Hacia afuera de la curva, más allá del camino.
        let afuera = -c.signo;
        let pie = |s: f64, lado: f64| {
            let i = usize::from(lado > 0.0);
            let tramos = t.camino.iter().flat_map(|k| &k.tramos);
            let cerca = tramos.min_by(|p, q| (p.0 - s).abs().total_cmp(&(q.0 - s).abs()));
            cerca
                .and_then(|(_, a)| a.lados[i].last().map(|n| n.distancia))
                .unwrap_or(0.0)
        };
        for (nombre, s) in lugares.into_iter().filter(|q| ve(q.1)) {
            let Some(l) = t.eje.en(s) else { continue };
            // Si de ese lado se sale de la planta, va del otro.
            let [cx, cy, cw, ch] = v.caja;
            let entra = |lado: f64| {
                let [x, y] = v.papel(l.al_costado(lado * (pie(s, lado) + 25.0 / v.k)));
                x > cx && x < cx + cw && y > cy && y < cy + ch
            };
            let afuera = if entra(afuera) || !entra(-afuera) {
                afuera
            } else {
                -afuera
            };
            // Y si no entra de ninguno, encima del camino.
            let borde = if entra(afuera) { pie(s, afuera) * v.k } else { -2.0 };
            let p = |d: f64| v.papel(l.al_costado(afuera * d / v.k));
            let (x, y) = (p(0.0), p(borde + 5.0));
            h.linea(Pluma::Fina, vec![x, y]);
            let giro = derecho([y[0] - x[0], y[1] - x[1]]);
            // Al dar vuelta el texto para leerlo, empieza por la otra punta.
            let al_reves = (y[0] - x[0]) * giro.to_radians().cos() - (y[1] - x[1]) * giro.to_radians().sin() < 0.0;
            let l = h.texto(
                p(borde + 6.0),
                if al_reves { 1.0 } else { 0.0 },
                format!("{nombre} {}", t.escrita(s, 2)),
            );
            (l.tam, l.halo, l.giro) = (CHICA, true, giro);
        }
        let m = f64::midpoint(b, d);
        let Some(l) = t.eje.en(m).filter(|_| ve(m)) else {
            continue;
        };
        let mut datos = vec![format!("Curva V{}", c.vertice + 1), format!("R {} m", num(c.radio, 2))];
        if b - a > 1e-6 || f - d > 1e-6 {
            datos.push(format!("Le {} / {} m", num(b - a, 2), num(f - d, 2)));
        }
        datos.push(format!("Arco {} m", num(d - b, 2)));
        if let Some(q) = t
            .peralte
            .iter()
            .flat_map(|p| &p.curvas)
            .find(|q| q.vertice == c.vertice)
        {
            datos.push(format!("Peralte {} %", num(q.peralte * 100.0, 1)));
        }
        if let Some(q) = t
            .sobreancho
            .iter()
            .flat_map(|p| &p.curvas)
            .find(|q| q.vertice == c.vertice)
        {
            datos.push(format!("Sobreancho {} m", num(q.ancho, 2)));
        }
        let (eje, lejos) = (
            v.papel(l.punto),
            v.papel(l.al_costado(afuera * (pie(m, afuera) + 4.0 / v.k))),
        );
        let hacia = [lejos[0] - eje[0], lejos[1] - eje[1]];
        let ancla = if hacia[0] < -1.0 {
            1.0
        } else if hacia[0] > 1.0 {
            0.0
        } else {
            0.5
        };
        let alto = 2.7 * datos.len() as f64;
        // Hacia arriba el bloque termina ahí; hacia abajo, empieza. Sin salirse de la planta.
        let y = if hacia[1] < 0.0 { lejos[1] - alto } else { lejos[1] };
        let y = y.clamp(
            v.caja[1] + 2.0,
            (v.caja[1] + v.caja[3] - alto - 1.0).max(v.caja[1] + 2.0),
        );
        for (i, s) in datos.into_iter().enumerate() {
            let l = h.texto([lejos[0], y + 1.35 + 2.7 * i as f64], ancla, s);
            (l.tam, l.halo, l.negrita) = (2.0, true, i == 0);
        }
    }
}

/// Las cotas que tiene que mostrar el perfil entre dos lugares.
fn rango(t: &Trazado, s0: f64, s1: f64) -> Option<[f64; 2]> {
    let terreno = (t.perfil.iter().flatten())
        .filter(|q| q[0] >= s0 && q[0] <= s1)
        .flat_map(|q| [q[1], q[2]]);
    let rasante = (0..=100).filter_map(|i| Some(t.rasante.as_ref()?.en(s0 + (s1 - s0) * f64::from(i) / 100.0)?[0]));
    let [a, b] = terreno
        .chain(rasante)
        .fold([f64::MAX, f64::MIN], |c, z| [c[0].min(z), c[1].max(z)]);
    (b >= a).then_some([a, b])
}

/// Lugar que se deja arriba del perfil para los datos de los vértices.
const AIRE: f64 = 6.0;

/// Cuánto se estira el perfil: lo pedido o, si no entra en todas las láminas, lo que entre.
fn vertical(t: &Trazado, cortes: &[Corte], r: &Reparto, escala: f64, pedida: u32) -> f64 {
    let pedida = if pedida == 0 { VERTICALES[0] } else { pedida };
    let alto = cortes
        .iter()
        .filter_map(|c| rango(t, c.desde, c.hasta))
        .map(|[a, b]| b - a)
        .fold(0.0, f64::max);
    let entra = |v: f64| (alto * 1000.0 / escala * v) <= r.perfil[3] - AIRE - 8.0;
    let v = VERTICALES
        .into_iter()
        .filter(|v| *v <= pedida)
        .map(f64::from)
        .find(|v| entra(*v));
    v.unwrap_or(0.5)
}

fn perfil(h: &mut Hoja, e: &slm::Eje, t: &Trazado, r: &Reparto, c: &Corte, [kx, kz]: [f64; 2]) {
    let [x0, y0, ancho, alto] = r.perfil;
    let x = |s: f64| x0 + (s - c.desde) * kx;
    let fin = x(c.hasta);
    let abajo = y0 + alto;
    let Some([z0, z1]) = rango(t, c.desde, c.hasta) else {
        h.texto(
            [x0 + ancho / 2.0, y0 + alto / 2.0],
            0.5,
            "Esta parte del eje no pasa por el terreno.",
        );
        return;
    };
    let paso = redondo(9.0 / kz);
    // El terreno queda en el medio del lugar libre.
    let sobra = (alto - AIRE - (z1 - z0) * kz).max(0.0);
    let fino = redondo(0.5 / kz);
    let base = ((z0 - sobra / 2.0 / kz) / fino).floor() * fino;
    let y = |z: f64| abajo - (z - base) * kz;
    let dec = (0..3)
        .find(|d| (paso * 10f64.powi(*d)).fract().abs() < 1e-9)
        .unwrap_or(3) as usize;

    // Estaciones de las bandas: redondas, más las puntas.
    let cada = redondo(9.0 / kx).max(1.0);
    let mut s: Vec<f64> = t
        .progresivas
        .redondas(cada)
        .into_iter()
        .filter(|s| *s >= c.desde - 1e-6 && *s <= c.hasta + 1e-6)
        .collect();
    for punta in [c.desde, c.hasta] {
        s.retain(|q| (q - punta).abs() * kx > 5.5);
        s.push(punta);
    }
    s.sort_by(f64::total_cmp);

    let total: f64 = r.bandas.iter().map(|b| b.1).sum();
    for i in 0..=(alto / (paso * kz)) as i32 {
        let z = ((base / paso + 1e-6).ceil() + f64::from(i)) * paso;
        if y(z) < y0 {
            break;
        }
        h.linea(Pluma::Rejilla, vec![[x0, y(z)], [fin, y(z)]]);
        h.texto([x0 - 1.5, y(z)], 1.0, num(z, dec)).tam = CHICA;
    }
    for q in &s {
        h.linea(Pluma::Rejilla, vec![[x(*q), y0], [x(*q), abajo + total]]);
    }

    h.0.push(EnPapel::Recorte([x0, y0, (fin - x0).max(0.1), alto]));
    let en_vista = |v: &[[f64; 3]], k: usize| -> Vec<[f64; 2]> {
        let margen = 5.0 / kx;
        (v.iter())
            .filter(|q| q[0] >= c.desde - margen && q[0] <= c.hasta + margen)
            .map(|q| [x(q[0]), y(q[k])])
            .collect()
    };
    // Con los quiebres del terreno a la vista, y la punta exacta en cada extremo.
    let completo = |v: &[[f64; 3]], k: usize| -> Vec<[f64; 2]> {
        let mut p = en_vista(v, k);
        for s in [c.desde, c.hasta] {
            if let Some(z) = en_corte(&t.perfil, s) {
                p.push([x(s), y(z[k - 1])]);
            }
        }
        p.sort_by(|a, b| a[0].total_cmp(&b[0]));
        p
    };
    if let Some(ras) = &t.rasante {
        let n = 400;
        let v: Vec<[f64; 2]> = (0..=n)
            .filter_map(|i| {
                let s = c.desde + (c.hasta - c.desde) * f64::from(i) / f64::from(n);
                Some([x(s), y(ras.en(s)?[0])])
            })
            .collect();
        h.linea(Pluma::Final, v);
    }
    for tramo in &t.perfil {
        let hay_obra = tramo.iter().any(|q| (q[2] - q[1]).abs() > 1e-6);
        if hay_obra {
            h.linea(Pluma::Obra, completo(tramo, 2));
        }
        h.linea(Pluma::Terreno, completo(tramo, 1));
    }
    h.0.push(EnPapel::Fin);

    vertices(h, e, t, c, [y0, abajo], &x, &y);
    // Referencias, arriba a la izquierda.
    let mut rx = x0 + 3.0;
    let hay_obra = t.perfil.iter().flatten().any(|q| (q[2] - q[1]).abs() > 1e-6);
    for (pluma, nombre, va) in [
        (Pluma::Terreno, "Terreno en el eje", true),
        (Pluma::Final, "Rasante", t.rasante.is_some()),
        (Pluma::Obra, "Con las plataformas", hay_obra),
    ] {
        if va {
            h.linea(pluma, vec![[rx, y0 - 2.0], [rx + 6.0, y0 - 2.0]]);
            h.texto([rx + 7.5, y0 - 2.0], 0.0, nombre).tam = 2.0;
            rx += 12.0 + nombre.chars().count() as f64 * 1.1;
        }
    }
    h.marco([x0, y0, fin - x0, alto]);
    bandas(h, t, r, c, &s, abajo, kx);
}

/// Datos de cada vértice de la rasante y la pendiente entre dos.
fn vertices(
    h: &mut Hoja,
    e: &slm::Eje,
    t: &Trazado,
    c: &Corte,
    [arriba, abajo]: [f64; 2],
    x: &impl Fn(f64) -> f64,
    y: &impl Fn(f64) -> f64,
) {
    if t.rasante.is_none() {
        return;
    }
    let ve = |s: f64| s >= c.desde - 1e-6 && s <= c.hasta + 1e-6;
    for w in e.rasante.windows(2) {
        let (a, b) = (w[0].distancia.max(c.desde), w[1].distancia.min(c.hasta));
        if x(b) - x(a) < 16.0 {
            continue;
        }
        let g = (w[1].cota - w[0].cota) / (w[1].distancia - w[0].distancia);
        let m = f64::midpoint(a, b);
        let z = w[0].cota + g * (m - w[0].distancia);
        let d = [x(b) - x(a), y(w[0].cota + g * (b - a)) - y(w[0].cota)];
        let giro = derecho(d);
        let (s, k) = giro.to_radians().sin_cos();
        let l = h.texto(
            [x(m) - 2.6 * s, y(z) - 2.6 * k],
            0.5,
            format!(
                "{} % en {} m",
                con_signo(g * 100.0, 2),
                num(w[1].distancia - w[0].distancia, 2)
            ),
        );
        (l.tam, l.giro, l.halo, l.pluma) = (2.0, giro, true, Pluma::Final);
    }
    let quiebres = t.rasante.iter().flat_map(|r| r.curvas());
    let curvas: Vec<_> = quiebres.collect();
    for (i, q) in e.rasante.iter().enumerate().filter(|(_, q)| ve(q.distancia)) {
        if i == 0 || i + 1 == e.rasante.len() {
            continue;
        }
        let en = [x(q.distancia), y(q.cota)];
        let mut datos = vec![format!(
            "V{}  {}  cota {}",
            i + 1,
            t.escrita(q.distancia, 2),
            num(q.cota, 2)
        )];
        if let Some(k) = curvas.iter().find(|k| k.quiebre == i) {
            datos.push(format!("Lcv {} m  K {}", num(k.largo, 2), num(k.k(), 1)));
        }
        if abajo - arriba < 50.0 {
            // Sin alto para escribir parado, va acostado arriba.
            h.linea(Pluma::Tenue, vec![en, [en[0], arriba + 3.0]]);
            let l = h.texto([en[0], arriba + 1.8], 0.5, datos.join("  "));
            (l.tam, l.halo) = (CHICA, true);
            continue;
        }
        // Del lado con más lugar.
        let sube = en[1] - arriba > abajo - en[1];
        let (hasta, ancla) = if sube { (arriba + 1.5, 1.0) } else { (abajo - 1.5, 0.0) };
        h.linea(Pluma::Tenue, vec![en, [en[0], hasta]]);
        for (j, s) in datos.into_iter().enumerate() {
            let l = h.texto([en[0] + if j == 0 { -1.6 } else { 1.6 }, hasta], ancla, s);
            (l.tam, l.giro, l.halo) = (CHICA, 90.0, true);
        }
    }
}

fn bandas(h: &mut Hoja, t: &Trazado, r: &Reparto, c: &Corte, estaciones: &[f64], arriba: f64, kx: f64) {
    let x0 = r.perfil[0];
    let x = |s: f64| x0 + (s - c.desde) * kx;
    let fin = x(c.hasta);
    let mut y = arriba;
    let cota = |s: f64| en_corte(&t.perfil, s).map(|z| z[0]);
    // En la punta, la rasante puede terminar un centímetro antes por el redondeo.
    let rasante = |s: f64| {
        [s, s - 0.011, s + 0.011]
            .into_iter()
            .find_map(|s| Some(t.rasante.as_ref()?.en(s)?[0]))
    };
    for (nombre, alto) in &r.bandas {
        let medio = y + alto / 2.0;
        h.texto([1.5, medio], 0.0, *nombre).tam = 2.0;
        h.marco([0.0, y, fin, *alto]);
        match *nombre {
            "Curvatura" => {
                let mut diagrama = vec![];
                let signo = |k: f64| if k == 0.0 { 0.0 } else { k.signum() };
                for q in t
                    .eje
                    .tramos()
                    .iter()
                    .filter(|q| q.hasta() > c.desde && q.desde < c.hasta)
                {
                    let [a, b] = [q.desde.max(c.desde), q.hasta().min(c.hasta)];
                    // La clotoide va de la recta al arco; cortada por la lámina, hasta donde llega.
                    let mayor = q.curvatura[0].abs().max(q.curvatura[1].abs()).max(1e-12);
                    let en = |s: f64| {
                        let k = q.curvatura[0] + (q.curvatura[1] - q.curvatura[0]) * (s - q.desde) / q.largo;
                        [x(s), medio - k / mayor * alto * 0.3]
                    };
                    diagrama.extend([en(a), en(b)]);
                    if q.curvatura[0] == q.curvatura[1] && x(b) - x(a) > 14.0 {
                        let s = signo(q.curvatura[0]);
                        let texto = if s == 0.0 {
                            format!("Recta {} m", num(q.largo, 2))
                        } else {
                            format!(
                                "R {} m, {}",
                                num(1.0 / q.curvatura[0].abs(), 2),
                                if s > 0.0 { "derecha" } else { "izquierda" }
                            )
                        };
                        let l = h.texto(
                            [
                                x(f64::midpoint(a, b)),
                                medio + s * alto * 0.12 - if s == 0.0 { 1.6 } else { 0.0 },
                            ],
                            0.5,
                            texto,
                        );
                        l.tam = 1.8;
                    }
                }
                h.linea(Pluma::Marco, diagrama);
            }
            "Peralte" => {
                let Some(p) = &t.peralte else { continue };
                let tope = p.curvas.iter().map(|c| c.peralte).fold(0.02, f64::max);
                let mut s: Vec<f64> = p
                    .puntos()
                    .iter()
                    .map(|q| q.0)
                    .filter(|s| *s > c.desde && *s < c.hasta)
                    .collect();
                s.insert(0, c.desde);
                s.push(c.hasta);
                for (i, pluma) in [Pluma::Final, Pluma::Obra].into_iter().enumerate() {
                    let v = s
                        .iter()
                        .filter_map(|s| Some([x(*s), medio - p.en(*s)?[i] / tope * alto * 0.38]))
                        .collect();
                    h.linea(pluma, v);
                }
                for q in &p.curvas {
                    let m = f64::midpoint(q.completo[0], q.completo[1]);
                    if m > c.desde && m < c.hasta {
                        let l = h.texto([x(m), medio], 0.5, format!("{} %", num(q.peralte * 100.0, 1)));
                        (l.tam, l.halo) = (1.8, true);
                    }
                }
                let l = h.texto([1.5, medio + 2.6], 0.0, "llena izq. · cortada der.");
                l.tam = 1.4;
            }
            _ => {
                for s in estaciones {
                    let texto = match *nombre {
                        "Progresiva" => Some(t.escrita(*s, if (s - s.round()).abs() < 1e-6 { 0 } else { 2 })),
                        "Terreno (m)" => cota(*s).map(|z| num(z, 2)),
                        "Rasante (m)" => rasante(*s).map(|z| num(z, 2)),
                        _ => rasante(*s).zip(cota(*s)).map(|(r, z)| con_signo(r - z, 2)),
                    };
                    // Las puntas se corren hacia adentro para no pisar el marco.
                    let corre = if x(*s) - x0 < 1.0 {
                        1.3
                    } else if fin - x(*s) < 1.0 {
                        -1.3
                    } else {
                        0.0
                    };
                    let l = h.texto([x(*s) + corre, medio], 0.5, texto.unwrap_or_else(|| "–".to_owned()));
                    (l.tam, l.giro, l.halo) = (CHICA, 90.0, true);
                    if *nombre == "Corte / relleno (m)" {
                        let baja = rasante(*s).zip(cota(*s)).is_some_and(|(r, z)| r < z);
                        l.pluma = Pluma::De(if baja { Clase::PieCorte } else { Clase::PieRelleno });
                    }
                }
            }
        }
        y += alto;
    }
}

/// Lo que se dibuja de una sección, y la caja que ocupa en metros.
struct Dibujada<'a> {
    seccion: &'a Seccion,
    muestras: Vec<[f64; 3]>,
    cotas: [f64; 2],
}

/// Alto de los textos de una sección: arriba la progresiva y abajo las áreas.
const TEXTOS: [f64; 2] = [6.0, 9.0];

/// Cuántas columnas entran, y la lámina, la columna y el alto donde empieza cada sección.
type Acomodo = (usize, Vec<(usize, usize, f64)>);

fn secciones(e: &slm::Eje, t: &Trazado, area: [f64; 2], pedida: u32) -> Result<Vec<Lamina>, String> {
    let con_camino = t.secciones.iter().any(|s| s.camino.is_some());
    let con_obra = t.perfil.iter().flatten().any(|q| (q[2] - q[1]).abs() > 1e-6);
    if !con_camino && !con_obra {
        return Ok(Vec::new());
    }
    let a = e.secciones;
    // Con camino, hasta un poco más allá del pie más lejano; si no, todo el ancho.
    let pie = (t.secciones.iter().filter_map(|s| s.camino.as_ref()))
        .flat_map(|c| c.lados.iter().filter_map(|l| l.last().map(|n| n.distancia)))
        .fold(0.0, f64::max);
    let [izquierda, derecha] = [a.izquierda, a.derecha].map(|v| if con_camino { v.min(pie + 3.0) } else { v });
    let v: Vec<Dibujada> = (t.secciones.iter())
        .filter(|s| !con_camino || s.camino.is_some())
        .filter_map(|s| {
            let muestras: Vec<_> = s
                .muestras()
                .into_iter()
                .filter(|m| m[0] >= -izquierda && m[0] <= derecha)
                .collect();
            let cotas = muestras
                .iter()
                .flat_map(|m| [m[1], m[2]])
                .fold([f64::MAX, f64::MIN], |c, z| [c[0].min(z), c[1].max(z)]);
            (muestras.len() > 1).then_some(Dibujada {
                seccion: s,
                muestras,
                cotas,
            })
        })
        .collect();
    let ancho = |e: f64| (izquierda + derecha) * 1000.0 / e + 10.0;
    let alto = |d: &Dibujada, e: f64| (d.cotas[1] - d.cotas[0]) * 1000.0 / e + TEXTOS[0] + TEXTOS[1] + 6.0;
    // Columnas de arriba a abajo. Cada una guarda lámina, columna, y arriba.
    let acomodar = |e: f64| -> Option<Acomodo> {
        let n = (area[0] / ancho(e)).floor() as usize;
        if n == 0 || v.iter().any(|d| alto(d, e) > area[1]) {
            return None;
        }
        let (mut hoja, mut columna, mut y) = (0, 0, 0.0);
        let lugares = (v.iter())
            .map(|d| {
                if y + alto(d, e) > area[1] {
                    (columna, y) = (columna + 1, 0.0);
                    if columna == n {
                        (hoja, columna) = (hoja + 1, 0);
                    }
                }
                let lugar = (hoja, columna, y);
                y += alto(d, e);
                lugar
            })
            .collect();
        Some((n, lugares))
    };
    let elegida = if pedida > 0 {
        let e = f64::from(pedida);
        acomodar(e).map(|a| (e, a))
    } else {
        let hojas = |a: &Acomodo| a.1.last().map_or(0, |l| l.0 + 1);
        let entra: Vec<_> = (ESCALAS.into_iter().map(f64::from))
            .filter_map(|e| Some((e, acomodar(e)?)))
            .collect();
        let pocas = entra.iter().position(|(_, a)| a.0 >= 2 && hojas(a) <= 6);
        entra.into_iter().nth(pocas.unwrap_or(0))
    };
    let Some((escala, (columnas, lugares))) = elegida else {
        return Err(format!(
            "Una sección de {} no entra en la lámina a esa escala: elegí una más chica o un papel más grande.",
            e.nombre
        ));
    };
    let k = 1000.0 / escala;
    let hojas = lugares.last().map_or(0, |l| l.0 + 1);
    let w = area[0] / columnas as f64;
    let mut salida = Vec::new();
    for hoja in 0..hojas {
        let mut h = Hoja::default();
        let mias: Vec<_> = v.iter().zip(&lugares).filter(|(_, l)| l.0 == hoja).collect();
        for c in 1..columnas {
            let x = w * c as f64;
            h.linea(Pluma::Rejilla, vec![[x, 0.0], [x, area[1]]]);
        }
        for (d, (_, columna, y)) in &mias {
            let eje = w * *columna as f64 + w / 2.0 + (izquierda - derecha) / 2.0 * k;
            una_seccion(&mut h, t, d, [eje, *y], [izquierda, derecha], k);
        }
        let de = |d: Option<&(&Dibujada, &(usize, usize, f64))>| {
            d.map_or_else(String::new, |d| t.escrita(d.0.seccion.distancia, 0))
        };
        let numero = if hojas > 1 {
            format!(", hoja {} de {hojas}", hoja + 1)
        } else {
            String::new()
        };
        salida.push(Lamina {
            titulo: format!(
                "{}: secciones, {} a {}{numero}",
                e.nombre,
                de(mias.first()),
                de(mias.last())
            ),
            escala: escrita(escala),
            trazos: h.0,
        });
    }
    Ok(salida)
}

fn una_seccion(
    h: &mut Hoja,
    t: &Trazado,
    d: &Dibujada,
    [eje, arriba]: [f64; 2],
    [izquierda, derecha]: [f64; 2],
    k: f64,
) {
    let s = d.seccion;
    let techo = arriba + 2.0 + TEXTOS[0];
    let piso = techo + (d.cotas[1] - d.cotas[0]) * k;
    let p = |x: f64, z: f64| [eje + x * k, piso - (z - d.cotas[0]) * k];
    let l = h.texto([eje, arriba + 3.2], 0.5, t.escrita(s.distancia, 2));
    (l.negrita, l.tam) = (true, 2.6);
    // Hasta donde se mueve tierra: con camino, por debajo del paquete y de pie a pie, que es lo que mide el área.
    let tierra: Vec<[f64; 2]> = match (&s.camino, &t.camino) {
        (Some(a), Some(c)) => a.movimiento(&c.tipo),
        _ => d.muestras.iter().map(|m| [m[0], m[2]]).collect(),
    };
    for (tono, borde) in manchas(&d.muestras, &tierra) {
        h.0.push(EnPapel::Relleno {
            tono,
            puntos: borde.into_iter().map(|q| p(q[0], q[1])).collect(),
        });
    }
    if s.camino.is_some() {
        h.linea(Pluma::Fina, tierra.iter().map(|q| p(q[0], q[1])).collect());
    }
    h.linea(Pluma::Tenue, vec![[eje, techo - 1.5], [eje, piso + 1.5]]);
    h.linea(Pluma::Terreno, d.muestras.iter().map(|m| p(m[0], m[1])).collect());
    h.linea(Pluma::Final, d.muestras.iter().map(|m| p(m[0], m[2])).collect());
    let areas = s.camino.as_ref().map_or(s.areas, |c| c.areas);
    let mut cotas = Vec::new();
    if let Some(z) = en_corte(&s.cortes, 0.0) {
        cotas.push(format!("Terreno {}", num(z[0], 2)));
        let final_ = s
            .camino
            .as_ref()
            .and_then(|c| c.lados[0].first())
            .map(|n| format!("Rasante {}", num(n.cota, 2)));
        cotas.push(final_.unwrap_or_else(|| format!("Final {}", num(z[1], 2))));
    }
    let renglones = [
        (cotas.join("   "), Pluma::Texto),
        (
            format!(
                "Corte {} m²   Relleno {} m²",
                num(areas.corte, 2),
                num(areas.relleno, 2)
            ),
            Pluma::Tenue,
        ),
    ];
    let medio = eje + (derecha - izquierda) / 2.0 * k;
    for (i, (s, pluma)) in renglones.into_iter().enumerate() {
        let l = h.texto([medio, piso + 4.0 + 3.0 * i as f64], 0.5, s);
        (l.tam, l.pluma) = (2.0, pluma);
    }
}

/// Los pedazos entre el terreno y la tierra movida, enteros: cada uno es todo corte o todo relleno.
fn manchas(muestras: &[[f64; 3]], tierra: &[[f64; 2]]) -> Vec<(Tono, Vec<[f64; 2]>)> {
    let natural = |x: f64| -> Option<f64> {
        let i = muestras.partition_point(|m| m[0] < x - 1e-9);
        let q = muestras.get(i)?;
        let Some(p) = i.checked_sub(1).map(|i| muestras[i]) else {
            return (q[0] - x < 1e-6).then_some(q[1]);
        };
        Some(p[1] + (x - p[0]) / (q[0] - p[0]).max(1e-12) * (q[1] - p[1]))
    };
    // Por x: el terreno y la tierra, también donde esta baja a pique y donde las dos se cruzan.
    let mut v: Vec<[f64; 3]> = Vec::new();
    for w in tierra.windows(2) {
        let en = |x: f64| w[0][1] + (x - w[0][0]) / (w[1][0] - w[0][0]).max(1e-12) * (w[1][1] - w[0][1]);
        let medios = muestras
            .iter()
            .map(|m| m[0])
            .filter(|x| *x > w[0][0] + 1e-9 && *x < w[1][0] - 1e-9);
        let puntos = std::iter::once(w[0]).chain(medios.map(|x| [x, en(x)])).chain([w[1]]);
        for q in puntos {
            let Some(z) = natural(q[0]) else { continue };
            if let Some(a) = v.last().copied() {
                let (u, w) = (a[2] - a[1], q[1] - z);
                if u * w < 0.0 {
                    let k = u / (u - w);
                    let z = a[1] + k * (z - a[1]);
                    v.push([a[0] + k * (q[0] - a[0]), z, z]);
                }
            }
            v.push([q[0], z, q[1]]);
        }
    }
    let mut salida = Vec::new();
    let mut desde = 0;
    for i in 0..v.len() {
        let toca = (v[i][2] - v[i][1]).abs() < 1e-9;
        if !(toca || i + 1 == v.len()) {
            continue;
        }
        let pedazo = &v[desde..=i];
        let suma: f64 = pedazo.iter().map(|q| q[2] - q[1]).sum();
        if suma.abs() > 1e-6 {
            let borde = (pedazo.iter().map(|q| [q[0], q[1]])).chain(pedazo.iter().rev().map(|q| [q[0], q[2]]));
            salida.push((if suma < 0.0 { Tono::Corte } else { Tono::Relleno }, borde.collect()));
        }
        desde = i;
    }
    salida
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use anahi_memoria::Letras;

    use super::*;

    fn con_camino() -> Proyecto {
        let mut p = Proyecto::ejemplo().unwrap();
        let c = p.centro();
        p.agregar_eje(&[
            [c[0] - 60.0, c[1] - 20.0],
            [c[0], c[1] + 10.0],
            [c[0] + 60.0, c[1] - 5.0],
        ])
        .unwrap();
        let parte = |nombre: &str, ancho, pendiente, paquete| slm::Parte {
            nombre: nombre.to_owned(),
            ancho,
            pendiente,
            paquete,
            solo_corte: !paquete,
            gira: paquete,
        };
        let lado = vec![parte("Calzada", 3.0, -0.02, true), parte("Cuneta", 0.8, -0.4, false)];
        let mut e = p.ejes.clone();
        e[0].rasante = p.rasante_propuesta(0).unwrap();
        e[0].tipo = Some(slm::SeccionTipo {
            izquierda: lado.clone(),
            derecha: lado,
            talud_corte: 1.0,
            talud_relleno: 1.5,
            capas: vec![slm::Capa {
                nombre: "Base".to_owned(),
                espesor: 0.2,
            }],
            ..slm::SeccionTipo::default()
        });
        p.poner_ejes(e).unwrap();
        p
    }

    fn textos(l: &Lamina) -> Vec<&Letrero> {
        l.trazos
            .iter()
            .filter_map(|t| if let EnPapel::Texto(t) = t { Some(t) } else { None })
            .collect()
    }

    #[test]
    fn el_juego_se_escribe_en_cada_papel() {
        let mut p = con_camino();
        let de = |n: &str| std::fs::read(format!("{}/../solum-app/recursos/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let letras = Letras::nuevas(de("Inter-Regular.otf"), de("Inter-SemiBold.otf")).unwrap();
        for papel in [Papel::A4, Papel::A3, Papel::A1] {
            p.caratula.laminas.papel = papel;
            let l = p.laminas(crate::fecha::local()).unwrap();
            let titulos: Vec<&str> = l.laminas.iter().map(|l| l.titulo.as_str()).collect();
            assert!(
                titulos[0] == "Planta general" && titulos[1].starts_with("Eje 1: planta y perfil"),
                "{titulos:?}"
            );
            assert!(titulos.iter().any(|t| t.starts_with("Eje 1: secciones")));
            assert!(titulos.last().unwrap().starts_with("Tablas"));
            assert!(l.nota.contains("NO REAL"));
            assert!(
                anahi_memoria::lamina::escribir(&l, &letras)
                    .unwrap()
                    .starts_with(b"%PDF")
            );
            // Ninguna sección se pierde: su progresiva está una vez.
            let secciones: Vec<_> = l
                .laminas
                .iter()
                .filter(|l| l.titulo.contains("secciones"))
                .flat_map(textos)
                .collect();
            for s in &p.trazados[0].secciones {
                let nombre = p.trazados[0].escrita(s.distancia, 2);
                assert_eq!(
                    secciones.iter().filter(|t| t.texto == nombre && t.negrita).count(),
                    1,
                    "{nombre}"
                );
            }
        }
    }

    #[test]
    fn la_escala_es_la_del_papel() {
        let mut p = con_camino();
        p.caratula.laminas.camino = 250;
        let l = p.laminas(crate::fecha::local()).unwrap();
        let hojas: Vec<_> = l
            .laminas
            .iter()
            .filter(|l| l.titulo.contains("planta y perfil"))
            .collect();
        assert!(
            hojas.len() > 1 && hojas.iter().all(|h| h.escala.starts_with("H 1:250")),
            "{}",
            hojas.len()
        );
        // En las bandas, 20 m son 80 mm.
        let v = textos(hojas[0]);
        let en = |s: &str| {
            v.iter()
                .filter(|t| t.texto == s && t.giro == 90.0)
                .map(|t| t.en[0])
                .next()
                .unwrap()
        };
        assert!((en("0+040") - en("0+020") - 80.0).abs() < 1e-6);
        // Lo que sigue empieza donde termina la anterior.
        let t = &p.trazados[0];
        let r = reparto(area_de_dibujo(medidas(Papel::A3)), t);
        let c = partir(t, &r, p.ejes[0].secciones, 250.0);
        assert!(c[0].desde == 0.0 && (c[c.len() - 1].hasta - t.eje.largo()).abs() < 1e-6);
        assert!(c.windows(2).all(|w| w[0].hasta == w[1].desde));
        // Una escala que no entra se dice, no se dibuja mal.
        p.caratula.laminas.papel = Papel::A4;
        p.caratula.laminas.secciones = 10;
        assert!(p.laminas(crate::fecha::local()).unwrap_err().contains("no entra"));
    }

    #[test]
    fn el_color_de_la_seccion_es_su_area() {
        let p = con_camino();
        let t = &p.trazados[0];
        let c = t.camino.as_ref().unwrap();
        for s in &t.secciones {
            let Some(a) = &s.camino else { continue };
            let mut suma = [0.0; 2];
            for (tono, v) in manchas(&s.muestras(), &a.movimiento(&c.tipo)) {
                let doble: f64 = (0..v.len())
                    .map(|i| (v[i], v[(i + 1) % v.len()]))
                    .map(|(p, q)| p[0] * q[1] - q[0] * p[1])
                    .sum();
                suma[usize::from(tono == Tono::Relleno)] += doble.abs() / 2.0;
            }
            assert!(
                (suma[0] - a.areas.corte).abs() < 1e-6 && (suma[1] - a.areas.relleno).abs() < 1e-6,
                "{suma:?} {:?}",
                a.areas
            );
        }
    }

    #[test]
    fn los_textos_se_leen_derechos() {
        for (d, giro) in [
            ([1.0, 0.0], 0.0),
            ([-1.0, 0.0], 0.0),
            ([0.0, 1.0], 90.0),
            ([0.0, -1.0], 90.0),
            ([1.0, 1.0], -45.0),
        ] {
            assert!((derecho(d) - giro).abs() < 1e-6, "{d:?} {}", derecho(d));
        }
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later
//! El proyecto como modelo IFC, para programas BIM.

use std::collections::{HashMap, HashSet};

use anahi_coord::Plana;
use anahi_geom::{Cortador, Pieza, Suelo, Volumen};
use anahi_ifc::{Clase, Elemento, Forma, Modelo, Red, Servicio, Sistema, Valor};
use anahi_redes::{Accesorio, Clase as De};

use crate::salidas::Que;
use crate::{Proyecto, sistema};

/// El tamaño de una cámara no se diseña en Solum: el de un tubo de registro corriente.
const CAMARA: f64 = 1.0;

const TERRENO: [u8; 3] = [0xB9, 0xA5, 0x8A];
const CORTE: [u8; 3] = [0xC0, 0x39, 0x2B];
const RELLENO: [u8; 3] = [0x26, 0x79, 0x9E];
const CAMINO: [u8; 3] = [0x55, 0x50, 0x4D];
const LINDERO: [u8; 3] = [0x6A, 0x4C, 0x93];
const EJE: [u8; 3] = [0xC2, 0x59, 0x34];

fn simple(clase: Clase, nombre: &str, tipo: &str, forma: Forma, color: [u8; 3]) -> Elemento {
    Elemento {
        clase,
        nombre: nombre.to_owned(),
        tipo: tipo.to_owned(),
        forma,
        color,
        transparencia: 0.0,
        red: None,
        propiedades: Vec::new(),
    }
}

impl Proyecto {
    /// `fecha` es `AAAA-MM-DD` y `HH:MM:SS`.
    pub fn ifc(&self, [dia, hora]: [&str; 2]) -> String {
        let mut elementos = self.superficies_ifc();
        elementos.extend(self.tierra_ifc());
        elementos.extend(self.lineas_ifc());
        for k in 0..self.redes.len() {
            self.red_ifc(k, &mut elementos);
        }
        anahi_ifc::escribir(&Modelo {
            nombre: self.nombre.clone(),
            descripcion: "Terreno, movimiento de tierras, caminos, lotes y redes".to_owned(),
            fecha: format!("{dia}T{hora}"),
            programa: ["Solum".to_owned(), env!("CARGO_PKG_VERSION").to_owned()],
            origen: self.origen,
            sistema: self.sistema_ifc(),
            redes: (self.redes.iter())
                .map(|r| Red {
                    nombre: r.nombre.clone(),
                    servicio: match r.clase {
                        De::Cloacal => Servicio::Cloacal,
                        De::Pluvial => Servicio::Pluvial,
                        De::Agua => Servicio::Agua,
                        De::Incendio => Servicio::Incendio,
                    },
                })
                .collect(),
            elementos,
        })
    }

    fn sistema_ifc(&self) -> Sistema {
        let Some(u) = sistema::utm(&self.sistema) else {
            return Sistema {
                nombre: self.sistema.clone(),
                ..Sistema::default()
            };
        };
        let [este, norte] = self.origen;
        let lugar = u.a_geografica(Plana { este, norte }).ok();
        let nombre = u.nombre();
        let (datum, zona) = nombre.split_once(" / UTM ").unwrap_or((&nombre, ""));
        Sistema {
            nombre: format!("EPSG:{}", u.epsg()),
            descripcion: nombre.clone(),
            utm: Some([datum.to_owned(), zona.to_owned()]),
            lugar: lugar.map(|g| [g.latitud, g.longitud]),
        }
    }

    fn superficies_ifc(&self) -> Vec<Elemento> {
        (self.superficies().into_iter())
            .map(|s| {
                let (clase, tipo, color) = match s.que {
                    Que::Terreno => (Clase::Terreno, "Terreno natural", TERRENO),
                    Que::Final => (Clase::Terreno, "Superficie final", TERRENO),
                    Que::Camino(_) => (Clase::Obra, "Camino", CAMINO),
                    Que::Capa => (Clase::Obra, "Capa de camino", CAMINO),
                };
                let forma = Forma::Malla {
                    vertices: s.vertices.iter().map(|p| [p.x, p.y, p.z]).collect(),
                    caras: s.caras,
                };
                let mut e = simple(clase, &s.nombre, tipo, forma, color);
                if s.que == Que::Terreno {
                    e.propiedades = vec![("Área en planta", Valor::Area(self.resumen.area))];
                    // Con una superficie final, el terreno natural se ve a través.
                    e.transparencia = if self.plataformas.is_empty() { 0.0 } else { 0.6 };
                }
                if let Que::Camino(k) = s.que
                    && let Some(v) = (self.conjunto.as_ref()).and_then(|c| c.caminos.get(k).copied().flatten())
                {
                    e.propiedades = volumenes(v);
                }
                e
            })
            .collect()
    }

    /// La tierra que saca y que pone cada plataforma, en sólidos.
    fn tierra_ifc(&self) -> Vec<Elemento> {
        let comun = (self.conjunto.as_ref()).is_some_and(|c| c.comun != Volumen::default());
        let mut elementos = Vec::new();
        for (k, o) in self.plataformas.iter().enumerate() {
            let volumen = self.explanacion.volumenes.get(k).copied().unwrap_or_default();
            for (suelo, tipo, color, v) in [
                (Suelo::Corte, "Corte", CORTE, volumen.corte),
                (Suelo::Relleno, "Relleno", RELLENO, volumen.relleno),
            ] {
                let suyas = (self.explanacion.piezas.iter()).filter(|q| q.plataforma == k && q.suelo == suelo);
                let (vertices, caras) = solido(suyas);
                if caras.is_empty() {
                    continue;
                }
                let forma = Forma::Malla { vertices, caras };
                let mut e = simple(Clase::Obra, &format!("{tipo} {}", o.nombre), tipo, forma, color);
                e.transparencia = 0.3;
                e.propiedades = vec![
                    ("Volumen", Valor::Volumen(v)),
                    ("Área de la plataforma", Valor::Area(o.forma.area())),
                ];
                if o.forma.por_vertice() {
                    let [a, b] = o.forma.cotas_de_vertices().map(Valor::Largo);
                    e.propiedades.extend([
                        ("Cota más baja de la plataforma", a),
                        ("Cota más alta de la plataforma", b),
                    ]);
                } else {
                    e.propiedades
                        .push(("Cota de la plataforma", Valor::Largo(o.forma.cota)));
                }
                if comun {
                    let nota = "Incluye la tierra de donde pasa un camino, que en el total de Solum cuenta una vez";
                    e.propiedades.push(("Nota", Valor::Texto(nota.to_owned())));
                }
                elementos.push(e);
            }
        }
        elementos
    }

    fn lineas_ifc(&self) -> Vec<Elemento> {
        let mut v = Vec::new();
        for (e, t) in self.ejes.iter().zip(&self.trazados) {
            let linea: Vec<[f64; 3]> = (t.linea.iter())
                .map(|q| [q[0], q[1], t.eje.proyectar(*q).map_or(0.0, |(s, _)| t.altura(s))])
                .collect();
            if linea.len() > 1 {
                v.push(simple(Clase::Linea, &e.nombre, "Eje", Forma::Linea(linea), EJE));
            }
        }
        let cortador = Cortador::nuevo(&self.tin, &self.explanacion);
        for (k, nombre) in self.lotes.nombres.iter().enumerate() {
            let mut borde = self.lotes.red.poligono(k);
            borde.extend(borde.first().copied());
            let linea = apoyar(&cortador, &borde);
            let mut e = simple(Clase::Linea, nombre, "Lote", Forma::Linea(linea), LINDERO);
            e.propiedades = vec![
                ("Superficie", Valor::Area(self.lotes.red.area(k))),
                ("Perímetro", Valor::Largo(self.lotes.red.perimetro(k))),
            ];
            v.push(e);
        }
        v
    }

    fn red_ifc(&self, k: usize, elementos: &mut Vec<Elemento>) {
        let (r, resumen) = (&self.redes[k], self.resumen_de_red(k));
        let presion = r.clase.a_presion();
        let color = match r.clase {
            De::Cloacal => [0x6F, 0x4B, 0x9B],
            De::Pluvial => RELLENO,
            De::Agua => [0x2F, 0x7D, 0x4F],
            De::Incendio => [0xB0, 0x30, 0x7A],
        };
        for (t, q) in r.tubos.iter().zip(&resumen.tubos) {
            // Las cotas son del fondo por adentro, y el cilindro va por el eje.
            let puntas = [(t.desde, t.cotas[0]), (t.hasta, t.cotas[1])].map(|(c, z)| {
                let [x, y] = r.camaras[c].lugar;
                [x, y, z + t.medida.interior / 2.0]
            });
            let forma = Forma::Cilindro {
                puntas,
                radio: t.medida.exterior() / 2.0,
                espesor: Some(t.medida.espesor).filter(|e| *e > 0.0),
            };
            let mut e = simple(
                Clase::Tubo,
                &format!("{} a {}", q.desde, q.hasta),
                &q.medida,
                forma,
                color,
            );
            e.red = Some(k);
            e.propiedades = vec![
                ("Diámetro interior", Valor::Largo(q.diametro_interior)),
                ("Largo en planta", Valor::Largo(q.largo)),
                ("Fondo al comienzo", Valor::Largo(q.cotas[0])),
                ("Fondo al final", Valor::Largo(q.cotas[1])),
            ];
            if !presion {
                e.propiedades
                    .push(("Pendiente (%)", Valor::Numero(q.pendiente * 100.0)));
            }
            elementos.push(e);
        }
        for (i, (c, q)) in r.camaras.iter().zip(&resumen.camaras).enumerate() {
            let [x, y] = c.lugar;
            let tubos: Vec<_> = r.tubos.iter().filter(|t| t.desde == i || t.hasta == i).collect();
            let Some(fondo) = q.fondo else { continue };
            let mut e = if presion {
                let Some(eje) = r.eje(i) else { continue };
                // Un cilindro que envuelve la unión, porque las piezas no tienen su medida en Solum.
                let d = tubos.iter().map(|t| t.medida.exterior()).fold(0.0, f64::max);
                let (clase, tipo) = match c.accesorio {
                    Some(Accesorio::Valvula) => (Clase::Valvula, "Válvula"),
                    Some(Accesorio::Hidrante) => (Clase::Hidrante, "Hidrante"),
                    _ => (Clase::Accesorio(tubos.len()), "Accesorio"),
                };
                let forma = Forma::Cilindro {
                    puntas: [[x, y, eje - 0.75 * d], [x, y, eje + 0.75 * d]],
                    radio: 0.75 * d,
                    espesor: None,
                };
                let mut e = simple(clase, &q.nombre, tipo, forma, color);
                e.propiedades = vec![("Cota del eje", Valor::Largo(eje))];
                if !q.piezas.is_empty() {
                    e.propiedades.push(("Lleva", Valor::Texto(q.piezas.join(" + "))));
                }
                e
            } else {
                let tapa = q.tapa.filter(|z| *z > fondo + 0.01).unwrap_or(fondo + CAMARA);
                let forma = Forma::Cilindro {
                    puntas: [[x, y, fondo], [x, y, tapa]],
                    radio: CAMARA / 2.0,
                    espesor: None,
                };
                let mut e = simple(Clase::Camara, &q.nombre, "Cámara", forma, color);
                e.transparencia = 0.5;
                e.propiedades = vec![
                    ("Fondo", Valor::Largo(fondo)),
                    (
                        "Diámetro",
                        Valor::Texto("Supuesto de 1 m: Solum no lo diseña".to_owned()),
                    ),
                ];
                if let Some(z) = q.tapa {
                    e.propiedades.push(("Tapa", Valor::Largo(z)));
                }
                e
            };
            e.red = Some(k);
            elementos.push(e);
        }
    }
}

/// La línea apoyada en la superficie final. Fuera del terreno sigue a la cota más cercana.
fn apoyar(c: &Cortador, linea: &[[f64; 2]]) -> Vec<[f64; 3]> {
    let mut v: Vec<([f64; 2], Option<f64>)> = Vec::new();
    for w in linea.windows(2) {
        let [a, b] = [w[0], w[1]];
        let largo = (b[0] - a[0]).hypot(b[1] - a[1]);
        let cortes = c.cortar(a, b).into_iter().flatten();
        let mut tramo: Vec<([f64; 2], Option<f64>)> = cortes
            .map(|[d, _, z]| {
                let k = d / largo;
                ([a[0] + k * (b[0] - a[0]), a[1] + k * (b[1] - a[1])], Some(z))
            })
            .collect();
        // Los extremos que caen fuera del terreno también son del lindero.
        let lejos =
            |p: Option<&([f64; 2], _)>, q: [f64; 2]| p.is_none_or(|(p, _)| (p[0] - q[0]).hypot(p[1] - q[1]) > 1e-6);
        if lejos(tramo.first(), a) {
            tramo.insert(0, (a, None));
        }
        if lejos(tramo.last(), b) {
            tramo.push((b, None));
        }
        v.extend(tramo);
    }
    let mut cota = v.iter().find_map(|(_, z)| *z).unwrap_or(0.0);
    let mut puntos: Vec<[f64; 3]> = (v.into_iter())
        .map(|([x, y], z)| {
            cota = z.unwrap_or(cota);
            [x, y, cota]
        })
        .collect();
    puntos.dedup_by(|p, q| (0..3).all(|i| (p[i] - q[i]).abs() < 1e-6));
    puntos
}

fn volumenes(v: Volumen) -> Vec<(&'static str, Valor)> {
    vec![
        ("Corte", Valor::Volumen(v.corte)),
        ("Relleno", Valor::Volumen(v.relleno)),
    ]
}

/// Lo que hay entre el terreno y la superficie final en esas piezas.
fn solido<'a>(piezas: impl Iterator<Item = &'a Pieza>) -> (Vec<[f64; 3]>, Vec<[usize; 3]>) {
    let (mut vertices, mut indices) = (Vec::new(), HashMap::new());
    let mut nudo = |v: [f64; 3]| {
        #[allow(clippy::cast_possible_truncation)] // coordenadas locales, a la centésima de milímetro
        let clave = v.map(|c| (c * 1e5).round() as i64);
        *indices.entry(clave).or_insert_with(|| {
            vertices.push(v);
            vertices.len() - 1
        })
    };
    let mut caras = Vec::new();
    let mut poner = |c: [usize; 3]| {
        if c[0] != c[1] && c[1] != c[2] && c[2] != c[0] {
            caras.push(c);
        }
    };
    let (mut lados, mut presentes) = (Vec::new(), HashSet::new());
    for q in piezas {
        let mut v: Vec<[usize; 2]> = (q.vertices.iter())
            .map(|[x, y, a, b]| [nudo([*x, *y, a.min(*b)]), nudo([*x, *y, a.max(*b)])])
            .collect();
        // Vistas de arriba, en contra del reloj: así todas las caras miran para afuera.
        if area(q) < 0.0 {
            v.reverse();
        }
        for w in v[1..].windows(2) {
            poner([v[0][1], w[0][1], w[1][1]]);
            poner([v[0][0], w[1][0], w[0][0]]);
        }
        for i in 0..v.len() {
            let lado = [v[i], v[(i + 1) % v.len()]];
            lados.push(lado);
            presentes.insert(lado);
        }
    }
    // Entre dos piezas vecinas no hay pared.
    for [a, b] in lados {
        if !presentes.contains(&[b, a]) {
            poner([a[0], b[0], b[1]]);
            poner([a[0], b[1], a[1]]);
        }
    }
    (vertices, caras)
}

fn area(q: &Pieza) -> f64 {
    let v = &q.vertices;
    (0..v.len())
        .map(|i| {
            let (a, b) = (v[i], v[(i + 1) % v.len()]);
            (a[0] - v[0][0]) * (b[1] - v[0][1]) - (b[0] - v[0][0]) * (a[1] - v[0][1])
        })
        .sum::<f64>()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use super::*;

    /// Lo que encierra una malla que mira para afuera.
    fn encerrado(v: &[[f64; 3]], caras: &[[usize; 3]]) -> f64 {
        let o = v[0];
        (caras.iter())
            .map(|c| {
                let [a, b, c] = c.map(|i| [0, 1, 2].map(|k| v[i][k] - o[k]));
                (a[0] * (b[1] * c[2] - b[2] * c[1])
                    + a[1] * (b[2] * c[0] - b[0] * c[2])
                    + a[2] * (b[0] * c[1] - b[1] * c[0]))
                    / 6.0
            })
            .sum()
    }

    #[test]
    fn los_solidos_encierran_los_volumenes() {
        let p = Proyecto::ejemplo().unwrap();
        let v = p.explanacion.volumenes[0];
        let e = p.tierra_ifc();
        assert_eq!(e.len(), 2);
        for (e, esperado) in e.iter().zip([v.corte, v.relleno]) {
            let Forma::Malla { vertices, caras } = &e.forma else {
                panic!()
            };
            let hay = encerrado(vertices, caras);
            assert!(
                (hay - esperado).abs() < 1e-3 * esperado,
                "{}: {hay} y {esperado}",
                e.nombre
            );
        }
    }

    #[test]
    fn el_modelo_dice_donde_esta() {
        let p = Proyecto::ejemplo().unwrap();
        let s = p.ifc(["2026-12-24", "10:00:00"]);
        assert!(s.contains("IFCPROJECTEDCRS('EPSG:"), "{}", &s[..1500]);
        assert!(s.contains(&format!("{}.,{}.,0.,1.,0.,1.)", p.origen[0], p.origen[1])));
        assert_eq!(s, p.ifc(["2026-12-24", "10:00:00"]));
    }
}

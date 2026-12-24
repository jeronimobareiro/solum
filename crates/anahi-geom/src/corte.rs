// SPDX-License-Identifier: GPL-3.0-or-later
//! Corte vertical del terreno y de la superficie final, con un vértice en cada lado que se cruza.

use crate::recortes::Casillas;
use crate::{Explanacion, Tin};

/// Menos que esto, en partes del largo pedido, es redondeo.
const NADA: f64 = 1e-12;

/// Terreno y superficie final listos para cortar muchas veces.
pub struct Cortador {
    /// Vértices de cada pieza convexa: lugar, terreno y final.
    piezas: Vec<Vec<[f64; 4]>>,
    casillas: Casillas,
}

/// Pedazo seguido de un corte: distancia desde el comienzo, terreno y final.
pub type Corte = Vec<[f64; 3]>;

impl Cortador {
    pub fn nuevo(tin: &Tin, e: &Explanacion) -> Self {
        let natural = |c: &[usize; 3]| -> Vec<[f64; 4]> {
            c.iter()
                .map(|i| tin.vertices[*i])
                .map(|p| [p.x, p.y, p.z, p.z])
                .collect()
        };
        let piezas: Vec<Vec<[f64; 4]>> = if e.piezas.is_empty() {
            tin.caras.iter().map(natural).collect()
        } else {
            (e.intactas.iter().map(|i| natural(&tin.caras[*i])))
                .chain(e.piezas.iter().map(|p| p.vertices.clone()))
                .collect()
        };
        let cajas: Vec<[f64; 4]> = piezas
            .iter()
            .map(|v| {
                v.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |c, q| {
                    [c[0].min(q[0]), c[1].min(q[1]), c[2].max(q[0]), c[3].max(q[1])]
                })
            })
            .collect();
        Self {
            casillas: Casillas::nuevas(&cajas),
            piezas,
        }
    }

    /// Lo que hay entre dos lugares. Donde no hay terreno, el corte se interrumpe.
    pub fn cortar(&self, a: [f64; 2], b: [f64; 2]) -> Vec<Corte> {
        let d = [b[0] - a[0], b[1] - a[1]];
        let largo2 = d[0] * d[0] + d[1] * d[1];
        if self.piezas.is_empty() || largo2 <= 0.0 {
            return Vec::new();
        }
        let caja = [a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])];
        let mut cerca: Vec<usize> = self.casillas.cerca(&caja).collect();
        cerca.sort_unstable();
        cerca.dedup();
        let mut tramos: Vec<[[f64; 3]; 2]> = (cerca.into_iter())
            .filter_map(|i| atravesar(&self.piezas[i], a, d, largo2))
            .collect();
        tramos.sort_by(|p, q| p[0][0].total_cmp(&q[0][0]));
        let mut salida: Vec<Corte> = Vec::new();
        for [p, q] in tramos {
            match salida.last_mut() {
                Some(v) if v.last().is_some_and(|u| p[0] - u[0] < 1e-9) => {
                    let u = v[v.len() - 1];
                    // Un corte que va justo por un lado lo encuentra en las dos piezas vecinas.
                    if q[0] - u[0] > NADA {
                        // En un escalón las dos piezas no coinciden y hacen falta los dos puntos.
                        if (p[1] - u[1]).abs().max((p[2] - u[2]).abs()) > 1e-6 && p[0] - u[0] > -1e-9 {
                            v.push(p);
                        }
                        v.push(q);
                    }
                }
                _ => salida.push(vec![p, q]),
            }
        }
        let largo = largo2.sqrt();
        for q in salida.iter_mut().flatten() {
            q[0] *= largo;
        }
        salida
    }
}

/// Entrada y salida del segmento en una pieza convexa, en partes del largo.
fn atravesar(v: &[[f64; 4]], a: [f64; 2], d: [f64; 2], largo2: f64) -> Option<[[f64; 3]; 2]> {
    let lado = |q: &[f64; 4]| d[0] * (q[1] - a[1]) - d[1] * (q[0] - a[0]);
    let avance = |q: &[f64; 4]| (d[0] * (q[0] - a[0]) + d[1] * (q[1] - a[1])) / largo2;
    let (mut desde, mut hasta) = ([f64::MAX, 0.0, 0.0], [f64::MIN, 0.0, 0.0]);
    let mut anotar = |q: [f64; 3]| {
        if q[0] < desde[0] {
            desde = q;
        }
        if q[0] > hasta[0] {
            hasta = q;
        }
    };
    for (i, p) in v.iter().enumerate() {
        let q = &v[(i + 1) % v.len()];
        let (s, r) = (lado(p), lado(q));
        if s == 0.0 {
            anotar([avance(p), p[2], p[3]]);
        } else if s * r < 0.0 {
            let k = s / (s - r);
            let (t, u) = (avance(p), avance(q));
            anotar([t + k * (u - t), p[2] + k * (q[2] - p[2]), p[3] + k * (q[3] - p[3])]);
        }
    }
    if hasta[0] - desde[0] < NADA || hasta[0] <= 0.0 || desde[0] >= 1.0 {
        return None;
    }
    let en = |t: f64| {
        let k = (t - desde[0]) / (hasta[0] - desde[0]);
        [
            t,
            desde[1] + k * (hasta[1] - desde[1]),
            desde[2] + k * (hasta[2] - desde[2]),
        ]
    };
    let (p, q) = (
        if desde[0] < 0.0 { en(0.0) } else { desde },
        if hasta[0] > 1.0 { en(1.0) } else { hasta },
    );
    (q[0] - p[0] > NADA).then_some([p, q])
}

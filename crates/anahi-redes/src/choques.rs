// SPDX-License-Identifier: GPL-3.0-or-later
//! Tubos que se tocan o pasan demasiado cerca de otros.

use crate::Lugar;

/// Un tubo cualquiera, de la red que sea.
#[derive(Clone, Copy, Debug)]
pub struct Conducto {
    /// Red y tubo.
    pub de: [usize; 2],
    pub puntas: [Lugar; 2],
    /// Cotas del eje.
    pub cotas: [f64; 2],
    /// Por afuera.
    pub radio: f64,
    /// La luz que pide su red.
    pub separacion: f64,
    /// Cámaras en las que termina: dos tubos que comparten una se tocan ahí y está bien.
    pub camaras: [usize; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choque {
    /// Red y tubo de cada uno.
    pub tubos: [[usize; 2]; 2],
    /// Dónde están más cerca.
    pub lugar: Lugar,
    pub cota: f64,
    /// Entre las paredes. Negativa si uno entra en el otro.
    pub luz: f64,
}

type P = [f64; 3];

fn menos(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn por(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn mas(a: P, d: P, k: f64) -> P {
    [a[0] + d[0] * k, a[1] + d[1] * k, a[2] + d[2] * k]
}

/// Los dos lugares más cercanos de dos segmentos.
fn cercanos([a, b]: [P; 2], [c, d]: [P; 2]) -> (P, P) {
    let (u, v, w) = (menos(b, a), menos(d, c), menos(a, c));
    let (uu, vv, uv, uw, vw) = (por(u, u), por(v, v), por(u, v), por(u, w), por(v, w));
    let det = uu * vv - uv * uv;
    // Paralelos: vale cualquiera, y se acomoda abajo.
    let mut s = if det > 1e-9 * uu * vv {
        ((uv * vw - vv * uw) / det).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut t = (uv * s + vw) / vv;
    if !(0.0..=1.0).contains(&t) {
        t = t.clamp(0.0, 1.0);
        s = ((uv * t - uw) / uu).clamp(0.0, 1.0);
    }
    (mas(a, u, s), mas(c, v, t))
}

pub fn choques(v: &[Conducto]) -> Vec<Choque> {
    let puntas = |c: &Conducto| [0, 1].map(|i| [c.puntas[i][0], c.puntas[i][1], c.cotas[i]]);
    let mut salida = Vec::new();
    for (i, a) in v.iter().enumerate() {
        for b in &v[i + 1..] {
            if a.de[0] == b.de[0] && a.camaras.iter().any(|c| b.camaras.contains(c)) {
                continue;
            }
            let pide = a.radio + b.radio + a.separacion.max(b.separacion);
            let lejos = (0..2).any(|k| {
                let caja = |c: &Conducto| {
                    let [p, q] = c.puntas;
                    [p[k].min(q[k]), p[k].max(q[k])]
                };
                let ([a0, a1], [b0, b1]) = (caja(a), caja(b));
                a1 + pide < b0 || b1 + pide < a0
            });
            if lejos {
                continue;
            }
            let (p, q) = cercanos(puntas(a), puntas(b));
            let d = menos(p, q);
            let luz = por(d, d).sqrt() - a.radio - b.radio;
            if luz < a.separacion.max(b.separacion) - 5e-4 {
                salida.push(Choque {
                    tubos: [a.de, b.de],
                    lugar: [f64::midpoint(p[0], q[0]), f64::midpoint(p[1], q[1])],
                    cota: f64::midpoint(p[2], q[2]),
                    luz,
                });
            }
        }
    }
    salida
}

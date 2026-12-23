// SPDX-License-Identifier: GPL-3.0-or-later
//! Pendiente y orientación de un triángulo.

use crate::Punto;

/// Hacia dónde y cuánto baja un plano.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inclinacion {
    /// Tangente: 0,05 es 5 %.
    pub pendiente: f64,
    /// Acimut hacia donde baja, en grados desde el norte. `None` si es horizontal.
    pub orientacion: Option<f64>,
}

/// `None` si los tres puntos están en una recta.
pub fn inclinacion([a, b, c]: [Punto; 3]) -> Option<Inclinacion> {
    let (u, v) = ([b.x - a.x, b.y - a.y, b.z - a.z], [c.x - a.x, c.y - a.y, c.z - a.z]);
    let det = u[0] * v[1] - u[1] * v[0];
    if det == 0.0 {
        return None;
    }
    let gx = (u[2] * v[1] - v[2] * u[1]) / det;
    let gy = (u[0] * v[2] - v[0] * u[2]) / det;
    let pendiente = gx.hypot(gy);
    Some(Inclinacion {
        pendiente,
        // Menos de una décima de milímetro por metro es ruido, no una dirección.
        orientacion: (pendiente > 1e-4).then(|| (-gx).atan2(-gy).to_degrees().rem_euclid(360.0)),
    })
}

/// Redondea las esquinas de una curva para mostrarla. Las puntas de una abierta no se mueven.
///
/// Es solo dibujo: la curva redondeada ya no pasa exactamente por la cota.
pub fn redondear(linea: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut v = linea.to_vec();
    if v.len() < 3 {
        return v;
    }
    let cerrada = v.first() == v.last();
    // Dos vueltas de Chaikin: cada esquina se cambia por dos puntos a un cuarto de sus lados.
    for _ in 0..2 {
        let mut w = Vec::with_capacity(2 * v.len());
        for (k, l) in v.windows(2).enumerate() {
            let en = |t: f64| [0, 1].map(|i| l[0][i] + t * (l[1][i] - l[0][i]));
            w.push(if k == 0 && !cerrada { l[0] } else { en(0.25) });
            w.push(if k == v.len() - 2 && !cerrada { l[1] } else { en(0.75) });
        }
        if cerrada {
            w.extend(w.first().copied());
        }
        v = w;
    }
    v
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use super::*;
    use crate::Tin;

    /// Un plano da un único valor de pendiente y de orientación.
    #[test]
    fn un_plano_tiene_una_sola_inclinacion() {
        // Baja 3 % hacia el este y 4 % hacia el sur: 5 %, a 143° 07′ 48″.
        let puntos: Vec<Punto> = (0..200)
            .map(|k| {
                let (x, y) = (f64::from(k * 37 % 101), f64::from(k * 59 % 103));
                Punto {
                    x,
                    y,
                    z: 100.0 - 0.03 * x + 0.04 * y,
                }
            })
            .collect();
        let (tin, _) = Tin::nuevo(&puntos, &[]).unwrap();
        assert!(tin.caras.len() > 100);
        for c in &tin.caras {
            let i = inclinacion(c.map(|k| tin.vertices[k])).unwrap();
            assert!((i.pendiente - 0.05).abs() < 1e-9, "{i:?}");
            assert!((i.orientacion.unwrap() - 143.130_102_354).abs() < 1e-6, "{i:?}");
        }
        let plano = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]].map(|[x, y]| Punto { x, y, z: 7.0 });
        assert_eq!(inclinacion(plano).unwrap().orientacion, None);
        assert_eq!(inclinacion([plano[0]; 3]), None);
    }

    #[test]
    fn redondear_no_se_aparta() {
        let v = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]];
        let r = redondear(&v);
        assert_eq!((r[0], r[r.len() - 1]), (v[0], v[2]));
        assert!(
            !r.contains(&v[1])
                && r.iter()
                    .all(|q| (0.0..=10.0).contains(&q[0]) && (0.0..=10.0).contains(&q[1]))
        );
        let c = redondear(&[v[0], v[1], v[2], v[0]]);
        assert_eq!(c.first(), c.last());
    }
}

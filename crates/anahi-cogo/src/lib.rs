// SPDX-License-Identifier: GPL-3.0-or-later
//! Cálculos topográficos con coordenadas planas.
//!
//! Los lugares van como norte y este, en metros. Los acimutes, en grados desde el norte y en el sentido
//! del reloj.

mod angulo;
mod poligonal;

pub use angulo::{Angular, leer, rumbo};
pub use poligonal::Poligonal;

/// Norte y este.
pub type Lugar = [f64; 2];

/// Lo que hay entre dos puntos.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inversa {
    /// En planta.
    pub distancia: f64,
    /// `None` si los dos puntos están en el mismo lugar.
    pub acimut: Option<f64>,
    /// Positivo si el segundo está más alto.
    pub desnivel: f64,
    /// Siguiendo la recta que los une.
    pub inclinada: f64,
    /// Desnivel sobre distancia: 0,05 es 5 %.
    pub pendiente: Option<f64>,
}

/// Norte, este y cota de cada uno.
pub fn inversa(a: [f64; 3], b: [f64; 3]) -> Inversa {
    let [dn, de, dz] = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let distancia = dn.hypot(de);
    let distintos = distancia > 0.0;
    Inversa {
        distancia,
        acimut: distintos.then(|| de.atan2(dn).to_degrees().rem_euclid(360.0)),
        desnivel: dz,
        inclinada: distancia.hypot(dz),
        pendiente: distintos.then(|| dz / distancia),
    }
}

fn direccion(acimut: f64) -> [f64; 2] {
    let (e, n) = acimut.to_radians().sin_cos();
    [n, e]
}

/// El lugar que está a esa distancia y con ese acimut.
pub fn radiar(desde: Lugar, acimut: f64, distancia: f64) -> Lugar {
    let [n, e] = direccion(acimut);
    [desde[0] + distancia * n, desde[1] + distancia * e]
}

/// Cruce de dos rectas, para adelante o para atrás. `None` si son casi paralelas: menos de un segundo.
pub fn rumbo_y_rumbo(a: Lugar, acimut_a: f64, b: Lugar, acimut_b: f64) -> Option<Lugar> {
    let (u, v) = (direccion(acimut_a), direccion(acimut_b));
    let cruz = u[0] * v[1] - u[1] * v[0];
    if cruz.abs() < 1.0_f64.to_radians() / 3600.0 {
        return None;
    }
    let d = [b[0] - a[0], b[1] - a[1]];
    let k = (d[0] * v[1] - d[1] * v[0]) / cruz;
    Some([a[0] + k * u[0], a[1] + k * u[1]])
}

/// Los lugares de una recta que están a esa distancia de `b`. El primero es el que aparece antes.
pub fn rumbo_y_distancia(a: Lugar, acimut: f64, b: Lugar, distancia: f64) -> Vec<Lugar> {
    let u = direccion(acimut);
    let d = [b[0] - a[0], b[1] - a[1]];
    let pie = d[0] * u[0] + d[1] * u[1];
    let lejos = d[0] * u[1] - d[1] * u[0];
    cuerda(distancia, lejos)
        .into_iter()
        .map(|c| [a[0] + (pie + c) * u[0], a[1] + (pie + c) * u[1]])
        .collect()
}

/// Los lugares que están a una distancia de cada punto. El primero queda a la izquierda yendo de `a` a `b`.
pub fn distancia_y_distancia(a: Lugar, da: f64, b: Lugar, db: f64) -> Vec<Lugar> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = d[0].hypot(d[1]);
    if l == 0.0 {
        return Vec::new();
    }
    let u = [d[0] / l, d[1] / l];
    let pie = (da * da - db * db + l * l) / (2.0 * l);
    cuerda(da, pie)
        .into_iter()
        .map(|c| [a[0] + pie * u[0] - c * u[1], a[1] + pie * u[1] + c * u[0]])
        .collect()
}

/// Mitades de la cuerda de un círculo a cierta distancia del centro: dos, una si es tangente, o ninguna.
fn cuerda(radio: f64, lejos: f64) -> Vec<f64> {
    let q = (radio - lejos.abs()) * (radio + lejos.abs());
    if q > 2.0 * radio.abs() * 1e-7 {
        vec![-q.sqrt(), q.sqrt()]
    } else if q >= -2.0 * radio.abs() * 1e-4 {
        // Si faltan décimas de milímetro para que se toquen, son los decimales del dato: es una tangente.
        vec![0.0]
    } else {
        Vec::new()
    }
}

/// El punto que está a esa distancia de `a` yendo hacia `b`, con la cota que le toca.
pub fn entre(a: [f64; 3], b: [f64; 3], distancia: f64) -> Option<[f64; 3]> {
    let l = (b[0] - a[0]).hypot(b[1] - a[1]);
    (l > 0.0).then(|| {
        let k = distancia / l;
        [0, 1, 2].map(|i| a[i] + k * (b[i] - a[i]))
    })
}

/// Dónde la recta entre `a` y `b` pasa por una cota. `None` si no pasa entre los dos.
pub fn en_cota(a: [f64; 3], b: [f64; 3], cota: f64) -> Option<[f64; 3]> {
    let k = (cota - a[2]) / (b[2] - a[2]);
    (0.0..=1.0)
        .contains(&k)
        .then(|| [a[0] + k * (b[0] - a[0]), a[1] + k * (b[1] - a[1]), cota])
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use super::*;

    fn cerca(a: Lugar, b: Lugar) {
        assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6, "{a:?} {b:?}");
    }

    /// Triángulo 3-4-5 agrandado, en coordenadas de Asunción.
    const A: [f64; 3] = [7_200_000.0, 440_000.0, 100.0];
    const B: [f64; 3] = [7_200_040.0, 440_030.0, 112.0];

    #[test]
    fn distancia_y_acimut_a_mano() {
        let i = inversa(A, B);
        // 40 al norte y 30 al este: 50 m, tangente 0,75.
        assert_eq!((i.distancia, i.desnivel, i.pendiente), (50.0, 12.0, Some(0.24)));
        assert!((i.acimut.unwrap() - 36.869_897_645_844).abs() < 1e-9);
        assert!((i.inclinada - 2644.0_f64.sqrt()).abs() < 1e-12);
        assert!((inversa(B, A).acimut.unwrap() - 216.869_897_645_844).abs() < 1e-9);
        assert_eq!((inversa(A, A).acimut, inversa(A, A).pendiente), (None, None));
        for (dn, de, az) in [
            (1.0, 0.0, 0.0),
            (0.0, 1.0, 90.0),
            (-1.0, 0.0, 180.0),
            (0.0, -1.0, 270.0),
        ] {
            assert_eq!(inversa([0.0; 3], [dn, de, 0.0]).acimut, Some(az));
        }
    }

    #[test]
    fn radiacion_a_mano() {
        cerca(radiar([A[0], A[1]], 36.869_897_645_844, 50.0), [B[0], B[1]]);
        // Seno de 30° es un medio.
        cerca(radiar([0.0, 0.0], 150.0, 20.0), [-17.320_508_075_688_77, 10.0]);
    }

    #[test]
    fn intersecciones_a_mano() {
        // Desde (0, 0) al noreste y desde (0, 100) al noroeste se cruzan en (50, 50).
        cerca(
            rumbo_y_rumbo([0.0, 0.0], 45.0, [0.0, 100.0], 315.0).unwrap(),
            [50.0, 50.0],
        );
        // El cruce también vale para atrás.
        cerca(
            rumbo_y_rumbo([0.0, 0.0], 225.0, [0.0, 100.0], 315.0).unwrap(),
            [50.0, 50.0],
        );
        assert_eq!(rumbo_y_rumbo([0.0, 0.0], 45.0, [0.0, 100.0], 225.0), None);
        // Yendo al norte, a 50 m de un punto que está 30 al este y 100 adelante: 60 y 140.
        let v = rumbo_y_distancia([0.0, 0.0], 0.0, [100.0, 30.0], 50.0);
        cerca(v[0], [60.0, 0.0]);
        cerca(v[1], [140.0, 0.0]);
        assert_eq!(rumbo_y_distancia([0.0, 0.0], 0.0, [100.0, 30.0], 30.0).len(), 1);
        assert!(rumbo_y_distancia([0.0, 0.0], 0.0, [100.0, 30.0], 29.9).is_empty());
        // De (0, 0) hacia el este, a 50 de cada uno y separados 60: 30 al este y 40 a cada lado.
        let v = distancia_y_distancia([0.0, 0.0], 50.0, [0.0, 60.0], 50.0);
        cerca(v[0], [40.0, 30.0]);
        cerca(v[1], [-40.0, 30.0]);
        assert_eq!(distancia_y_distancia([0.0, 0.0], 20.0, [0.0, 60.0], 40.0).len(), 1);
        assert!(distancia_y_distancia([0.0, 0.0], 20.0, [0.0, 60.0], 30.0).is_empty());
        assert!(distancia_y_distancia([0.0, 0.0], 100.0, [0.0, 60.0], 30.0).is_empty());
    }

    #[test]
    fn cotas_a_mano() {
        // A un cuarto del camino, un cuarto del desnivel.
        assert_eq!(entre(A, B, 12.5), Some([7_200_010.0, 440_007.5, 103.0]));
        assert_eq!(en_cota(A, B, 106.0), Some([7_200_020.0, 440_015.0, 106.0]));
        assert_eq!(en_cota(A, B, 113.0), None);
        assert_eq!((en_cota(A, [1.0, 1.0, 100.0], 105.0), entre(A, A, 1.0)), (None, None));
    }
}

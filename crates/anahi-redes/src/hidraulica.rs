// SPDX-License-Identifier: GPL-3.0-or-later
//! Escurrimiento uniforme a tubo parcialmente lleno, por Manning.

use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flujo {
    /// Altura del agua sobre el diámetro. Uno, si no entra.
    pub llenado: f64,
    /// En metros por segundo.
    pub velocidad: f64,
    /// Lo que lleva a tubo lleno, en litros por segundo.
    pub capacidad: f64,
    /// Empuje medio del agua sobre la pared, en pascales.
    pub arrastre: f64,
}

/// Área mojada y radio hidráulico de un círculo de diámetro uno, por el ángulo que moja.
fn seccion(angulo: f64) -> (f64, f64) {
    let area = (angulo - angulo.sin()) / 8.0;
    (area, area / (angulo / 2.0))
}

/// `caudal` en litros por segundo, `diametro` en metros y `pendiente` en tanto por uno.
pub fn flujo(caudal: f64, diametro: f64, pendiente: f64, rugosidad: f64) -> Option<Flujo> {
    if pendiente <= 0.0 || caudal < 0.0 {
        return None;
    }
    let lleva = |angulo: f64| {
        let (a, r) = seccion(angulo);
        a * diametro.powi(2) * (r * diametro).powf(2.0 / 3.0) * pendiente.sqrt() / rugosidad
    };
    let q = caudal / 1000.0;
    let lleno = lleva(2.0 * PI);
    let (mut a, mut b) = (1e-6, 2.0 * PI);
    // Cerca de lleno la curva vuelve sobre sí misma. Hasta tubo lleno, vale la rama de abajo, que crece.
    if q >= lleno {
        a = b;
    } else {
        for _ in 0..80 {
            let m = f64::midpoint(a, b);
            if lleva(m) < q {
                a = m;
            } else {
                b = m;
            }
        }
    }
    let (area, radio) = seccion(a);
    Some(Flujo {
        llenado: if q > lleno { 1.0 } else { (1.0 - (a / 2.0).cos()) / 2.0 },
        velocidad: q / (area * diametro.powi(2)),
        capacidad: lleno * 1000.0,
        arrastre: 9810.0 * radio * diametro * pendiente,
    })
}

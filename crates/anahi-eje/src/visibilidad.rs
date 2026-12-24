// SPDX-License-Identifier: GPL-3.0-or-later
//! Visibilidad en las curvas de la planta: cuánto lugar libre pide la mirada hacia adentro.

use crate::Eje;

/// Lugar libre que hace falta en `s`, medido hacia adentro desde el recorrido de quien maneja, para que vea a
/// `distancia` metros de camino. El recorrido va corrido `desvio` del eje, positivo a la derecha.
///
/// Es el lado de adentro del huso que forman todas las visuales que pasan por ahí, y no solo la del medio de la
/// curva: vale también en las clotoides y cerca de las puntas.
pub fn despeje(eje: &Eje, s: f64, desvio: f64, distancia: f64) -> f64 {
    const PASOS: u32 = 16;
    let Some(l) = eje.en(s) else { return 0.0 };
    let signo = desvio.signum();
    let aca = l.al_costado(desvio);
    // La normal apunta hacia adentro de la curva.
    let normal = {
        let q = l.al_costado(desvio + signo);
        [q[0] - aca[0], q[1] - aca[1]]
    };
    // Por adentro se camina menos que por el eje.
    let achica = (1.0 - l.curvatura * desvio).clamp(0.2, 5.0);
    let largo = distancia / achica;
    let mut mayor = 0.0f64;
    for i in 1..PASOS {
        let atras = s - largo * f64::from(i) / f64::from(PASOS);
        let (Some(p), Some(q)) = (eje.en(atras.max(0.0)), eje.en((atras + largo).min(eje.largo()))) else {
            continue;
        };
        let (p, q) = (p.al_costado(desvio), q.al_costado(desvio));
        // Dónde corta la visual a la normal: |aca + t·normal|, con normal unitaria.
        let d = [q[0] - p[0], q[1] - p[1]];
        let cruz = normal[0] * d[1] - normal[1] * d[0];
        if cruz.abs() > 1e-9 {
            let t = ((p[0] - aca[0]) * d[1] - (p[1] - aca[1]) * d[0]) / cruz;
            mayor = mayor.max(t);
        }
    }
    mayor
}

// SPDX-License-Identifier: GPL-3.0-or-later
//! Suavizado de una zona: acerca cada vértice al plano de sus vecinos.

use crate::{Punto, Tin};

const PASADAS: usize = 3;

/// Cotas nuevas de los vértices que están en la zona, con su lugar en `tin.vertices`.
///
/// Un plano queda igual, porque cada vértice va hacia el plano que mejor pasa por sus vecinos. Los que
/// son de una breakline no se tocan.
pub fn suavizar(tin: &Tin, zona: impl Fn(&Punto) -> bool) -> Vec<(usize, f64)> {
    let mut vecinos: Vec<Vec<usize>> = vec![Vec::new(); tin.vertices.len()];
    for c in &tin.caras {
        for k in 0..3 {
            for otro in [c[(k + 1) % 3], c[(k + 2) % 3]] {
                if !vecinos[c[k]].contains(&otro) {
                    vecinos[c[k]].push(otro);
                }
            }
        }
    }
    let duros = tin.en_breakline();
    let mueve: Vec<usize> = (0..tin.vertices.len())
        .filter(|i| vecinos[*i].len() >= 3 && !duros.contains(i) && zona(&tin.vertices[*i]))
        .collect();
    let mut z: Vec<f64> = tin.vertices.iter().map(|p| p.z).collect();
    for _ in 0..PASADAS {
        // Todas salen de la pasada anterior: el orden de los vértices no cambia el resultado.
        let nuevas: Vec<f64> = (mueve.iter())
            .map(|i| z[*i] + (plano(&tin.vertices, &z, *i, &vecinos[*i]) - z[*i]) / 2.0)
            .collect();
        for (i, n) in mueve.iter().zip(nuevas) {
            z[*i] = n;
        }
    }
    mueve.into_iter().map(|i| (i, z[i])).collect()
}

/// Cota en el vértice `i` del plano de mínimos cuadrados por sus vecinos. Los cercanos pesan más.
fn plano(v: &[Punto], z: &[f64], i: usize, vecinos: &[usize]) -> f64 {
    let (mut s, mut sx, mut sy, mut sz) = (0.0, 0.0, 0.0, 0.0);
    let (mut xx, mut xy, mut yy, mut xz, mut yz) = (0.0, 0.0, 0.0, 0.0, 0.0);
    // Restar una cota cercana evita perder cifras.
    let base = z[i];
    for k in vecinos {
        let (x, y, h) = (v[*k].x - v[i].x, v[*k].y - v[i].y, z[*k] - base);
        let w = 1.0 / (x * x + y * y);
        s += w;
        sx += w * x;
        sy += w * y;
        sz += w * h;
        xx += w * x * x;
        xy += w * x * y;
        yy += w * y * y;
        xz += w * x * h;
        yz += w * y * h;
    }
    let (mx, my, mz) = (sx / s, sy / s, sz / s);
    let (a, b, c) = (xx - sx * mx, xy - sx * my, yy - sy * my);
    let (p, q) = (xz - sx * mz, yz - sy * mz);
    let det = a * c - b * b;
    if det <= 1e-9 * a * c {
        // Vecinos en una misma recta: no definen un plano.
        return z[i];
    }
    let (gx, gy) = ((p * c - q * b) / det, (q * a - p * b) / det);
    base + mz - gx * mx - gy * my
}

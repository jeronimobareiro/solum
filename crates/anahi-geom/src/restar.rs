// SPDX-License-Identifier: GPL-3.0-or-later
//! Saca de una superficie lo que tapa otra.

use crate::recortes::Casillas;

type Pieza = Vec<[f64; 4]>;

/// Parte una pieza convexa por una recta: `[adentro, afuera]`. Adentro es a la izquierda de `a`→`b`.
fn partir(v: &Pieza, a: [f64; 2], b: [f64; 2]) -> [Pieza; 2] {
    let lado = |q: &[f64; 4]| (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]);
    let tol = 1e-9 * (b[0] - a[0]).hypot(b[1] - a[1]);
    let mut salida = [Pieza::new(), Pieza::new()];
    for (i, p) in v.iter().enumerate() {
        let q = &v[(i + 1) % v.len()];
        let (s, r) = (lado(p), lado(q));
        if s >= -tol {
            salida[0].push(*p);
        }
        if s <= tol {
            salida[1].push(*p);
        }
        if (s > tol && r < -tol) || (s < -tol && r > tol) {
            let k = s / (s - r);
            let m = [0, 1, 2, 3].map(|j| p[j] + k * (q[j] - p[j]));
            salida[0].push(m);
            salida[1].push(m);
        }
    }
    salida.map(|p| if area(&p) > 1e-10 { p } else { Pieza::new() })
}

fn area(v: &[[f64; 4]]) -> f64 {
    let Some(o) = v.first() else { return 0.0 };
    let doble = |a: &[f64; 4], b: &[f64; 4]| (a[0] - o[0]) * (b[1] - o[1]) - (b[0] - o[0]) * (a[1] - o[1]);
    v.windows(2).map(|w| doble(&w[0], &w[1])).sum::<f64>().abs() / 2.0
}

fn caja(v: impl Iterator<Item = [f64; 2]>) -> [f64; 4] {
    v.fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |c, q| {
        [c[0].min(q[0]), c[1].min(q[1]), c[2].max(q[0]), c[3].max(q[1])]
    })
}

/// Lo que queda de cada pieza convexa fuera de los triángulos, con el número de la pieza de la que sale.
pub fn restar<'a>(piezas: impl Iterator<Item = &'a [[f64; 4]]>, huecos: &[[[f64; 2]; 3]]) -> Vec<(usize, Pieza)> {
    let huecos: Vec<[[f64; 2]; 3]> = (huecos.iter())
        .filter_map(|&[a, b, c]| {
            let doble = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
            // Siempre en sentido antihorario.
            (doble.abs() > 1e-10).then_some(if doble > 0.0 { [a, b, c] } else { [a, c, b] })
        })
        .collect();
    let cajas: Vec<[f64; 4]> = huecos.iter().map(|h| caja(h.iter().copied())).collect();
    let casillas = Casillas::nuevas(&cajas);
    let mut salida = Vec::new();
    for (i, p) in piezas.enumerate() {
        let c = caja(p.iter().map(|q| [q[0], q[1]]));
        let mut cerca: Vec<usize> = if huecos.is_empty() {
            Vec::new()
        } else {
            casillas.cerca(&c).collect()
        };
        cerca.sort_unstable();
        cerca.dedup();
        let mut quedan: Vec<Pieza> = vec![p.to_vec()];
        for k in cerca {
            let d = &cajas[k];
            if d[0] >= c[2] || d[2] <= c[0] || d[1] >= c[3] || d[3] <= c[1] {
                continue;
            }
            let h = &huecos[k];
            quedan = (quedan.into_iter())
                .flat_map(|p| {
                    // Cada lado separa un pedazo de afuera; lo que sobrevive a los tres está tapado.
                    let (mut resto, mut afuera) = (p.clone(), Vec::new());
                    for j in 0..3 {
                        let [adentro, fuera] = partir(&resto, h[j], h[(j + 1) % 3]);
                        if !fuera.is_empty() {
                            afuera.push(fuera);
                        }
                        resto = adentro;
                        if resto.is_empty() {
                            // No se tocan: queda entera, sin cortes de más.
                            return vec![p];
                        }
                    }
                    afuera
                })
                .collect();
        }
        salida.extend(quedan.into_iter().map(|p| (i, p)));
    }
    salida
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_area_y_las_cotas_se_conservan() {
        let plano = |x: f64, y: f64| [x, y, 3.0 + 0.1 * x - 0.2 * y, 0.0];
        let piezas = [
            vec![plano(0.0, 0.0), plano(10.0, 0.0), plano(10.0, 10.0)],
            vec![plano(0.0, 0.0), plano(10.0, 10.0), plano(0.0, 10.0)],
            vec![plano(20.0, 0.0), plano(30.0, 0.0), plano(20.0, 10.0)],
        ];
        // Un cuadrado de 4×4 en dos triángulos, uno en cada sentido.
        let huecos = [
            [[3.0, 3.0], [7.0, 3.0], [7.0, 7.0]],
            [[3.0, 3.0], [3.0, 7.0], [7.0, 7.0]],
        ];
        let v = restar(piezas.iter().map(Vec::as_slice), &huecos);
        let suma = |i: usize| v.iter().filter(|(k, _)| *k == i).map(|(_, p)| area(p)).sum::<f64>();
        assert!((suma(0) - 42.0).abs() < 1e-9 && (suma(1) - 42.0).abs() < 1e-9);
        assert_eq!(v.iter().filter(|(k, _)| *k == 2).count(), 1);
        for q in v.iter().flat_map(|(_, p)| p) {
            assert!((q[2] - plano(q[0], q[1])[2]).abs() < 1e-9);
            assert!(!(q[0] > 3.0 + 1e-9 && q[0] < 7.0 - 1e-9 && q[1] > 3.0 + 1e-9 && q[1] < 7.0 - 1e-9));
        }
    }
}

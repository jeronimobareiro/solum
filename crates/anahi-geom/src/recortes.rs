// SPDX-License-Identifier: GPL-3.0-or-later
//! Recorte de polígonos convexos. Los vértices llevan x, y y otros valores que se interpolan.

pub(crate) type Lugar = [f64; 2];

/// Diferencias menores que esto son redondeo.
const CERO: f64 = 1e-10;

/// Parte de un polígono convexo donde `f`, que es lineal, no es negativa.
pub(crate) fn recorte<const N: usize>(v: &[[f64; N]], f: impl Fn(&[f64; N]) -> f64) -> Vec<[f64; N]> {
    let mut salida = Vec::with_capacity(v.len() + 1);
    for (i, p) in v.iter().enumerate() {
        let q = &v[(i + 1) % v.len()];
        let (a, b) = (f(p), f(q));
        if a >= 0.0 {
            salida.push(*p);
        }
        if (a > 0.0 && b < 0.0) || (a < 0.0 && b > 0.0) {
            // Siempre desde el lado positivo: las dos mitades comparten el mismo vértice exacto.
            let (p, q, a, b) = if a > 0.0 { (p, q, a, b) } else { (q, p, b, a) };
            let k = a / (a - b);
            salida.push(std::array::from_fn(|i| p[i] + k * (q[i] - p[i])));
        }
    }
    salida
}

/// Las partes donde `f` es positiva y donde no. Si es cero en toda la pieza, va en la segunda.
pub(crate) fn dividir<const N: usize>(v: &[[f64; N]], f: impl Fn(&[f64; N]) -> f64) -> [Vec<[f64; N]>; 2] {
    if v.iter().all(|p| f(p) <= CERO) {
        [Vec::new(), v.to_vec()]
    } else if v.iter().all(|p| f(p) >= -CERO) {
        [v.to_vec(), Vec::new()]
    } else {
        // Del mismo vértice de partida en las dos, para que el corte sea idéntico.
        let positiva = recorte(v, &f);
        let mut otra = Vec::with_capacity(v.len() + 1);
        for (i, p) in v.iter().enumerate() {
            let q = &v[(i + 1) % v.len()];
            let (a, b) = (f(p), f(q));
            if a <= 0.0 {
                otra.push(*p);
            }
            if (a > 0.0 && b < 0.0) || (a < 0.0 && b > 0.0) {
                let (p, q, a, b) = if a > 0.0 { (p, q, a, b) } else { (q, p, b, a) };
                let k = a / (a - b);
                otra.push(std::array::from_fn(|i| p[i] + k * (q[i] - p[i])));
            }
        }
        [positiva, otra]
    }
}

/// Doble del área, positivo en sentido antihorario.
pub(crate) fn doble_area<const N: usize>(v: &[[f64; N]]) -> f64 {
    let Some(o) = v.first() else { return 0.0 };
    v.windows(2)
        .map(|w| (w[0][0] - o[0]) * (w[1][1] - o[1]) - (w[1][0] - o[0]) * (w[0][1] - o[1]))
        .sum()
}

/// Un corte justo por un vértice o una arista deja piezas sin área.
pub(crate) fn vacia<const N: usize>(v: &[[f64; N]]) -> bool {
    v.len() < 3 || doble_area(v).abs() < 1e-9
}

pub(crate) fn caja<const N: usize>(v: &[[f64; N]]) -> [f64; 4] {
    v.iter()
        .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |[a, b, c, d], p| {
            [a.min(p[0]), b.min(p[1]), c.max(p[0]), d.max(p[1])]
        })
}

pub(crate) fn se_tocan(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

/// Parte de `v` adentro de un convexo antihorario.
pub(crate) fn en_convexo<const N: usize>(v: &[[f64; N]], convexo: &[Lugar]) -> Vec<[f64; N]> {
    let mut v = v.to_vec();
    for i in 0..convexo.len() {
        let (a, b) = (convexo[i], convexo[(i + 1) % convexo.len()]);
        v = recorte(&v, |p| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]));
        if v.len() < 3 {
            return Vec::new();
        }
    }
    v
}

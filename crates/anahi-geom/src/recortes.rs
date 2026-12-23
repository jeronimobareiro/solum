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

/// Grilla para saber qué cajas pueden tocar un lugar sin recorrerlas todas.
pub(crate) struct Casillas {
    zona: [f64; 4],
    lado: f64,
    columnas: usize,
    filas: usize,
    dentro: Vec<Vec<usize>>,
}

impl Casillas {
    pub fn nuevas(cajas: &[[f64; 4]]) -> Self {
        let zona = cajas
            .iter()
            .copied()
            .reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])
            .unwrap_or_default();
        let (dx, dy) = (zona[2] - zona[0], zona[3] - zona[1]);
        // Del tamaño medio de una caja: cada una cae en pocas casillas.
        let lado = (dx * dy / cajas.len().max(1) as f64)
            .sqrt()
            .max(dx.max(dy) / 2000.0)
            .max(1e-3);
        let mut s = Self {
            zona,
            lado,
            columnas: 2001,
            filas: 2001,
            dentro: Vec::new(),
        };
        let [columnas, filas] = s.casilla([zona[2], zona[3]]).map(|k| k + 1);
        (s.columnas, s.filas, s.dentro) = (columnas, filas, vec![Vec::new(); columnas * filas]);
        for (i, c) in cajas.iter().enumerate() {
            for k in s.rango(c) {
                s.dentro[k].push(i);
            }
        }
        s
    }

    fn casilla(&self, p: Lugar) -> [usize; 2] {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // acotado a la grilla
        let en = |v: f64, desde: f64, n: usize| (((v - desde) / self.lado).max(0.0) as usize).min(n - 1);
        [
            en(p[0], self.zona[0], self.columnas),
            en(p[1], self.zona[1], self.filas),
        ]
    }

    fn rango(&self, c: &[f64; 4]) -> impl Iterator<Item = usize> + use<> {
        let ([x0, y0], [x1, y1]) = (self.casilla([c[0], c[1]]), self.casilla([c[2], c[3]]));
        let columnas = self.columnas;
        (y0..=y1).flat_map(move |y| (x0..=x1).map(move |x| y * columnas + x))
    }

    /// Candidatas a tocar la caja; una puede salir más de una vez.
    pub fn cerca(&self, c: &[f64; 4]) -> impl Iterator<Item = usize> + '_ {
        let nada = !se_tocan(c, &self.zona);
        self.rango(c)
            .filter(move |_| !nada)
            .flat_map(|k| self.dentro[k].iter().copied())
    }
}

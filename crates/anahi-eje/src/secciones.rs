// SPDX-License-Identifier: GPL-3.0-or-later
//! Áreas de corte y relleno en una sección, y volumen a lo largo del eje.

/// Lo que encierra una sección entre el terreno y el proyecto.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Areas {
    pub corte: f64,
    pub relleno: f64,
    /// Área por desvío de su centro. Con esto se corrige el volumen en las curvas.
    pub momento: [f64; 2],
}

impl Areas {
    /// En curva, lo que está del lado de afuera recorre más que el eje.
    fn eficaces(&self, curvatura: f64) -> [f64; 2] {
        [
            self.corte - curvatura * self.momento[0],
            self.relleno - curvatura * self.momento[1],
        ]
    }
}

/// Corte y relleno entre dos líneas de `[desvío, cota]`, ordenadas por desvío, donde existen las dos.
pub fn areas(terreno: &[[f64; 2]], proyecto: &[[f64; 2]]) -> Areas {
    let mut a = Areas::default();
    let extremos = |v: &[[f64; 2]]| Some([v.first()?[0], v.last()?[0]]);
    let (Some(t), Some(p)) = (extremos(terreno), extremos(proyecto)) else {
        return a;
    };
    let [desde, hasta] = [t[0].max(p[0]), t[1].min(p[1])];
    if desde >= hasta {
        return a;
    }
    let mut x: Vec<f64> = (terreno.iter().chain(proyecto))
        .map(|q| q[0])
        .filter(|x| *x > desde && *x < hasta)
        .chain([desde, hasta])
        .collect();
    x.sort_by(f64::total_cmp);
    for w in x.windows(2).filter(|w| w[1] > w[0]) {
        // Una pared vertical tiene dos cotas en el mismo desvío: se toma la de adentro del intervalo.
        let [ta, tb] = lado(terreno, w[0], w[1]);
        let [pa, pb] = lado(proyecto, w[0], w[1]);
        let (da, db) = (ta - pa, tb - pb);
        let mut poner = |x0: f64, x1: f64, d0: f64, d1: f64| {
            let ancho = x1 - x0;
            let area = ancho * (d0 + d1) / 2.0;
            let momento = ancho * (x0 * (2.0 * d0 + d1) + x1 * (d0 + 2.0 * d1)) / 6.0;
            if area > 0.0 {
                a.corte += area;
                a.momento[0] += momento;
            } else {
                a.relleno -= area;
                a.momento[1] -= momento;
            }
        };
        if da * db < 0.0 {
            let m = w[0] + (w[1] - w[0]) * da / (da - db);
            poner(w[0], m, da, 0.0);
            poner(m, w[1], 0.0, db);
        } else {
            poner(w[0], w[1], da, db);
        }
    }
    a
}

/// Cotas de la línea en los dos bordes de un intervalo que no tiene vértices adentro.
fn lado(v: &[[f64; 2]], a: f64, b: f64) -> [f64; 2] {
    let m = (a + b) / 2.0;
    let i = v.partition_point(|q| q[0] <= m).clamp(1, v.len() - 1);
    let (p, q) = (v[i - 1], v[i]);
    let g = (q[1] - p[1]) / (q[0] - p[0]);
    [p[1] + g * (a - p[0]), p[1] + g * (b - p[0])]
}

/// Volumen entre dos secciones seguidas, por los dos métodos: `[corte, relleno]`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Volumen {
    pub area_media: [f64; 2],
    pub prismoidal: [f64; 2],
}

/// `secciones` son la primera, la del medio y la última, cada una con la curvatura del eje en ella.
pub fn volumen(secciones: [(Areas, f64); 3], largo: f64) -> Volumen {
    let [a, m, b] = secciones.map(|(s, k)| s.eficaces(k));
    let par = |f: &dyn Fn(usize) -> f64| [f(0), f(1)];
    Volumen {
        area_media: par(&|i| largo * (a[i] + b[i]) / 2.0),
        prismoidal: par(&|i| largo * (a[i] + 4.0 * m[i] + b[i]) / 6.0),
    }
}

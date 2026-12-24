// SPDX-License-Identifier: GPL-3.0-or-later
//! Sobreancho: lo que se ensancha la calzada del lado de adentro de cada curva.

use crate::Eje;
use crate::peralte::curvas;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ensanche {
    pub vertice: usize,
    pub radio: f64,
    /// 1 si dobla a la derecha, −1 si a la izquierda.
    pub signo: f64,
    pub ancho: f64,
    /// Dónde empieza, dónde está completo, hasta dónde, y dónde termina.
    pub lugares: [f64; 4],
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sobreancho {
    pub curvas: Vec<Ensanche>,
}

impl Sobreancho {
    /// Llega completo al arco, en `largo` o en la clotoide si es más corta. Sin clotoide se gana en lo que hay antes.
    pub fn nuevo(eje: &Eje, largo: f64, pedido: impl Fn(usize, f64) -> Option<f64>) -> Self {
        let curvas = (curvas(eje).into_iter())
            .filter_map(|c| {
                let ancho = pedido(c.vertice, c.radio)?;
                let [a, b, d, f] = c.lugares;
                let en = |clotoide: f64| if clotoide > 0.0 { largo.min(clotoide) } else { largo };
                Some(Ensanche {
                    vertice: c.vertice,
                    radio: c.radio,
                    signo: c.signo,
                    ancho,
                    lugares: [b - en(b - a), b, d, d + en(f - d)],
                })
            })
            .collect();
        Self { curvas }
    }

    /// Cuánto se ensancha a la izquierda y a la derecha. Donde dos curvas se pisan, manda la que pide más.
    pub fn en(&self, s: f64) -> [f64; 2] {
        let mut v = [0.0f64; 2];
        for c in &self.curvas {
            let [a, b, d, f] = c.lugares;
            let parte = if s < b {
                (s - a) / (b - a).max(1e-9)
            } else if s > d {
                (f - s) / (f - d).max(1e-9)
            } else {
                1.0
            };
            let lado = usize::from(c.signo > 0.0);
            v[lado] = v[lado].max(c.ancho * parte.clamp(0.0, 1.0));
        }
        v
    }
}

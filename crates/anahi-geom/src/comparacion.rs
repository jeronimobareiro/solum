// SPDX-License-Identifier: GPL-3.0-or-later
//! Diferencia exacta entre dos terrenos medidos en momentos distintos.

use crate::recortes::{Casillas, Lugar, caja, dividir, doble_area, en_convexo, se_tocan, vacia};
use crate::{Suelo, Tin, Volumen};

/// Lo que cambió donde los dos terrenos se superponen.
#[derive(Clone, Debug, Default)]
pub struct Comparacion {
    /// Polígonos convexos con x, y, cota de antes y de después. Los dos terrenos son planos en cada uno.
    pub piezas: Vec<(Vec<[f64; 4]>, Suelo)>,
    pub volumen: Volumen,
    /// Área en planta que tienen en común.
    pub area: f64,
    /// Mayor altura de corte y de relleno.
    pub alturas: [f64; 2],
}

/// Plano `z = a·x + b·y + c` de un triángulo, con x e y medidos desde `o`.
fn plano(t: &[[f64; 3]; 3], o: Lugar) -> [f64; 3] {
    let [p, q, r] = t.map(|p| [p[0] - o[0], p[1] - o[1], p[2]]);
    let (u, v) = (
        [q[0] - p[0], q[1] - p[1], q[2] - p[2]],
        [r[0] - p[0], r[1] - p[1], r[2] - p[2]],
    );
    let det = u[0] * v[1] - u[1] * v[0];
    let a = (u[2] * v[1] - u[1] * v[2]) / det;
    let b = (u[0] * v[2] - u[2] * v[0]) / det;
    [a, b, p[2] - a * p[0] - b * p[1]]
}

/// Corta los triángulos de `antes` con los de `despues`. Lo que bajó es corte; lo que subió, relleno.
pub fn comparar(antes: &Tin, despues: &Tin) -> Comparacion {
    let triangulos = |t: &Tin| -> Vec<[[f64; 3]; 3]> {
        t.caras
            .iter()
            .map(|c| c.map(|i| t.vertices[i]).map(|p| [p.x, p.y, p.z]))
            .collect()
    };
    let (a, b) = (triangulos(antes), triangulos(despues));
    let mut s = Comparacion::default();
    if a.is_empty() || b.is_empty() {
        return s;
    }
    let cajas: Vec<[f64; 4]> = b.iter().map(|t| caja(t)).collect();
    let casillas = Casillas::nuevas(&cajas);
    let mut visto = vec![usize::MAX; b.len()];
    for (i, t) in a.iter().enumerate() {
        let c = caja(t);
        for j in casillas.cerca(&c) {
            if visto[j] == i || !se_tocan(&c, &cajas[j]) {
                continue;
            }
            visto[j] = i;
            s.sumar(t, &b[j]);
        }
    }
    s
}

impl Comparacion {
    fn sumar(&mut self, t: &[[f64; 3]; 3], u: &[[f64; 3]; 3]) {
        let v = en_convexo(t, &u.map(|p| [p[0], p[1]]));
        if vacia(&v) {
            return;
        }
        self.area += doble_area(&v) / 2.0;
        let o = [u[0][0], u[0][1]];
        let p = plano(u, o);
        let v: Vec<[f64; 4]> = v
            .iter()
            .map(|q| [q[0], q[1], q[2], p[0] * (q[0] - o[0]) + p[1] * (q[1] - o[1]) + p[2]])
            .collect();
        let [baja, resto] = dividir(&v, |q| q[2] - q[3]);
        let [sube, igual] = dividir(&resto, |q| q[3] - q[2]);
        for (v, suelo) in [(baja, Suelo::Corte), (sube, Suelo::Relleno), (igual, Suelo::Natural)] {
            if vacia(&v) {
                continue;
            }
            let k = usize::from(suelo == Suelo::Relleno);
            let mut suma = 0.0;
            for w in v[1..].windows(2) {
                let area = doble_area(&[v[0], w[0], w[1]]) / 2.0;
                suma += area * [v[0], w[0], w[1]].iter().map(|q| q[3] - q[2]).sum::<f64>() / 3.0;
            }
            if suelo != Suelo::Natural {
                *[&mut self.volumen.corte, &mut self.volumen.relleno][k] += suma.abs();
                self.alturas[k] = v.iter().map(|q| (q[3] - q[2]).abs()).fold(self.alturas[k], f64::max);
            }
            self.piezas.push((v, suelo));
        }
    }
}

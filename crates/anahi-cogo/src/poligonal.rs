// SPDX-License-Identifier: GPL-3.0-or-later
//! Polígono dado por el acimut y la distancia de cada lado, como en un título.

use crate::{Lugar, inversa, radiar};

/// Si la abertura pasa esta parte del perímetro no es un error de medida: falta un lado.
const FALTA: f64 = 0.01;

#[derive(Clone, Debug, PartialEq)]
pub struct Poligonal {
    /// Sin repetir el primero.
    pub vertices: Vec<Lugar>,
    /// Suma de los lados dados.
    pub perimetro: f64,
    /// Lo que le falta a la última punta para volver al comienzo, en norte y este.
    pub abertura: Lugar,
    /// Los lados dados no cierran: se agregó uno, de la última punta al comienzo.
    pub agregado: bool,
}

impl Poligonal {
    /// Acimut y distancia de cada lado. Con `repartir`, el error de cierre se reparte según el largo de los lados
    /// (Bowditch). Sin repartir, lo absorbe el último lado. `None` si no llega a ser un polígono.
    pub fn nueva(desde: Lugar, lados: &[(f64, f64)], repartir: bool) -> Option<Self> {
        let perimetro: f64 = lados.iter().map(|l| l.1).sum();
        let mut puntas = Vec::with_capacity(lados.len() + 1);
        puntas.push([0.0; 2]);
        for (acimut, distancia) in lados {
            let p = puntas.last().copied()?;
            // Alrededor de cero, donde los números tienen más cifras.
            puntas.push(radiar(p, *acimut, *distancia));
        }
        let fin = puntas.last().copied()?;
        let abertura = [-fin[0], -fin[1]];
        let agregado = abertura[0].hypot(abertura[1]) > FALTA * perimetro;
        if !agregado {
            if repartir && perimetro > 0.0 {
                let mut largo = 0.0;
                for (p, (_, d)) in puntas[1..].iter_mut().zip(lados) {
                    largo += d;
                    let k = largo / perimetro;
                    *p = [p[0] + k * abertura[0], p[1] + k * abertura[1]];
                }
            }
            puntas.pop();
        }
        (puntas.len() > 2).then(|| Self {
            vertices: puntas.iter().map(|p| [desde[0] + p[0], desde[1] + p[1]]).collect(),
            perimetro,
            abertura,
            agregado,
        })
    }

    /// Largo de la abertura.
    pub fn error(&self) -> f64 {
        self.abertura[0].hypot(self.abertura[1])
    }

    /// Acimut y distancia del lado que se agregó.
    pub fn lado_que_falta(&self) -> Option<(f64, f64)> {
        if !self.agregado {
            return None;
        }
        let i = inversa([0.0; 3], [self.abertura[0], self.abertura[1], 0.0]);
        Some((i.acimut?, i.distancia))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use super::*;

    fn cerca(a: Lugar, b: Lugar) {
        assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9, "{a:?} {b:?}");
    }

    #[test]
    fn cierra_reparte_y_completa() {
        let desde = [7_240_000.0, 435_000.0];
        let exacto = [(90.0, 40.0), (0.0, 30.0), (270.0, 40.0), (180.0, 30.0)];
        let p = Poligonal::nueva(desde, &exacto, true).unwrap();
        assert!(p.error() < 1e-9 && !p.agregado && p.vertices.len() == 4);
        cerca(p.vertices[2], [desde[0] + 30.0, desde[1] + 40.0]);
        // 14 cm de más hacia el este en 140,14 m: a cada lado le toca según su largo.
        let mut con_error = exacto;
        con_error[0].1 = 40.14;
        let p = Poligonal::nueva(desde, &con_error, true).unwrap();
        assert!((p.error() - 0.14).abs() < 1e-9 && !p.agregado);
        cerca(p.vertices[1], [desde[0], desde[1] + 40.14 - 0.14 * 40.14 / 140.14]);
        let p = Poligonal::nueva(desde, &con_error, false).unwrap();
        cerca(p.vertices[1], [desde[0], desde[1] + 40.14]);
        cerca(p.vertices[3], [desde[0] + 30.0, desde[1] + 0.14]);
        // Sin el último lado, lo calcula.
        let p = Poligonal::nueva(desde, &exacto[..3], true).unwrap();
        let (a, d) = p.lado_que_falta().unwrap();
        assert!((a - 180.0).abs() < 1e-9 && (d - 30.0).abs() < 1e-9 && p.vertices.len() == 4);
        assert!(Poligonal::nueva(desde, &exacto[..1], true).is_none());
    }
}

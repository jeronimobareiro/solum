// SPDX-License-Identifier: GPL-3.0-or-later
//! Elige con cuántos puntos alcanza para que la superficie no se aparte más que un error vertical.

use spade::{FloatTriangulation as _, HasPosition as _, InsertionError, PositionInTriangulation, Triangulation as _};

use crate::lineas::{self, Malla};
use crate::{Punto, Tin};

/// Dice cuáles de los puntos hacen falta. `fijos` son los que tienen que quedar, como los del borde.
///
/// Empieza por los fijos y agrega en cada triángulo el punto que peor queda, hasta que ninguno se
/// aparte más que `error`.
pub fn simplificar(
    puntos: &[Punto],
    fijos: &[bool],
    breaklines: &[Vec<Punto>],
    error: f64,
) -> Result<Vec<bool>, InsertionError> {
    let mut queda = fijos.to_vec();
    let mut malla = Malla::new();
    for (p, _) in puntos.iter().zip(fijos).filter(|(_, f)| **f) {
        malla.insert(*p)?;
    }
    lineas::breaklines(&mut malla, breaklines)?;
    let mut faltan: Vec<usize> = (0..puntos.len()).filter(|i| !queda[*i]).collect();
    loop {
        let mut peor: Vec<Option<(f64, usize)>> = vec![None; malla.num_all_faces()];
        let mut sueltos = Vec::new();
        {
            let interpola = malla.barycentric();
            faltan.retain(|i| {
                let p = puntos[*i];
                let cara = match malla.locate(p.position()) {
                    PositionInTriangulation::OnFace(f) => Some(f.index()),
                    PositionInTriangulation::OnEdge(e) => {
                        let e = malla.directed_edge(e);
                        let f = e.face().as_inner().or(e.rev().face().as_inner());
                        f.map(|f| f.fix().index())
                    }
                    PositionInTriangulation::OnVertex(_) => return false,
                    _ => None,
                };
                let z = interpola.interpolate(|v| v.data().z, p.position());
                match cara.zip(z) {
                    Some((f, z)) => {
                        let e = (z - p.z).abs();
                        if e > error && peor[f].is_none_or(|(m, _)| e > m) {
                            peor[f] = Some((e, *i));
                        }
                    }
                    // Afuera de lo que cubren los fijos: hace falta.
                    None => sueltos.push(*i),
                }
                true
            });
        }
        let nuevos: Vec<usize> = peor.into_iter().flatten().map(|(_, i)| i).chain(sueltos).collect();
        if nuevos.is_empty() {
            return Ok(queda);
        }
        for i in nuevos {
            malla.insert(puntos[i])?;
            queda[i] = true;
        }
        faltan.retain(|i| !queda[*i]);
    }
}

impl Tin {
    /// Vértices que están en el borde de la superficie.
    pub fn en_borde(&self) -> impl Iterator<Item = usize> + '_ {
        self.borde.iter().flat_map(|(a, b)| [*a, *b])
    }
}

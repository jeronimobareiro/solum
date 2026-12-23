// SPDX-License-Identifier: GPL-3.0-or-later
//! Factor entre la distancia que se mide en el plano UTM y la que se mide en el terreno.

use crate::{Geografica, K0, Plana, Utm};

/// Los factores son distancia en la cuadrícula sobre distancia real: menores que 1, la cuadrícula acorta.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Factor {
    /// Del elipsoide a la cuadrícula.
    pub escala: f64,
    /// Del terreno al elipsoide.
    pub altura: f64,
}

impl Factor {
    /// Del terreno a la cuadrícula. Una distancia UTM dividida por esto da la del terreno;
    /// un área se divide por su cuadrado.
    pub fn combinado(self) -> f64 {
        self.escala * self.altura
    }
}

/// Factor en un punto.
///
/// `altura` es sobre el elipsoide. Con la cota sobre el nivel del mar el error es de 1 mm por
/// kilómetro cada 6,4 m de ondulación del geoide.
pub fn factor(sistema: Utm, p: Plana, altura: f64) -> Result<Factor, String> {
    // Fuera de este rango es un dato equivocado: ningún terreno está ahí.
    if !(-1_000.0..=10_000.0).contains(&altura) {
        return Err(format!("Altura {altura:.3} m: tiene que estar entre -1000 y 10000 m"));
    }
    let g = sistema.a_geografica(p)?;
    let r = sistema.elipsoide().radio_medio(g.latitud.to_radians());
    Ok(Factor {
        escala: escala(sistema, g)?,
        altura: r / (r + altura),
    })
}

/// Distancia horizontal en el terreno entre dos puntos UTM, a la altura media indicada.
///
/// La escala cambia a lo largo de la línea, así que se promedia su inversa con la regla de
/// Simpson: extremos y punto medio.
pub fn a_terreno(sistema: Utm, a: Plana, b: Plana, altura: f64) -> Result<f64, String> {
    let medio = Plana {
        norte: f64::midpoint(a.norte, b.norte),
        este: f64::midpoint(a.este, b.este),
    };
    let inversa = |p| factor(sistema, p, altura).map(|f| 1.0 / f.combinado());
    let media = (inversa(a)? + 4.0 * inversa(medio)? + inversa(b)?) / 6.0;
    Ok((b.norte - a.norte).hypot(b.este - a.este) * media)
}

fn escala(sistema: Utm, g: Geografica) -> Result<f64, String> {
    let dl = sistema.desde_meridiano(g)?.to_radians();
    Ok(K0 * sistema.elipsoide().escala(g.latitud.to_radians(), dl))
}

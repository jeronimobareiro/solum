// SPDX-License-Identifier: GPL-3.0-or-later
//! Límites del Manual de Carreteras del Paraguay, MOPC, revisión 2019, unidad 3, volumen 3.1, capítulo 3.1.1.
//! Al lado de cada valor va la tabla o la página de donde sale.

use anahi_formato::slm::Diseno;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Categoria {
    /// Red secundaria y terciaria: el manual los llama caminos.
    Camino,
    /// Red primaria con las dos manos en una calzada.
    Bidireccional,
    /// Red primaria con una calzada por mano.
    Unidireccional,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relieve {
    Llano,
    Ondulado,
    Montanoso,
}

impl Categoria {
    pub const TODAS: [Self; 3] = [Self::Camino, Self::Bidireccional, Self::Unidireccional];

    pub fn nombre(self) -> &'static str {
        match self {
            Self::Camino => "Red secundaria o terciaria",
            Self::Bidireccional => "Red primaria, una calzada",
            Self::Unidireccional => "Red primaria, dos calzadas",
        }
    }

    /// km/h, tabla 3.1_18. Las de una calzada llegan a 110 porque la 3.1_27 no da clotoide para 120.
    pub fn velocidades(self) -> &'static [u32] {
        match self {
            Self::Camino => &[30, 40, 50, 60, 70, 80],
            Self::Bidireccional => &[80, 90, 100, 110],
            Self::Unidireccional => &[80, 90, 100, 110, 120],
        }
    }
}

impl Relieve {
    pub const TODOS: [Self; 3] = [Self::Llano, Self::Ondulado, Self::Montanoso];

    pub fn nombre(self) -> &'static str {
        match self {
            Self::Llano => "Llano",
            Self::Ondulado => "Ondulado",
            Self::Montanoso => "Montañoso",
        }
    }
}

/// Tabla 3.1_18.
fn radio(c: Categoria, v: u32) -> Option<f64> {
    Some(match (c, v) {
        (Categoria::Camino, 30) => 25.0,
        (Categoria::Camino, 40) => 50.0,
        (Categoria::Camino, 50) => 80.0,
        (Categoria::Camino, 60) => 120.0,
        (Categoria::Camino, 70) => 180.0,
        (_, 80) => 250.0,
        (_, 90) => 330.0,
        (_, 100) => 425.0,
        (_, 110) => 540.0,
        (_, 120) => 700.0,
        _ => return None,
    })
}

/// Parámetro A mínimo, tabla 3.1_27. Los caminos, con la columna bidireccional.
fn clotoide(c: Categoria, v: u32) -> Option<f64> {
    use Categoria::{Bidireccional, Camino, Unidireccional};
    Some(match (c, v) {
        (Camino, 40) => 29.0,
        (Camino, 50) => 37.0,
        (Camino, 60) => 48.0,
        (Camino, 70) => 60.0,
        (Camino, 80) => 83.0,
        (Bidireccional, 80) => 89.0,
        (Bidireccional, 90) => 110.0,
        (Bidireccional, 100) => 142.0,
        (Bidireccional, 110) => 190.0,
        (Unidireccional, 80) => 125.0,
        (Unidireccional, 90) => 144.0,
        (Unidireccional, 100) => 173.0,
        (Unidireccional, 110) => 195.0,
        (Unidireccional, 120) => 234.0,
        _ => return None,
    })
}

/// Distancia de visibilidad de frenado en horizontal, tabla 3.1_10.
fn frenado(v: u32) -> Option<f64> {
    Some(match v {
        30 => 25.0,
        40 => 38.0,
        50 => 52.0,
        60 => 70.0,
        70 => 90.0,
        80 => 115.0,
        90 => 145.0,
        100 => 175.0,
        110 => 210.0,
        120 => 250.0,
        _ => return None,
    })
}

/// Tabla 3.1_29. No da valores para menos de 50 ni para más de 110 km/h.
fn pendiente(r: Relieve, v: u32) -> Option<f64> {
    let i = [50, 60, 70, 80, 90, 100, 110].iter().position(|q| *q == v)?;
    let fila: [u32; 7] = match r {
        Relieve::Llano => [6, 5, 4, 4, 3, 3, 3],
        Relieve::Ondulado => [7, 6, 5, 5, 4, 4, 4],
        Relieve::Montanoso => [9, 8, 7, 7, 6, 5, 5],
    };
    Some(f64::from(fila[i]) / 100.0)
}

/// `None` si el manual no usa esa velocidad en esa categoría.
pub fn limites(c: Categoria, r: Relieve, velocidad: u32) -> Option<Diseno> {
    c.velocidades().contains(&velocidad).then_some(())?;
    let d = frenado(velocidad)?;
    let v = f64::from(velocidad);
    // Por debajo de 40 km/h no pide clotoide, página 99.
    let con_clotoide = velocidad >= 40;
    let sin_clotoide = if c == Categoria::Camino { 1500.0 } else { 3000.0 };
    let arriba = |k: f64| (k * 10.0).ceil() / 10.0;
    Some(Diseno {
        norma: format!(
            "Manual de Carreteras del Paraguay, revisión 2019, volumen 3.1. {}, terreno {}",
            c.nombre(),
            r.nombre().to_lowercase()
        ),
        velocidad: v,
        radio: Some(radio(c, velocidad)?),
        clotoide: None,
        clotoide_a: clotoide(c, velocidad),
        guiado_optico: con_clotoide,
        radio_sin_clotoide: con_clotoide.then_some(sin_clotoide),
        pendiente_maxima: pendiente(r, velocidad),
        // El 0,5 % es una recomendación solo para los cortes, página 111.
        pendiente_minima: None,
        // Páginas 115 y 116: criterio de seguridad con D < L, C1 = 425 y C2 = 120.
        k_convexa: Some(arriba(d * d / 425.0)),
        k_concava: Some(arriba(d * d / (120.0 + 3.5 * d))),
        curva_vertical: Some(0.6 * v),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use super::*;

    /// El manual da la fórmula y la tabla de radios: cada una controla a la otra.
    #[test]
    fn los_radios_salen_de_la_formula_del_manual() {
        for c in Categoria::TODAS {
            for v in c.velocidades() {
                let f = f64::from(*v);
                let suma = if c == Categoria::Camino {
                    0.07 + 0.265 - f / 602.4
                } else {
                    0.08 + 0.193 - f / 1134.0
                };
                let calculado = f * f / (127.0 * suma);
                let tabla = limites(c, Relieve::Llano, *v).unwrap().radio.unwrap();
                // La tabla viene redondeada a 5, 10 o 25 m.
                assert!(
                    (tabla - calculado).abs() < (0.04 * calculado).max(5.0),
                    "{v}: {tabla} {calculado}"
                );
            }
        }
    }

    #[test]
    fn camino_a_60() {
        let d = limites(Categoria::Camino, Relieve::Ondulado, 60).unwrap();
        assert_eq!(
            (d.radio, d.clotoide_a, d.pendiente_maxima),
            (Some(120.0), Some(48.0), Some(0.06))
        );
        assert_eq!(
            (d.k_convexa, d.k_concava, d.curva_vertical),
            (Some(11.6), Some(13.5), Some(36.0))
        );
        assert!(limites(Categoria::Camino, Relieve::Llano, 100).is_none());
        // Donde el manual no da un valor, no se controla.
        let d = limites(Categoria::Camino, Relieve::Llano, 30).unwrap();
        assert!(d.clotoide_a.is_none() && !d.guiado_optico && d.pendiente_maxima.is_none());
        assert!(Categoria::TODAS.iter().all(|c| {
            (c.velocidades().iter())
                .all(|v| limites(*c, Relieve::Llano, *v).is_some_and(|d| *v < 40 || d.clotoide_a.is_some()))
        }));
    }
}

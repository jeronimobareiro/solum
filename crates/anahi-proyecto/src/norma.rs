// SPDX-License-Identifier: GPL-3.0-or-later
//! Límites del Manual de Carreteras del Paraguay, MOPC, revisión 2019, unidad 3, volumen 3.1, capítulo 3.1.1.
//! Al lado de cada valor va la tabla o la página de donde sale.

use anahi_formato::slm::{Diseno, Red};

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

/// Radio, y sobreancho para calzadas de 7,2, 6,6 y 6,0 m: de 50 km/h en más, cada 10. Tabla 3.1_24, dos carriles.
/// Donde la fila se corta, el manual no da valor para esa velocidad.
#[rustfmt::skip]
const SOBREANCHOS: [(f64, [&[f64]; 3]); 23] = [
    (3000.0, [&[0.0, 0.0, 0.0, 0.0, 0.0, 0.0], &[0.2, 0.3, 0.3, 0.3, 0.3, 0.3], &[0.5, 0.6, 0.6, 0.6, 0.6, 0.6]]),
    (2500.0, [&[0.0, 0.0, 0.0, 0.0, 0.0, 0.1], &[0.3, 0.3, 0.3, 0.3, 0.3, 0.4], &[0.6, 0.6, 0.6, 0.6, 0.6, 0.7]]),
    (2000.0, [&[0.0, 0.0, 0.0, 0.1, 0.1, 0.1], &[0.3, 0.3, 0.3, 0.4, 0.4, 0.4], &[0.6, 0.6, 0.6, 0.7, 0.7, 0.7]]),
    (1500.0, [&[0.0, 0.1, 0.1, 0.1, 0.1, 0.2], &[0.3, 0.4, 0.4, 0.4, 0.4, 0.5], &[0.6, 0.7, 0.7, 0.7, 0.7, 0.8]]),
    (1000.0, [&[0.1, 0.2, 0.2, 0.2, 0.3, 0.3], &[0.4, 0.5, 0.5, 0.5, 0.6, 0.6], &[0.7, 0.8, 0.8, 0.8, 0.9, 0.9]]),
    (900.0, [&[0.2, 0.2, 0.2, 0.3, 0.3, 0.3], &[0.5, 0.5, 0.5, 0.6, 0.6, 0.6], &[0.8, 0.8, 0.8, 0.9, 0.9, 0.9]]),
    (800.0, [&[0.2, 0.2, 0.3, 0.3, 0.3, 0.4], &[0.5, 0.5, 0.6, 0.6, 0.6, 0.7], &[0.8, 0.8, 0.9, 0.9, 0.9, 1.0]]),
    (700.0, [&[0.3, 0.3, 0.3, 0.4, 0.4, 0.4], &[0.6, 0.6, 0.6, 0.7, 0.7, 0.7], &[0.9, 0.9, 0.9, 1.0, 1.0, 1.0]]),
    (600.0, [&[0.3, 0.4, 0.4, 0.4, 0.5, 0.5], &[0.6, 0.7, 0.7, 0.7, 0.8, 0.8], &[0.9, 1.0, 1.0, 1.0, 1.1, 1.1]]),
    (500.0, [&[0.4, 0.4, 0.5, 0.5, 0.6, 0.6], &[0.7, 0.7, 0.8, 0.8, 0.9, 0.9], &[1.0, 1.0, 1.1, 1.1, 1.2, 1.2]]),
    (400.0, [&[0.5, 0.6, 0.6, 0.7, 0.7, 0.8], &[0.8, 0.9, 0.9, 1.0, 1.0, 1.1], &[1.1, 1.2, 1.2, 1.3, 1.3, 1.4]]),
    (300.0, [&[0.7, 0.8, 0.8, 0.9, 1.0, 1.0], &[1.0, 1.1, 1.1, 1.2, 1.3, 1.3], &[1.3, 1.4, 1.4, 1.5, 1.6, 1.6]]),
    (250.0, [&[0.9, 1.0, 1.0, 1.1, 1.1], &[1.2, 1.3, 1.3, 1.4, 1.4], &[1.5, 1.6, 1.6, 1.7, 1.7]]),
    (200.0, [&[1.1, 1.2, 1.3, 1.3], &[1.4, 1.5, 1.6, 1.6], &[1.7, 1.8, 1.9, 1.9]]),
    (150.0, [&[1.5, 1.6, 1.7, 1.8], &[1.8, 1.9, 2.0, 2.1], &[2.1, 2.2, 2.3, 2.4]]),
    (140.0, [&[1.6, 1.7], &[1.9, 2.0], &[2.2, 2.3]]),
    (130.0, [&[1.8, 1.8], &[2.1, 2.1], &[2.4, 2.4]]),
    (120.0, [&[1.9, 2.0], &[2.2, 2.3], &[2.5, 2.6]]),
    (110.0, [&[2.1, 2.2], &[2.4, 2.5], &[2.7, 2.8]]),
    (100.0, [&[2.3, 2.4], &[2.6, 2.7], &[2.9, 3.0]]),
    (90.0, [&[2.5], &[2.8], &[3.1]]),
    (80.0, [&[2.8], &[3.1], &[3.4]]),
    (70.0, [&[3.2], &[3.5], &[3.8]]),
];

/// Hasta qué radio llega la tabla.
pub const RADIO_CON_SOBREANCHO: f64 = 70.0;

/// Sobreancho de una curva. Con más radio que el de la tabla, ninguno. Entre dos valores de la tabla va el mayor, y por debajo de 0,60 m no hace falta, p. 97.
pub fn sobreancho(calzada: f64, velocidad: f64, radio: f64) -> Option<f64> {
    if radio > SOBREANCHOS[0].0 {
        return None;
    }
    let columna = [7.2, 6.6].iter().position(|a| calzada >= a - 1e-9).unwrap_or(2);
    let ultima = &SOBREANCHOS[SOBREANCHOS.len() - 1];
    let fila = SOBREANCHOS.iter().find(|f| radio >= f.0 - 1e-9).unwrap_or(ultima).1[columna];
    let i = ((velocidad - 50.0) / 10.0).ceil().max(0.0) as usize;
    let v = fila[i.min(fila.len() - 1)];
    (v >= 0.6).then_some(v)
}

/// Radio y peralte en %, tabla 3.1_9.
const CAMINOS: [[f64; 2]; 18] = [
    [350.0, 7.0],
    [400.0, 6.6],
    [450.0, 6.3],
    [500.0, 5.7],
    [550.0, 5.4],
    [600.0, 5.1],
    [700.0, 4.5],
    [800.0, 4.1],
    [900.0, 3.8],
    [1000.0, 3.5],
    [1200.0, 3.1],
    [1500.0, 2.7],
    [1800.0, 2.4],
    [2000.0, 2.3],
    [2500.0, 2.0],
    [3000.0, 2.0],
    [3200.0, 2.0],
    [3500.0, 2.0],
];
const CARRETERAS: [[f64; 2]; 21] = [
    [700.0, 8.0],
    [720.0, 7.9],
    [750.0, 7.8],
    [800.0, 7.5],
    [850.0, 7.2],
    [900.0, 7.0],
    [950.0, 6.7],
    [1000.0, 6.5],
    [1200.0, 5.7],
    [1500.0, 4.8],
    [1800.0, 4.2],
    [2000.0, 3.8],
    [2200.0, 3.6],
    [2500.0, 3.2],
    [2800.0, 3.0],
    [3000.0, 2.8],
    [3500.0, 2.5],
    [4000.0, 2.3],
    [4500.0, 2.1],
    [5000.0, 2.0],
    [7500.0, 2.0],
];

/// Peralte de un radio, interpolado en la tabla. `None` desde el radio que admite quedar con el bombeo, página 91:
/// 3.500 m en caminos y 7.500 m en carreteras.
pub fn peralte(red: Red, radio: f64) -> Option<f64> {
    let v: &[[f64; 2]] = match red {
        Red::Caminos => &CAMINOS,
        Red::Carreteras => &CARRETERAS,
    };
    if radio <= v[0][0] {
        return Some(v[0][1] / 100.0);
    }
    let i = v.iter().position(|q| radio < q[0])?;
    let (p, q) = (v[i - 1], v[i]);
    let e = p[1] + (radio - p[0]) / (q[0] - p[0]) * (q[1] - p[1]);
    // La figura se lee con un decimal.
    Some((e * 10.0).round() / 1000.0)
}

/// Pendiente del borde mientras la calzada gira, normal y máxima, tabla 3.1_22.
pub fn borde(velocidad: f64) -> [f64; 2] {
    match velocidad {
        v if v < 55.0 => [0.007, 0.015],
        v if v < 75.0 => [0.006, 0.013],
        v if v < 95.0 => [0.005, 0.009],
        _ => [0.0035, 0.008],
    }
}

impl Categoria {
    pub fn red(self) -> Red {
        if self == Self::Camino {
            Red::Caminos
        } else {
            Red::Carreteras
        }
    }
}

/// Fricción al frenar, tabla 3.1_10.
fn friccion(v: u32) -> Option<f64> {
    Some(match v {
        30 => 0.42,
        40 => 0.415,
        50 => 0.41,
        60 => 0.40,
        70 => 0.38,
        80 => 0.36,
        90 => 0.34,
        100 => 0.33,
        110 => 0.32,
        120 => 0.31,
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
        // Tabla 3.1_17.
        peralte_maximo: Some(if c == Categoria::Camino { 0.07 } else { 0.08 }),
        borde_maximo: Some(borde(v)[1]),
        // Página 96: desde 60 km/h.
        completo_minimo: (velocidad >= 60).then(|| (v / 3.6 * 10.0).ceil() / 10.0),
        // Página 93. El manual imprime (i + e) / √2; acá se usa √(i² + e²), que es la línea de máxima pendiente
        // y nunca da menos.
        linea_maxima: Some(if c == Categoria::Camino { 0.11 } else { 0.10 }),
        frenado: Some(d),
        friccion: friccion(velocidad),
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
    fn el_peralte_sale_de_la_tabla() {
        let camino = |r| peralte(Red::Caminos, r);
        assert_eq!((camino(50.0), camino(350.0)), (Some(0.07), Some(0.07)));
        assert_eq!(
            (camino(400.0), camino(425.0), camino(1000.0)),
            (Some(0.066), Some(0.065), Some(0.035))
        );
        assert_eq!((camino(3000.0), camino(3500.0)), (Some(0.02), None));
        let carretera = |r| peralte(Red::Carreteras, r);
        assert_eq!((carretera(250.0), carretera(1200.0)), (Some(0.08), Some(0.057)));
        assert_eq!((carretera(6000.0), carretera(7500.0)), (Some(0.02), None));
        // La distancia de frenado de la tabla es 2 segundos más V²/254f, redondeada.
        for v in [30, 40, 50, 60, 70, 80, 90, 100, 110, 120] {
            let f = f64::from(v);
            let d = f / 1.8 + f * f / (254.0 * friccion(v).unwrap());
            assert!((frenado(v).unwrap() - d).abs() < 1.5, "{v}: {d}");
        }
    }

    /// Las tres calzadas de la tabla difieren en 0,3 m por escalón, y el sobreancho crece con la curva y la velocidad.
    #[test]
    fn la_tabla_de_sobreanchos_no_tiene_errores_de_copia() {
        for (r, [a, b, c]) in SOBREANCHOS {
            for i in 0..a.len() {
                assert!(a[i] == 0.0 || (b[i] - a[i] - 0.3).abs() < 1e-9, "{r} {i}");
                assert!((c[i] - b[i] - 0.3).abs() < 1e-9, "{r} {i}");
            }
            assert!(
                [a, b, c]
                    .iter()
                    .all(|v| v.windows(2).all(|w| (0.0..0.11).contains(&(w[1] - w[0]))))
            );
        }
        for w in SOBREANCHOS.windows(2) {
            assert!(w[1].0 < w[0].0);
            assert!((0..3).all(|k| w[1].1[k].iter().zip(w[0].1[k]).all(|(p, q)| p >= q)));
        }
        assert_eq!(sobreancho(6.0, 50.0, 100.0), Some(2.9));
        // Entre dos filas, dos velocidades o dos calzadas, el mayor.
        assert_eq!(sobreancho(6.5, 55.0, 109.0), Some(3.0));
        assert_eq!(
            (sobreancho(7.0, 60.0, 250.0), sobreancho(7.3, 60.0, 250.0)),
            (Some(1.3), Some(1.0))
        );
        // Fuera de la tabla: lo último que da.
        assert_eq!(
            (sobreancho(6.0, 30.0, 40.0), sobreancho(6.0, 90.0, 100.0)),
            (Some(3.8), Some(3.0))
        );
        // Menos de 0,60 m no hace falta.
        assert_eq!(
            (sobreancho(7.2, 60.0, 400.0), sobreancho(7.2, 60.0, 500.0)),
            (Some(0.6), None)
        );
        assert_eq!(sobreancho(6.0, 60.0, 5000.0), None);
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

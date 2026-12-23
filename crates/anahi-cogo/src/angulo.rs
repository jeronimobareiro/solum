// SPDX-License-Identifier: GPL-3.0-or-later
//! Ángulos como se escriben: grados, minutos y segundos, grados decimales, gonios o radianes.

/// En qué se muestran los ángulos y cómo se lee un número suelto.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Angular {
    /// Grados, minutos y segundos.
    #[default]
    Sexagesimal,
    Decimal,
    /// 400 en la vuelta completa.
    Gonios,
    Radianes,
}

impl Angular {
    pub const TODOS: [(Self, &'static str); 4] = [
        (Self::Sexagesimal, "Grados y minutos"),
        (Self::Decimal, "Grados decimales"),
        (Self::Gonios, "Gradianes"),
        (Self::Radianes, "Radianes"),
    ];

    /// Escribe un ángulo dado en grados, con coma decimal.
    pub fn texto(self, grados: f64) -> String {
        let s = match self {
            Self::Sexagesimal => return sexagesimal(grados),
            Self::Decimal => format!("{grados:.5}°"),
            Self::Gonios => format!("{:.5} g", grados / 0.9),
            Self::Radianes => format!("{:.6} rad", grados.to_radians()),
        };
        s.replace('.', ",")
    }

    /// Lee un ángulo y lo da en grados. Con minutos, con el signo ° o con letras de rumbo siempre son grados.
    pub fn leer(self, s: &str) -> Option<f64> {
        let v = leer(s)?;
        let suelto = s.trim().parse::<f64>().is_ok() || s.trim().replace(',', ".").parse::<f64>().is_ok();
        Some(match self {
            Self::Gonios if suelto => v * 0.9,
            Self::Radianes if suelto => v.to_degrees(),
            _ => v,
        })
    }
}

fn sexagesimal(grados: f64) -> String {
    // Se redondea el total de segundos: así nunca queda 60″.
    let total = (grados.abs() * 3600.0).round();
    let signo = if grados < 0.0 && total > 0.0 { "−" } else { "" };
    let (g, resto) = ((total / 3600.0).floor(), total % 3600.0);
    format!("{signo}{g}° {:02}′ {:02}″", (resto / 60.0).floor(), resto % 60.0)
}

/// El acimut como rumbo de cuadrante: `N 36° 52′ 12″ E`.
pub fn rumbo(acimut: f64) -> String {
    let a = acimut.rem_euclid(360.0);
    let (ns, angulo, eo) = match a {
        a if a <= 90.0 => ("N", a, "E"),
        a if a <= 180.0 => ("S", 180.0 - a, "E"),
        a if a <= 270.0 => ("S", a - 180.0, "O"),
        a => ("N", 360.0 - a, "O"),
    };
    format!("{ns} {} {eo}", sexagesimal(angulo))
}

/// Lee grados como `45,5`, `45 30 20`, `45-30-20`, `45°30'20"` o, en rumbo, `N 45 30 E`.
pub fn leer(s: &str) -> Option<f64> {
    let s = s.trim().to_uppercase();
    let extremo = |c: Option<char>, letras: &[char]| c.filter(|c| letras.contains(c));
    let desde = extremo(s.chars().next(), &['N', 'S']);
    let hacia = extremo(s.chars().last(), &['E', 'O', 'W']);
    if desde.is_some() != hacia.is_some() {
        return None;
    }
    let medio = if desde.is_some() { s.get(1..s.len() - 1)? } else { &s };
    let (negativo, medio) = match medio.trim().strip_prefix(['-', '−']) {
        Some(r) => (true, r),
        None => (false, medio.trim()),
    };
    let partes: Vec<f64> = medio
        .split(|c: char| c.is_whitespace() || "°º'′’\"″”-:".contains(c))
        .filter(|p| !p.is_empty())
        .map(|p| {
            p.replace(',', ".")
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite() && *v >= 0.0)
        })
        .collect::<Option<_>>()?;
    let v = match partes[..] {
        [g] => g,
        [g, m] if m < 60.0 && g.fract() == 0.0 => g + m / 60.0,
        [g, m, s] if m < 60.0 && s < 60.0 && g.fract() == 0.0 && m.fract() == 0.0 => g + m / 60.0 + s / 3600.0,
        _ => return None,
    };
    match (desde, hacia) {
        (None, _) => Some(if negativo { -v } else { v }),
        _ if negativo || v > 90.0 => None,
        (Some('N'), Some('E')) => Some(v),
        (Some('N'), _) => Some((360.0 - v) % 360.0),
        (_, Some('E')) => Some(180.0 - v),
        _ => Some(180.0 + v),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn se_escriben_y_se_leen() {
        for (s, v) in [
            ("45,5", 45.5),
            ("45.5", 45.5),
            ("45 30", 45.5),
            ("45-30-36", 45.51),
            ("45°30'36\"", 45.51),
            ("45° 30′ 36″", 45.51),
            ("-12 30", -12.5),
            ("N 45 30 E", 45.5),
            ("n45°30'o", 314.5),
            ("S 45 30 W", 225.5),
            ("s 10 e", 170.0),
        ] {
            assert!((leer(s).unwrap_or(f64::NAN) - v).abs() < 1e-9, "{s}");
        }
        for s in [
            "", "N 45", "45 60", "45,5 30", "N 95 E", "hola", "1 2 3 4", "NE", "é", "nan",
        ] {
            assert_eq!(leer(s), None, "{s}");
        }
        assert_eq!(rumbo(36.869_897_645_844), "N 36° 52′ 12″ E");
        assert_eq!(rumbo(216.869_897_645_844), "S 36° 52′ 12″ O");
        assert_eq!(
            (rumbo(0.0), rumbo(270.0)),
            ("N 0° 00′ 00″ E".to_owned(), "S 90° 00′ 00″ O".to_owned())
        );
        assert_eq!(Angular::Sexagesimal.texto(59.999_999_9), "60° 00′ 00″");
        assert_eq!(Angular::Gonios.texto(90.0), "100,00000 g");
        assert_eq!(Angular::Radianes.texto(180.0), "3,141593 rad");
        assert_eq!(
            (Angular::Gonios.leer("100"), Angular::Gonios.leer("90°")),
            (Some(90.0), Some(90.0))
        );
    }
}

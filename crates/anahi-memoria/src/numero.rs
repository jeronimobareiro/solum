// SPDX-License-Identifier: GPL-3.0-or-later
//! Números como en la ventana de Solum: punto de miles, coma decimal y el signo menos tipográfico.

use crate::{Celda, Fecha};

/// `-1234.5` con 2 decimales es `−1.234,50`.
pub fn numero(v: f64, decimales: usize) -> String {
    let s = format!("{:.*}", decimales, v.abs());
    let (entero, fraccion) = s.split_once('.').unwrap_or((&s, ""));
    let mut r = String::new();
    // Un negativo que redondea a cero no lleva signo.
    if v < 0.0 && s.bytes().any(|b| (b'1'..=b'9').contains(&b)) {
        r.push('−');
    }
    for (i, c) in entero.chars().enumerate() {
        if i > 0 && (entero.len() - i).is_multiple_of(3) {
            r.push('.');
        }
        r.push(c);
    }
    if decimales > 0 {
        r.push(',');
        r.push_str(fraccion);
    }
    r
}

impl Celda {
    pub(crate) fn texto(&self) -> String {
        match self {
            Self::Texto(s) => s.clone(),
            Self::Numero(v, d) => numero(*v, *d),
        }
    }

    pub(crate) fn es_numero(&self) -> bool {
        matches!(self, Self::Numero(..))
    }
}

impl Fecha {
    pub(crate) fn texto(self) -> String {
        let signo = if self.desfase < 0 { '−' } else { '+' };
        let d = self.desfase.unsigned_abs();
        format!(
            "{:02}/{:02}/{} {:02}:{:02} (UTC{signo}{:02}:{:02})",
            self.dia,
            self.mes,
            self.anio,
            self.hora,
            self.minuto,
            d / 60,
            d % 60
        )
    }

    pub(crate) fn valida(self) -> bool {
        let bisiesto = self.anio.is_multiple_of(4) && (!self.anio.is_multiple_of(100) || self.anio.is_multiple_of(400));
        let dias = match self.mes {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 => 28 + u8::from(bisiesto),
            _ => 0,
        };
        (1..=dias).contains(&self.dia)
            && (1..=9999).contains(&self.anio)
            && self.hora < 24
            && self.minuto < 60
            && self.desfase.unsigned_abs() < 24 * 60
    }
}

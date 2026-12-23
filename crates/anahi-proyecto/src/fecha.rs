// SPDX-License-Identifier: GPL-3.0-or-later
//! Fecha y hora de ahora.

use anahi_memoria::Fecha;
use chrono::{Datelike as _, Local, Timelike as _, Utc};

/// `AAAA-MM-DD` y `HH:MM:SS`, en UTC.
pub fn ahora() -> [String; 2] {
    let a = Utc::now();
    ["%Y-%m-%d", "%H:%M:%S"].map(|f| a.format(f).to_string())
}

/// En la hora de la computadora.
#[allow(clippy::cast_possible_truncation)] // mes, día, hora y minuto entran en un byte
pub fn local() -> Fecha {
    let a = Local::now();
    Fecha {
        anio: u16::try_from(a.year()).unwrap_or(0),
        mes: a.month() as u8,
        dia: a.day() as u8,
        hora: a.hour() as u8,
        minuto: a.minute() as u8,
        desfase: i16::try_from(a.offset().local_minus_utc() / 60).unwrap_or(0),
    }
}

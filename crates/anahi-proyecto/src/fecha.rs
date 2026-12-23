// SPDX-License-Identifier: GPL-3.0-or-later
//! Fecha y hora UTC sin depender de otra biblioteca.

use std::time::{SystemTime, UNIX_EPOCH};

/// `AAAA-MM-DD` y `HH:MM:SS` de ahora, en UTC.
pub fn ahora() -> [String; 2] {
    let s = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    de_segundos(s)
}

/// Días a fecha civil: H. Hinnant, «chrono-Compatible Low-Level Date Algorithms».
fn de_segundos(s: u64) -> [String; 2] {
    let (dias, resto) = (s / 86_400 + 719_468, s % 86_400);
    let (era, dia) = (dias / 146_097, dias % 146_097);
    let anio = (dia - dia / 1460 + dia / 36_524 - dia / 146_096) / 365;
    let del_anio = dia - (365 * anio + anio / 4 - anio / 100);
    let m = (5 * del_anio + 2) / 153;
    let (d, m) = (del_anio - (153 * m + 2) / 5 + 1, if m < 10 { m + 3 } else { m - 9 });
    let anio = anio + era * 400 + u64::from(m <= 2);
    [
        format!("{anio:04}-{m:02}-{d:02}"),
        format!("{:02}:{:02}:{:02}", resto / 3600, resto / 60 % 60, resto % 60),
    ]
}

#[cfg(test)]
mod pruebas {
    use super::de_segundos;

    #[test]
    fn fechas_conocidas() {
        for (s, f) in [
            (0, ["1970-01-01", "00:00:00"]),
            (951_782_400, ["2000-02-29", "00:00:00"]),
            (1_798_066_799, ["2026-12-23", "22:59:59"]),
            (4_107_542_400, ["2100-03-01", "00:00:00"]),
        ] {
            assert_eq!(de_segundos(s), f, "{s}");
        }
    }
}

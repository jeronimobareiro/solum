// SPDX-License-Identifier: GPL-3.0-or-later
//! Números como se escriben en Paraguay: coma decimal y punto de miles.

/// Número con coma decimal y punto de miles.
pub fn num(v: f64, dec: usize) -> String {
    let s = format!("{:.*}", dec, v.abs());
    let (ent, frac) = s.split_once('.').unwrap_or((&s, ""));
    let mut r = String::new();
    if v < 0.0 && s.bytes().any(|b| (b'1'..=b'9').contains(&b)) {
        r.push('−');
    }
    for (i, ch) in ent.chars().enumerate() {
        if i > 0 && (ent.len() - i).is_multiple_of(3) {
            r.push('.');
        }
        r.push(ch);
    }
    if dec > 0 {
        r.push(',');
        r.push_str(frac);
    }
    r
}

/// Número sin ceros de más: `107,5`, `110`.
pub fn corto(v: f64) -> String {
    let n = num(v, 2);
    n.trim_end_matches('0').trim_end_matches(',').to_owned()
}

/// Diferencia con signo: `+0,85`, `−1,20`.
pub fn con_signo(v: f64, dec: usize) -> String {
    let n = num(v, dec);
    if v > 0.0 && n.bytes().any(|b| (b'1'..=b'9').contains(&b)) {
        format!("+{n}")
    } else {
        n
    }
}

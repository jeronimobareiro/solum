// SPDX-License-Identifier: GPL-3.0-or-later
//! Lo que pide el archivo STEP (ISO 10303-21): números, textos e identificadores.

use std::fmt::Write as _;

/// Un real lleva siempre punto: 3 se escribe «3.».
pub fn real(v: f64) -> String {
    // Sin el cero negativo, que se vería como «-0.».
    let mut s = format!("{}", if v == 0.0 || !v.is_finite() { 0.0 } else { v });
    if !s.contains('.') {
        s.push('.');
    }
    s
}

/// Entre apóstrofos. Lo que no es ASCII va en hexadecimal, como pide el formato.
pub fn texto(s: &str) -> String {
    let mut t = String::from("'");
    let mut raro = false;
    for c in s.chars() {
        let comun = (' '..='~').contains(&c);
        if comun == raro {
            t.push_str(if comun { "\\X0\\" } else { "\\X2\\" });
            raro = !comun;
        }
        match c {
            '\'' => t.push_str("''"),
            '\\' => t.push_str("\\\\"),
            c if comun => t.push(c),
            c => {
                for u in c.encode_utf16(&mut [0; 2]) {
                    let _ = write!(t, "{u:04X}");
                }
            }
        }
    }
    if raro {
        t.push_str("\\X0\\");
    }
    t.push('\'');
    t
}

pub fn puntos<const N: usize>(v: &[[f64; N]]) -> String {
    lista(v.iter().map(|p| lista(p.iter().map(|c| real(*c)))))
}

pub fn lista(v: impl Iterator<Item = String>) -> String {
    format!("({})", v.collect::<Vec<_>>().join(","))
}

/// El identificador global sale de lo que nombra: exportar dos veces lo mismo da los mismos, y así
/// el programa que recibe el modelo reconoce cada parte.
pub fn identificador(clave: &str) -> String {
    const LETRAS: &[u8; 64] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";
    // FNV-1a de 128 bits.
    let mut h: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    for b in clave.bytes() {
        h = (h ^ u128::from(b)).wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
    }
    // Con las marcas de un UUID hecho a partir de datos (versión 8).
    h = h & !(0xf << 76) & !(0x3 << 62) | (0x8 << 76) | (0x2 << 62);
    (0..22)
        .rev()
        .map(|i| char::from(LETRAS[(h >> (6 * i) & 63) as usize]))
        .collect()
}

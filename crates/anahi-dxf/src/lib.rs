// SPDX-License-Identifier: GPL-3.0-or-later
//! DXF de texto, el intercambio de Solum con los programas de CAD.
//!
//! [`escribir`] arma un dibujo por capas; [`obra`] lo llena con lo que Solum calcula;
//! [`leer`] entrega las líneas, caras, puntos y textos de un dibujo ajeno, y [`terreno`]
//! elige de ahí lo que sirve para una superficie.
//!
//! Especificación: «DXF Reference» de Autodesk, publicada en
//! <https://help.autodesk.com/cloudhelp/2024/ENU/AutoCAD-DXF/files/index.htm>.
//!
//! En el DXF, X es el este, Y el norte y Z la cota. Las coordenadas van absolutas, en metros.

pub mod escribir;
pub mod leer;
pub mod obra;
pub mod terreno;

/// Lugar en el sistema del proyecto, sin restarle ningún origen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Coordenada {
    pub norte: f64,
    pub este: f64,
    pub cota: f64,
}

impl Coordenada {
    pub fn nueva(norte: f64, este: f64, cota: f64) -> Self {
        Self { norte, este, cota }
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later
//! Archivos de Solum: puntos ya calculados de cualquier equipo y el proyecto `.slm`.
//!
//! [`texto`] lee CSV y TXT; [`landxml`], los puntos de un LandXML. Los dos entregan lo mismo.
//! [`slm`] guarda y abre el proyecto.

pub mod filtro;
pub mod landxml;
pub mod slm;
pub mod texto;

/// Punto tal como viene en el archivo, sin restarle ningún origen.
#[derive(Clone, Debug, PartialEq)]
pub struct PuntoLeido {
    /// Línea del archivo, desde 1; en LandXML, número de orden del punto.
    pub linea: usize,
    pub nombre: String,
    pub norte: f64,
    pub este: f64,
    pub cota: f64,
    pub codigo: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lectura {
    pub puntos: Vec<PuntoLeido>,
    /// Línea y motivo de cada fila que no se pudo leer. Nunca se saltea una sin decirlo.
    pub errores: Vec<(usize, String)>,
    /// Triángulos, si el archivo trae una superficie ya hecha.
    pub superficie: Option<Triangulos>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Triangulos {
    pub nombre: String,
    /// Tres lugares en la lista de puntos.
    pub caras: Vec<[usize; 3]>,
    /// Superficies del archivo que no se leyeron: se toma la primera.
    pub otras: usize,
}

/// Texto de un archivo en UTF-8, UTF-16 con marca o Windows-1252, que es lo que usan los equipos.
pub fn decodificar(datos: &[u8]) -> String {
    let utf16 = |leer: fn([u8; 2]) -> u16| {
        let unidades: Vec<u16> = datos[2..].chunks_exact(2).map(|c| leer([c[0], c[1]])).collect();
        String::from_utf16_lossy(&unidades)
    };
    match datos {
        [0xFF, 0xFE, ..] => utf16(u16::from_le_bytes),
        [0xFE, 0xFF, ..] => utf16(u16::from_be_bytes),
        _ => match std::str::from_utf8(datos) {
            Ok(s) => s.trim_start_matches('\u{feff}').to_owned(),
            // Las letras con tilde y la ñ coinciden en Windows-1252 y Latin-1.
            Err(_) => datos.iter().map(|b| char::from(*b)).collect(),
        },
    }
}

/// Nombre del formato si el archivo trae mediciones crudas y no coordenadas.
pub fn medicion_cruda(texto: &str) -> Option<&'static str> {
    let inicio = texto.trim_start();
    if inicio.starts_with("00NM") {
        Some("SDR")
    } else if inicio.starts_with("*11") || inicio.starts_with("11....") || inicio.starts_with("*41") {
        Some("GSI")
    } else if inicio.starts_with('<') && texto.contains("<JOBFile") {
        Some("JobXML")
    } else {
        None
    }
}

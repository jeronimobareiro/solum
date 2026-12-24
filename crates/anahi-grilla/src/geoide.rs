// SPDX-License-Identifier: GPL-3.0-or-later
//! Modelos de geoide: cuánto está el nivel del mar por encima del elipsoide que usa el GPS.
//!
//! Lee GTX de NOAA, ISG 1.0 a 2.0 del International Service for the Geoid y GeoTIFF en grados.

use std::io::Cursor;
use std::path::Path;

use sha2::{Digest as _, Sha256};

use crate::{Grilla, cantidad, es_tiff, geotiff};

/// EGM2008 de la NGA, de dominio público, cada 2,5 minutos: 15° a 32° sur y 50° a 66° oeste.
const EGM2008: &[u8] = include_bytes!("../datos/egm2008-paraguay.tif");
/// Más que esto no es la altura de un geoide: va de −107 m a 86 m.
const TOPE: f32 = 150.0;

pub struct Geoide {
    pub nombre: String,
    /// Huella del archivo, para saber con cuál se calculó.
    pub sha256: String,
    grilla: Grilla,
}

impl Geoide {
    pub fn egm2008() -> Result<Self, String> {
        Self::leer("EGM2008", EGM2008)
    }

    pub fn abrir(ruta: &Path) -> Result<Self, String> {
        let datos = std::fs::read(ruta).map_err(|e| format!("No pude leer {}: {e}", ruta.display()))?;
        let nombre = ruta.file_stem().unwrap_or_default().to_string_lossy();
        Self::leer(&nombre, &datos)
    }

    /// Reconoce el formato por el contenido.
    pub fn leer(nombre: &str, datos: &[u8]) -> Result<Self, String> {
        let inicio = &datos[..datos.len().min(1 << 16)];
        let grilla = if es_tiff(inicio) {
            geotiff::leer(Cursor::new(datos))?
        } else if inicio.windows(13).any(|v| v == b"begin_of_head") {
            isg(&String::from_utf8_lossy(datos))?
        } else {
            gtx(datos).ok_or("El archivo no es un modelo de geoide que Solum lea: GTX, ISG o GeoTIFF.")??
        };
        if !grilla.geografica {
            return Err("El modelo no está en latitud y longitud.".to_owned());
        }
        let mut hay = grilla.cotas.iter().filter(|z| z.is_finite()).peekable();
        if hay.peek().is_none() || hay.any(|z| z.abs() > TOPE) {
            return Err("El archivo trae valores que no son de un geoide: ¿será un modelo de elevación?".to_owned());
        }
        Ok(Self {
            nombre: nombre.to_owned(),
            sha256: Sha256::digest(datos).iter().map(|b| format!("{b:02x}")).collect(),
            grilla,
        })
    }

    /// Altura del geoide sobre el elipsoide, en metros. `None` afuera del modelo.
    pub fn ondulacion(&self, latitud: f64, longitud: f64) -> Option<f64> {
        let g = &self.grilla;
        let v = (g.origen[0] - latitud) / g.paso[0];
        // Los modelos cuentan la longitud de −180 a 180 o de 0 a 360.
        let u = (longitud - g.origen[1]).rem_euclid(360.0) / g.paso[1];
        // Uno mundial sigue después de su última columna con la primera.
        let vuelta = (g.columnas as f64 * g.paso[1] - 360.0).abs() < g.paso[1] / 2.0;
        // Un lugar justo en el borde no queda afuera por redondeo.
        let casilla = |t: f64, n: usize| -> Option<(usize, f64)> {
            let t = if (t - (n - 1) as f64).abs() < 1e-6 {
                (n - 1) as f64
            } else {
                t
            };
            let t = if t.abs() < 1e-6 { 0.0 } else { t };
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // recién acotado
            (0.0..=(n - 1) as f64).contains(&t).then(|| {
                let i = (t as usize).min(n - 2);
                (i, t - i as f64)
            })
        };
        let (i, v) = casilla(v, g.filas)?;
        // Un poco al oeste de la primera columna, la vuelta da casi 360.
        let largo = 360.0 / g.paso[1];
        let u = if (u - largo).abs() < 1e-6 { 0.0 } else { u };
        let (j, u) = casilla(u, g.columnas + usize::from(vuelta))?;
        let z = |i: usize, j: usize| g.cota(i, j % g.columnas);
        let (a, b, c, d) = (z(i, j)?, z(i, j + 1)?, z(i + 1, j)?, z(i + 1, j + 1)?);
        Some((1.0 - v) * ((1.0 - u) * a + u * b) + v * ((1.0 - u) * c + u * d))
    }
}

/// GTX: cuatro reales y dos enteros de encabezado y las alturas de sur a norte, todo en big-endian.
/// No tiene firma: se reconoce porque el tamaño coincide con lo que dice el encabezado.
fn gtx(datos: &[u8]) -> Option<Result<Grilla, String>> {
    let real = |k: usize| Some(f64::from_be_bytes(datos.get(k..k + 8)?.try_into().ok()?));
    let entero = |k: usize| usize::try_from(i32::from_be_bytes(datos.get(k..k + 4)?.try_into().ok()?)).ok();
    let (sur, oeste, dy, dx) = (real(0)?, real(8)?, real(16)?, real(24)?);
    let (filas, columnas) = (entero(32)?, entero(36)?);
    let valido = (-90.1..=90.1).contains(&sur) && oeste.abs() <= 360.0 && dy > 0.0 && dx > 0.0;
    if !valido || filas.checked_mul(columnas)?.checked_mul(4)?.checked_add(40)? != datos.len() {
        return None;
    }
    if let Err(e) = cantidad(columnas, filas) {
        return Some(Err(e));
    }
    let mut cotas = Vec::with_capacity(filas * columnas);
    for fila in datos[40..].chunks_exact(4 * columnas).rev() {
        cotas.extend(fila.as_chunks::<4>().0.iter().map(|b| {
            let z = f32::from_be_bytes(*b);
            if (z + 88.8888).abs() < 1e-4 { f32::NAN } else { z }
        }));
    }
    Some(Ok(Grilla {
        columnas,
        filas,
        origen: [sur + (filas - 1) as f64 * dy, oeste],
        paso: [dy, dx],
        cotas,
        geografica: true,
        epsg: None,
        metros: None,
        metros_cota: None,
    }))
}

/// Grados decimales, o grados, minutos y segundos como `-25°17'30"`.
fn angulo(s: &str) -> Option<f64> {
    if let Ok(v) = s.parse() {
        return Some(v);
    }
    let partes: Option<Vec<f64>> = s
        .trim_start_matches('-')
        .split(|c: char| !c.is_ascii_digit() && c != '.')
        .filter(|p| !p.is_empty())
        .map(|p| p.parse().ok())
        .collect();
    let [g, m, seg] = partes?[..] else { return None };
    let v = g + m / 60.0 + seg / 3600.0;
    Some(if s.starts_with('-') { -v } else { v })
}

/// ISG: encabezado de texto y las alturas de norte a sur, cada una en el centro de su celda.
fn isg(texto: &str) -> Result<Grilla, String> {
    let (cabeza, resto) = (texto
        .split_once("begin_of_head")
        .and_then(|(_, r)| r.split_once("end_of_head")))
    .ok_or("El encabezado del ISG está incompleto.")?;
    // La marca de cierre puede seguir con signos de relleno hasta el fin de la línea.
    let datos = resto.split_once('\n').map_or("", |(_, d)| d);
    let dato = |n: &str| -> Option<&str> {
        cabeza.lines().find_map(|l| {
            let (k, v) = l.split_once(['=', ':'])?;
            (k.split_whitespace().collect::<Vec<_>>().join(" ") == n).then_some(v.trim())
        })
    };
    let falta = |n: &str| format!("El encabezado del ISG no trae un valor válido en «{n}».");
    let en_grados = |n: &str| {
        dato(n)
            .and_then(angulo)
            .filter(|v| v.is_finite())
            .ok_or_else(|| falta(n))
    };
    let entero = |n: &str| dato(n).and_then(|v| v.parse::<usize>().ok()).ok_or_else(|| falta(n));
    if dato("data format").is_some_and(|f| f.eq_ignore_ascii_case("sparse")) {
        return Err("El ISG trae puntos sueltos y hace falta una grilla.".to_owned());
    }
    if dato("coord type").is_some_and(|f| f.eq_ignore_ascii_case("projected")) {
        return Err("El modelo no está en latitud y longitud.".to_owned());
    }
    let unidad = dato("data units").or(dato("units")).unwrap_or("meters");
    let metros = match unidad.to_lowercase().as_str() {
        "meters" | "metres" | "m" => 1.0,
        "feet" => 0.3048,
        u => return Err(format!("El ISG está en una unidad que Solum no conoce: «{u}».")),
    };
    let (filas, columnas) = (entero("nrows")?, entero("ncols")?);
    let n = cantidad(columnas, filas)?;
    let (dy, dx) = (en_grados("delta lat")?, en_grados("delta lon")?);
    let (norte, sur) = (en_grados("lat max")?, en_grados("lat min")?);
    let (oeste, este) = (en_grados("lon min")?, en_grados("lon max")?);
    if !(dy > 0.0 && dx > 0.0) {
        return Err("El lado de la celda tiene que ser mayor que cero.".to_owned());
    }
    // La norma da el borde de la grilla, pero hay archivos que dan el centro de las celdas de afuera.
    let medio = |rango: f64, d: f64, cuantos: usize| -> Result<f64, String> {
        let celdas = rango / d;
        if (celdas - cuantos as f64).abs() < 0.1 {
            Ok(d / 2.0)
        } else if (celdas - (cuantos - 1) as f64).abs() < 0.1 {
            Ok(0.0)
        } else {
            Err("Los límites del ISG no coinciden con su cantidad de filas y columnas.".to_owned())
        }
    };
    let origen = [
        norte - medio(norte - sur, dy, filas)?,
        oeste + medio(este - oeste, dx, columnas)?,
    ];
    let vacio: f64 = dato("nodata").and_then(|v| v.parse().ok()).unwrap_or(-9999.0);
    let mut cotas = Vec::with_capacity(n);
    for p in datos.split_ascii_whitespace() {
        let z: f64 = p
            .parse()
            .map_err(|_| format!("El ISG trae una altura que no es un número: «{p}»."))?;
        #[allow(clippy::cast_possible_truncation)]
        cotas.push(if z == vacio { f32::NAN } else { (z * metros) as f32 });
    }
    if cotas.len() != n {
        return Err(format!("El ISG dice tener {n} alturas y trae {}.", cotas.len()));
    }
    Ok(Grilla {
        columnas,
        filas,
        origen,
        paso: [dy, dx],
        cotas,
        geografica: true,
        epsg: None,
        metros: None,
        metros_cota: None,
    })
}

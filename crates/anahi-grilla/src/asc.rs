// SPDX-License-Identifier: GPL-3.0-or-later
//! ASCII de Esri: un encabezado de `nombre valor` y las cotas por filas, de norte a sur.

use std::collections::HashMap;

use crate::{Grilla, cantidad};

pub fn leer(texto: &str) -> Result<Grilla, String> {
    let mut palabras = texto.split_ascii_whitespace().peekable();
    let mut datos: HashMap<String, f64> = HashMap::new();
    while let Some(nombre) = palabras.next_if(|p| p.starts_with(|c: char| c.is_ascii_alphabetic())) {
        // Una cota puede ser «nan»: ahí ya terminó el encabezado.
        let valor = palabras.next().and_then(|v| v.parse().ok());
        let valor = valor.ok_or_else(|| format!("El encabezado de la grilla no trae un número en «{nombre}»."))?;
        datos.insert(nombre.to_lowercase(), valor);
        if nombre.eq_ignore_ascii_case("nodata_value") {
            break;
        }
    }
    let dato = |n: &str| datos.get(n).copied();
    let falta = |n: &str| dato(n).ok_or_else(|| format!("Al encabezado de la grilla le falta «{n}»."));
    let entero = |n: &str| -> Result<usize, String> {
        let v = falta(n)?;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // recién comprobado
        if v.fract() == 0.0 && (1.0..1e9).contains(&v) {
            Ok(v as usize)
        } else {
            Err(format!("«{n}» no es una cantidad válida: {v}."))
        }
    };
    let (columnas, filas) = (entero("ncols")?, entero("nrows")?);
    let n = cantidad(columnas, filas)?;
    let (dx, dy) = match dato("cellsize") {
        Some(c) => (c, c),
        None => (falta("dx")?, falta("dy")?),
    };
    if !(dx > 0.0 && dy > 0.0) {
        return Err("El lado de la celda tiene que ser mayor que cero.".to_owned());
    }
    let centro = |c: &str, esquina: &str, lado: f64| match dato(c) {
        Some(v) => Ok(v),
        None => falta(esquina).map(|v| v + lado / 2.0),
    };
    let este = centro("xllcenter", "xllcorner", dx)?;
    let sur = centro("yllcenter", "yllcorner", dy)?;
    let vacio = dato("nodata_value");
    let mut cotas = Vec::with_capacity(n);
    for p in palabras {
        let z: f64 = p
            .parse()
            .map_err(|_| format!("La cota {} de la grilla no es un número: «{p}».", cotas.len() + 1))?;
        #[allow(clippy::cast_possible_truncation)]
        cotas.push(if vacio == Some(z) { f32::NAN } else { z as f32 });
    }
    if cotas.len() != n {
        return Err(format!("La grilla dice tener {n} cotas y trae {}.", cotas.len()));
    }
    Ok(Grilla {
        columnas,
        filas,
        origen: [sur + (filas - 1) as f64 * dy, este],
        paso: [dy, dx],
        cotas,
        geografica: false,
        epsg: None,
        metros: None,
        metros_cota: None,
    })
}

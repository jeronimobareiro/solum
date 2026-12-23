// SPDX-License-Identifier: GPL-3.0-or-later
//! Lo que tiene que cumplir una memoria antes de dibujarla.

use crate::{Bloque, Celda, Dato, Imagen, Mapa, Memoria, Planta, Tabla};

/// Con más decimales un `f64` ya no dice nada y la columna no entra.
const DECIMALES: usize = 12;

pub fn revisar(m: &Memoria) -> Result<(), String> {
    for (que, valor) in [
        ("el título", &m.titulo),
        ("el nombre del proyecto", &m.proyecto),
        ("el sistema de coordenadas", &m.sistema),
        ("el programa que hizo el cálculo", &m.generador),
    ] {
        if valor.trim().is_empty() {
            return Err(format!("A la memoria le falta {que}."));
        }
    }
    if !m.fecha.valida() {
        return Err("La fecha de la memoria no existe en el calendario.".into());
    }
    if m.parametros.is_empty() {
        return Err("A la memoria le faltan los parámetros de cálculo.".into());
    }
    datos(&m.parametros, "los parámetros de cálculo")?;
    for f in &m.factores {
        for v in [f.esponjamiento, f.compactacion].into_iter().flatten() {
            if !(v.is_finite() && v > 0.0) {
                return Err(format!("Un factor de «{}» no es un número mayor que cero.", f.material));
            }
        }
    }
    for c in &m.capitulos {
        for b in &c.bloques {
            bloque(b).map_err(|e| format!("Capítulo «{}»: {e}", c.titulo))?;
        }
    }
    Ok(())
}

fn bloque(b: &Bloque) -> Result<(), String> {
    match b {
        Bloque::Subtitulo(_) | Bloque::Parrafo(_) | Bloque::Aviso(_) => Ok(()),
        Bloque::Datos(d) => datos(d, "los datos"),
        Bloque::Tabla(t) => tabla(t).map_err(|e| format!("en la tabla «{}» {e}", t.titulo)),
        Bloque::Planta(p) => planta(p).map_err(|e| format!("en la planta «{}» {e}", p.titulo)),
        Bloque::Imagen(i) => imagen(i).map_err(|e| format!("la imagen «{}» {e}", i.titulo)),
    }
}

fn celda(c: &Celda) -> bool {
    match c {
        Celda::Texto(_) => true,
        Celda::Numero(v, d) => v.is_finite() && *d <= DECIMALES,
    }
}

fn datos(d: &[Dato], donde: &str) -> Result<(), String> {
    match d.iter().find(|d| !celda(&d.valor)) {
        Some(d) => Err(format!("En {donde}, «{}» no tiene un número válido.", d.nombre)),
        None => Ok(()),
    }
}

fn tabla(t: &Tabla) -> Result<(), String> {
    if t.columnas.is_empty() {
        return Err("no hay columnas.".into());
    }
    for (i, f) in t.filas.iter().chain(&t.total).enumerate() {
        let fila = if i < t.filas.len() {
            format!("la fila {}", i + 1)
        } else {
            "el total".to_owned()
        };
        if f.len() != t.columnas.len() {
            return Err(format!("{fila} tiene {} celdas y van {}.", f.len(), t.columnas.len()));
        }
        if let Some(j) = f.iter().position(|c| !celda(c)) {
            return Err(format!("{fila} no tiene un número válido en «{}».", t.columnas[j]));
        }
    }
    Ok(())
}

fn planta(p: &Planta) -> Result<(), String> {
    let finito = |q: &[f64; 2]| q.iter().all(|v| v.is_finite());
    if p.mapa.is_none() && p.trazos.iter().all(|t| t.puntos.is_empty()) {
        return Err("no hay nada para dibujar.".into());
    }
    if let Some(i) = p.trazos.iter().position(|t| !t.puntos.iter().all(finito)) {
        return Err(format!("el trazo {} tiene una coordenada que no es un número.", i + 1));
    }
    if let Some(i) = p
        .rotulos
        .iter()
        .position(|r| !finito(&r.en) || !r.giro.is_finite() || !celda(&r.texto))
    {
        return Err(format!("el rótulo {} no es válido.", i + 1));
    }
    p.mapa.as_ref().map_or(Ok(()), mapa)
}

fn mapa(m: &Mapa) -> Result<(), String> {
    let positivo = |v: f64| v.is_finite() && v > 0.0;
    if !m.esquina.iter().all(|v| v.is_finite()) || !positivo(m.paso) || !positivo(m.tope) {
        return Err("el mapa necesita esquina, paso y tope válidos.".into());
    }
    if m.columnas == 0 || m.dz.is_empty() || !m.dz.len().is_multiple_of(m.columnas) {
        return Err("el mapa no tiene filas completas.".into());
    }
    if u32::try_from(m.dz.len()).map_or(true, |n| n > u32::MAX / 4) {
        return Err("el mapa tiene demasiadas celdas.".into());
    }
    if m.dz.iter().flatten().any(|v| !v.is_finite()) {
        return Err("el mapa tiene una diferencia que no es un número.".into());
    }
    Ok(())
}

fn imagen(i: &Imagen) -> Result<(), String> {
    let bytes = u64::from(i.ancho) * u64::from(i.alto) * 4;
    if bytes == 0 || bytes > u64::from(u32::MAX) || i.rgba.len() as u64 != bytes {
        return Err(format!(
            "trae {} bytes y para {} × {} van {bytes}.",
            i.rgba.len(),
            i.ancho,
            i.alto
        ));
    }
    Ok(())
}

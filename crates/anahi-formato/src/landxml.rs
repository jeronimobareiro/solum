// SPDX-License-Identifier: GPL-3.0-or-later
//! Puntos `CgPoint` de un LandXML: norte, este y cota, en ese orden.

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::{Lectura, PuntoLeido};

fn atributo(e: &BytesStart, nombre: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.local_name().as_ref() == nombre)
        .map(|a| {
            let crudo = a.value.to_string();
            quick_xml::escape::unescape(&crudo).map_or_else(|_| crudo.clone(), |s| s.into_owned())
        })
}

pub fn es_landxml(texto: &str) -> bool {
    texto.trim_start().starts_with('<') && texto.contains("<LandXML")
}

/// Lee los puntos. Rechaza un archivo en pies: Solum todavía no convierte unidades.
pub fn leer(texto: &str) -> Result<Lectura, String> {
    let mut xml = Reader::from_str(texto);
    let mut salida = Lectura::default();
    // Punto abierto: nombre, código y el texto juntado hasta su cierre.
    let mut abierto: Option<(String, String, String)> = None;
    let mut orden = 0;
    loop {
        match xml.read_event().map_err(|e| format!("El XML está dañado: {e}"))? {
            Event::Start(e) | Event::Empty(e) if e.local_name().as_ref() == "Imperial" => {
                return Err("El archivo está en pies y Solum trabaja en metros.".to_owned());
            }
            Event::Start(e) if e.local_name().as_ref() == "CgPoint" => {
                orden += 1;
                let nombre = atributo(&e, "name").unwrap_or_else(|| orden.to_string());
                let codigo = atributo(&e, "code")
                    .or_else(|| atributo(&e, "desc"))
                    .unwrap_or_default();
                abierto = Some((nombre, codigo, String::new()));
            }
            Event::Text(t) => {
                if let Some((_, _, s)) = &mut abierto {
                    s.push_str(&t);
                }
            }
            Event::End(e) if e.local_name().as_ref() == "CgPoint" => {
                let Some((nombre, codigo, s)) = abierto.take() else {
                    continue;
                };
                let v: Vec<Option<f64>> = s
                    .split_whitespace()
                    .map(|n| n.parse().ok().filter(|v: &f64| v.is_finite()))
                    .collect();
                match v[..] {
                    [Some(norte), Some(este), Some(cota)] => salida.puntos.push(PuntoLeido {
                        linea: orden,
                        nombre,
                        norte,
                        este,
                        cota,
                        codigo,
                    }),
                    [Some(_), Some(_)] => salida.errores.push((orden, format!("El punto {nombre} no tiene cota"))),
                    _ => salida
                        .errores
                        .push((orden, format!("Coordenadas ilegibles en el punto {nombre}"))),
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if orden == 0 {
        return Err("El LandXML no trae puntos (CgPoint).".to_owned());
    }
    Ok(salida)
}

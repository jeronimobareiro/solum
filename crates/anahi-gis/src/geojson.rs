// SPDX-License-Identifier: GPL-3.0-or-later
//! GeoJSON, según la RFC 7946: siempre en longitud y latitud WGS 84.

use anahi_coord::{Datum, Utm};
use serde_json::{Map, Value, json};

use crate::{Capa, Geometria, Lugar, Poligono, Rasgo, Sistema, Valor, abrir, anillo};

/// Con este dato se sabe de qué capa es cada dibujo, porque el formato no tiene capas.
const CAPA: &str = "capa";

pub fn es_geojson(texto: &str) -> bool {
    let comienzo: String = texto.chars().filter(|c| !c.is_whitespace()).take(2000).collect();
    comienzo.starts_with('{')
        && [
            "FeatureCollection",
            "Feature",
            "GeometryCollection",
            "Point",
            "MultiPoint",
        ]
        .iter()
        .chain(&["LineString", "MultiLineString", "Polygon", "MultiPolygon"])
        .any(|t| comienzo.contains(&format!("\"type\":\"{t}\"")))
}

fn lugar(v: &Value) -> Option<(Lugar, bool)> {
    let v = v.as_array()?;
    let n = |i: usize| v.get(i)?.as_f64().filter(|v| v.is_finite());
    Some(([n(0)?, n(1)?, n(2).unwrap_or(0.0)], n(2).is_some()))
}

fn lista<T>(v: &Value, f: impl FnMut(&Value) -> Option<T>) -> Option<Vec<T>> {
    v.as_array()?.iter().map(f).collect()
}

/// Los dibujos de una geometría: más de uno, si es una colección.
fn geometrias(v: &Value, con_cota: &mut bool, nivel: u8) -> Option<Vec<Geometria>> {
    if v.is_null() {
        return Some(vec![Geometria::Nada]);
    }
    let clase = v.get("type")?.as_str()?;
    if clase == "GeometryCollection" {
        // Anidadas sin fin llenarían la memoria.
        if nivel > 8 {
            return None;
        }
        let partes = lista(v.get("geometries")?, |g| geometrias(g, con_cota, nivel + 1))?;
        return Some(partes.into_iter().flatten().collect());
    }
    let c = v.get("coordinates")?;
    let mut uno = |v: &Value| {
        let (p, z) = lugar(v)?;
        *con_cota |= z;
        Some(p)
    };
    let mut linea = |v: &Value| lista(v, &mut uno);
    let poligono = |anillos: Vec<Vec<Lugar>>| {
        let mut anillos = anillos.into_iter().map(abrir);
        Some(Poligono {
            borde: anillos.next()?,
            huecos: anillos.collect(),
        })
    };
    Some(vec![match clase {
        "Point" => Geometria::Puntos(linea(&json!([c]))?),
        "MultiPoint" => Geometria::Puntos(linea(c)?),
        "LineString" => Geometria::Lineas(vec![linea(c)?]),
        "MultiLineString" => Geometria::Lineas(lista(c, linea)?),
        "Polygon" => Geometria::Poligonos(vec![poligono(lista(c, linea)?)?]),
        "MultiPolygon" => Geometria::Poligonos(lista(c, |p| poligono(lista(p, &mut linea)?))?),
        _ => return None,
    }])
}

/// La versión de 2008 dejaba decir el sistema, y hay programas que lo siguen escribiendo.
fn sistema(v: &Value) -> Sistema {
    let Some(crs) = v.get("crs").filter(|c| !c.is_null()) else {
        return Sistema::Geografico(Datum::Wgs84);
    };
    let nombre = (crs.pointer("/properties/name"))
        .and_then(Value::as_str)
        .unwrap_or("sin nombre");
    if nombre.ends_with("CRS84") {
        return Sistema::Geografico(Datum::Wgs84);
    }
    let codigo = nombre.rsplit(':').next().and_then(|c| c.parse::<u32>().ok());
    match codigo {
        Some(4326 | 4979) => Sistema::Geografico(Datum::Wgs84),
        Some(4674 | 4989) => Sistema::Geografico(Datum::Sirgas2000),
        Some(c) => Utm::desde_epsg(c).map_or_else(|_| Sistema::Otro(format!("EPSG {c}")), Sistema::Utm),
        None => Sistema::Otro(nombre.to_owned()),
    }
}

fn valor(v: &Value) -> Valor {
    match v {
        Value::Null => Valor::Nada,
        Value::String(s) if s.is_empty() => Valor::Nada,
        Value::String(s) => Valor::Texto(s.clone()),
        Value::Number(n) => n.as_f64().map_or(Valor::Nada, Valor::Numero),
        Value::Bool(b) => Valor::Texto(if *b { "sí" } else { "no" }.to_owned()),
        otro => Valor::Texto(otro.to_string()),
    }
}

/// Una capa por cada valor distinto de «capa» o «layer». Sin ese dato, una sola que se llama `nombre`.
pub fn leer(nombre: &str, texto: &str) -> Result<Vec<Capa>, String> {
    let v: Value = serde_json::from_str(texto.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("El GeoJSON está dañado: {e}"))?;
    let suelto;
    let dibujos: &[Value] = match v.get("type").and_then(Value::as_str) {
        Some("FeatureCollection") => (v.get("features").and_then(Value::as_array))
            .map(Vec::as_slice)
            .ok_or("El GeoJSON no trae su lista de dibujos.")?,
        Some("Feature") => std::slice::from_ref(&v),
        Some(_) => {
            suelto = json!({"geometry": v});
            std::slice::from_ref(&suelto)
        }
        None => return Err("El archivo no es un GeoJSON.".to_owned()),
    };
    let sistema = sistema(&v);
    let mut capas: Vec<Capa> = Vec::new();
    for (i, d) in dibujos.iter().enumerate() {
        let vacio = Map::new();
        let datos = d.get("properties").and_then(Value::as_object).unwrap_or(&vacio);
        let suya = [CAPA, "layer", "Layer"]
            .iter()
            .find_map(|c| datos.get(*c)?.as_str())
            .unwrap_or(nombre);
        let k = capas.iter().position(|c| c.nombre == suya).unwrap_or_else(|| {
            capas.push(Capa {
                nombre: suya.to_owned(),
                sistema: sistema.clone(),
                con_cota: false,
                campos: Vec::new(),
                rasgos: Vec::new(),
            });
            capas.len() - 1
        });
        let capa = &mut capas[k];
        let g = geometrias(d.get("geometry").unwrap_or(&Value::Null), &mut capa.con_cota, 0)
            .ok_or_else(|| format!("El dibujo {} del GeoJSON está dañado.", i + 1))?;
        let mut valores = vec![Valor::Nada; capa.campos.len()];
        for (n, v) in datos.iter().filter(|(n, _)| *n != CAPA) {
            match capa.campos.iter().position(|c| c == n) {
                Some(j) => valores[j] = valor(v),
                None => {
                    capa.campos.push(n.clone());
                    valores.push(valor(v));
                }
            }
        }
        capa.rasgos.extend(g.into_iter().map(|geometria| Rasgo {
            geometria,
            valores: valores.clone(),
        }));
    }
    for c in &mut capas {
        // Un campo que aparece más adelante les falta a los primeros.
        for r in &mut c.rasgos {
            r.valores.resize(c.campos.len(), Valor::Nada);
        }
    }
    Ok(capas)
}

/// Todas las capas en un solo archivo. Tienen que estar en longitud y latitud.
pub fn escribir(capas: &[Capa]) -> Result<Vec<u8>, String> {
    let mut dibujos = Vec::new();
    for c in capas {
        if !matches!(c.sistema, Sistema::Geografico(_)) {
            return Err("Un GeoJSON va en latitud y longitud.".to_owned());
        }
        // Una milmillonésima de grado es un décimo de milímetro.
        let lugar = |p: &Lugar| {
            let [x, y] = [p[0], p[1]].map(|v| (v * 1e9).round() / 1e9);
            if c.con_cota {
                json!([x, y, (p[2] * 1e4).round() / 1e4])
            } else {
                json!([x, y])
            }
        };
        let linea = |v: &Vec<Lugar>| Value::Array(v.iter().map(lugar).collect());
        // El borde contra el reloj y los huecos al revés.
        let poligono = |p: &Poligono| {
            let huecos = p.huecos.iter().map(|h| linea(&anillo(h, false)));
            Value::Array(std::iter::once(linea(&anillo(&p.borde, true))).chain(huecos).collect())
        };
        for r in &c.rasgos {
            let geometria = match &r.geometria {
                Geometria::Nada => Value::Null,
                Geometria::Puntos(v) if v.len() == 1 => json!({"type": "Point", "coordinates": lugar(&v[0])}),
                Geometria::Puntos(v) => json!({"type": "MultiPoint", "coordinates": linea(v)}),
                Geometria::Lineas(v) if v.len() == 1 => json!({"type": "LineString", "coordinates": linea(&v[0])}),
                Geometria::Lineas(v) => {
                    json!({"type": "MultiLineString", "coordinates": v.iter().map(linea).collect::<Vec<_>>()})
                }
                Geometria::Poligonos(v) if v.len() == 1 => {
                    json!({"type": "Polygon", "coordinates": poligono(&v[0])})
                }
                Geometria::Poligonos(v) => {
                    json!({"type": "MultiPolygon", "coordinates": v.iter().map(poligono).collect::<Vec<_>>()})
                }
            };
            let mut datos = Map::new();
            datos.insert(CAPA.to_owned(), c.nombre.clone().into());
            for (n, v) in c.campos.iter().zip(&r.valores) {
                let v = match v {
                    Valor::Nada => Value::Null,
                    Valor::Texto(s) => s.clone().into(),
                    Valor::Numero(v) if v.fract() == 0.0 && v.abs() < 1e15 => {
                        #[allow(clippy::cast_possible_truncation)] // es entero y entra
                        let v = *v as i64;
                        v.into()
                    }
                    Valor::Numero(v) => json!(v),
                };
                datos.insert(n.clone(), v);
            }
            dibujos.push(json!({"type": "Feature", "properties": datos, "geometry": geometria}));
        }
    }
    serde_json::to_vec(&json!({"type": "FeatureCollection", "features": dibujos})).map_err(|e| e.to_string())
}

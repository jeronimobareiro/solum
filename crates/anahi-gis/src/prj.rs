// SPDX-License-Identifier: GPL-3.0-or-later
//! El sistema de coordenadas de un SHP, que va en un archivo `.prj` aparte.

use anahi_coord::{Datum, Hemisferio, Utm};

use crate::Sistema;

/// Como lo escriben los programas que usan SHP.
pub fn escribir(s: &Sistema) -> Option<String> {
    let geografico = |d: Datum| {
        let [nombre, elipsoide] = match d {
            Datum::Wgs84 => ["WGS_1984", "\"WGS_1984\",6378137.0,298.257223563"],
            Datum::Sirgas2000 => ["SIRGAS_2000", "\"GRS_1980\",6378137.0,298.257222101"],
        };
        format!(
            "GEOGCS[\"GCS_{nombre}\",DATUM[\"D_{nombre}\",SPHEROID[{elipsoide}]],PRIMEM[\"Greenwich\",0.0],\
             UNIT[\"Degree\",0.0174532925199433]]"
        )
    };
    match s {
        Sistema::Geografico(d) => Some(geografico(*d)),
        Sistema::Utm(u) => {
            let datum = match u.datum() {
                Datum::Wgs84 => "WGS_1984",
                Datum::Sirgas2000 => "SIRGAS_2000",
            };
            let (letra, norte) = match u.hemisferio() {
                Hemisferio::Norte => ("N", "0.0"),
                Hemisferio::Sur => ("S", "10000000.0"),
            };
            Some(format!(
                "PROJCS[\"{datum}_UTM_Zone_{}{letra}\",{},PROJECTION[\"Transverse_Mercator\"],\
                 PARAMETER[\"False_Easting\",500000.0],PARAMETER[\"False_Northing\",{norte}],\
                 PARAMETER[\"Central_Meridian\",{:.1}],PARAMETER[\"Scale_Factor\",0.9996],\
                 PARAMETER[\"Latitude_Of_Origin\",0.0],UNIT[\"Meter\",1.0]]",
                u.zona(),
                geografico(u.datum()),
                u.meridiano_central()
            ))
        }
        _ => None,
    }
}

/// Una pieza del texto: su palabra y lo que lleva entre corchetes.
#[derive(Debug, Default)]
struct Nodo {
    palabra: String,
    hijos: Vec<Nodo>,
}

impl Nodo {
    fn hijo(&self, palabras: &[&str]) -> Option<&Self> {
        self.hijos.iter().find(|h| palabras.contains(&h.palabra.as_str()))
    }

    fn nombre(&self) -> &str {
        self.hijos.first().map_or("", |h| h.palabra.as_str())
    }

    fn numero(&self, i: usize) -> Option<f64> {
        self.hijos.get(i)?.palabra.parse().ok()
    }
}

/// Lee el texto anidado. Devuelve la primera pieza.
fn partir(texto: &str) -> Option<Nodo> {
    let mut pila = vec![Nodo::default()];
    let mut palabra = String::new();
    let mut comillas = false;
    let guardar = |pila: &mut Vec<Nodo>, palabra: &mut String| {
        let p = palabra.trim().to_owned();
        palabra.clear();
        if let Some(n) = pila.last_mut().filter(|_| !p.is_empty()) {
            n.hijos.push(Nodo {
                palabra: p,
                hijos: Vec::new(),
            });
        }
    };
    for c in texto.chars() {
        match c {
            '"' => comillas = !comillas,
            _ if comillas => palabra.push(c),
            '[' | '(' => {
                pila.push(Nodo {
                    palabra: palabra.trim().to_uppercase(),
                    hijos: Vec::new(),
                });
                palabra.clear();
            }
            ']' | ')' => {
                guardar(&mut pila, &mut palabra);
                let n = pila.pop()?;
                pila.last_mut()?.hijos.push(n);
            }
            ',' => guardar(&mut pila, &mut palabra),
            _ => palabra.push(c),
        }
    }
    pila.into_iter().next()?.hijos.into_iter().next()
}

fn datum(geografico: &Nodo) -> Option<Datum> {
    let d = geografico.hijo(&["DATUM", "GEODETICDATUM", "ENSEMBLE"])?.nombre();
    let d: String = d.to_uppercase().chars().filter(char::is_ascii_alphanumeric).collect();
    // «SIRGAS» solo, o el de 1995, es otro.
    let sirgas = [
        "SIRGAS2000",
        "DSIRGAS2000",
        "SISTEMADEREFERENCIAGEOCENTRICOPARALASAMERICAS2000",
        "SISTEMADEREFERENCIAGEOCENTRICOPARAAMERICADELSUR2000",
    ];
    if sirgas.contains(&d.as_str()) {
        Some(Datum::Sirgas2000)
    } else if ["WGS1984", "DWGS1984", "WGS84"].contains(&d.as_str()) || d.starts_with("WORLDGEODETICSYSTEM1984") {
        Some(Datum::Wgs84)
    } else {
        None
    }
}

/// Reconoce el sistema por sus números y no por su nombre, que cada programa escribe distinto.
pub fn leer(texto: &str) -> Sistema {
    let texto = texto.trim().trim_start_matches('\u{feff}');
    if texto.is_empty() {
        return Sistema::SinDefinir;
    }
    let Some(mut n) = partir(texto) else {
        return Sistema::Otro("ilegible".to_owned());
    };
    // Con alturas viene uno adentro del otro.
    if ["COMPD_CS", "COMPOUNDCRS"].contains(&n.palabra.as_str())
        && let Some(i) =
            (n.hijos.iter()).position(|h| ["PROJCS", "PROJCRS", "GEOGCS", "GEOGCRS"].contains(&h.palabra.as_str()))
    {
        n = n.hijos.swap_remove(i);
    }
    let otro = Sistema::Otro(n.nombre().to_owned());
    match n.palabra.as_str() {
        "GEOGCS" | "GEOGCRS" | "GEODCRS" => datum(&n).map_or(otro, Sistema::Geografico),
        "PROJCS" | "PROJCRS" => utm(&n).map_or(otro, Sistema::Utm),
        _ => otro,
    }
}

fn utm(n: &Nodo) -> Option<Utm> {
    let datum = datum(n.hijo(&["GEOGCS", "BASEGEOGCRS", "BASEGEODCRS"])?)?;
    // La versión 2 del formato mete la proyección en su propia pieza.
    let conversion = n.hijo(&["CONVERSION"]).unwrap_or(n);
    let metodo = conversion.hijo(&["PROJECTION", "METHOD"])?.nombre().to_uppercase();
    if metodo.replace(['_', ' '], "") != "TRANSVERSEMERCATOR" {
        return None;
    }
    let parametro = |nombres: &[&str]| {
        (conversion.hijos.iter())
            .filter(|h| h.palabra == "PARAMETER")
            .find(|h| nombres.contains(&h.nombre().to_lowercase().replace(' ', "_").as_str()))?
            .numero(1)
    };
    let es = |v: Option<f64>, b: f64| v.is_some_and(|v| (v - b).abs() < 1e-6);
    let metros = n.hijo(&["UNIT", "LENGTHUNIT"]).is_none_or(|u| es(u.numero(1), 1.0));
    let escala = parametro(&["scale_factor", "scale_factor_at_natural_origin"]);
    let este = parametro(&["false_easting"]);
    let origen = parametro(&["latitude_of_origin", "latitude_of_natural_origin"]);
    if !metros || !es(escala, 0.9996) || !es(este, 500_000.0) || !es(origen.or(Some(0.0)), 0.0) {
        return None;
    }
    let norte = parametro(&["false_northing"]);
    let hemisferio = if es(norte, 0.0) {
        Hemisferio::Norte
    } else if es(norte, 1.0e7) {
        Hemisferio::Sur
    } else {
        return None;
    };
    let meridiano = parametro(&["central_meridian", "longitude_of_natural_origin"]);
    (1..=60)
        .find(|z| es(meridiano, f64::from(*z) * 6.0 - 183.0))
        .and_then(|z| Utm::nuevo(datum, z, hemisferio).ok())
}

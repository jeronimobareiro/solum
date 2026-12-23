// SPDX-License-Identifier: GPL-3.0-or-later
//! Unidad de las coordenadas según el sistema que declara un LAS: claves GeoTIFF u OGC WKT.
//!
//! Importa porque hay nubes públicas en pies y en grados, y leídas como metros darían
//! volúmenes falsos sin que nada lo delate.

use las::crs::{GeoTiffCrs, GeoTiffData};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unidad {
    /// Cuántos metros mide la unidad: 1 para metros, 0,3048 para pies internacionales.
    Lineal(f64),
    Grados,
    SinDeclarar,
}

pub(crate) const METROS: Unidad = Unidad::Lineal(1.0);

/// Unidad de planta y de cota. Claves de OGC GeoTIFF 1.1, códigos de unidad de EPSG.
pub(crate) fn de_geotiff(g: &GeoTiffCrs) -> (Unidad, Unidad) {
    let clave = |id: u16| {
        g.entries.iter().find(|e| e.id == id).and_then(|e| match &e.data {
            GeoTiffData::U16(v) => Some(*v),
            _ => None,
        })
    };
    let lineal = |id: u16| match clave(id) {
        Some(9001) => METROS,
        Some(9002) => Unidad::Lineal(0.3048),
        Some(9003) => Unidad::Lineal(1200.0 / 3937.0),
        _ => Unidad::SinDeclarar,
    };
    // GTModelTypeGeoKey = 2: geográficas.
    let planta = match (clave(1024), lineal(3076), g.get_projected_crs_geo_key_value()) {
        (Some(2), _, _) => Unidad::Grados,
        // WGS 84 / UTM norte y sur, que por definición van en metros.
        (_, Unidad::SinDeclarar, Some(32601..=32660 | 32701..=32760)) => METROS,
        (_, u, _) => u,
    };
    (planta, lineal(4099))
}

/// Unidad de planta y de cota de un WKT: OGC 01-102, el que pide LAS 1.4, o el posterior
/// ISO 19162, que algunos programas escriben igual.
pub(crate) fn de_wkt(wkt: &str) -> (Unidad, Unidad) {
    let hay = |bloque: &str| wkt.contains(&format!("{bloque}["));
    let planta = match ["PROJCS", "PROJCRS"].into_iter().find(|b| hay(b)) {
        Some(b) => unidad_de(wkt, b),
        None if ["GEOGCS", "GEOGCRS", "GEODCRS"].into_iter().any(hay) => Unidad::Grados,
        None => Unidad::SinDeclarar,
    };
    let cota = ["VERT_CS", "VERTCRS"].into_iter().find(|b| hay(b));
    (planta, cota.map_or(Unidad::SinDeclarar, |b| unidad_de(wkt, b)))
}

/// Segundo valor del `UNIT` (o `LENGTHUNIT`, que termina igual) que cuelga directamente de `bloque`. Los de más adentro son de otra cosa:
/// el `GEOGCS` de un `PROJCS` trae su propio `UNIT` en grados.
fn unidad_de(wkt: &str, bloque: &str) -> Unidad {
    let Some(inicio) = wkt.find(&format!("{bloque}[")) else {
        return Unidad::SinDeclarar;
    };
    let resto = &wkt[inicio + bloque.len()..];
    let (mut nivel, mut comillas) = (0usize, false);
    for (i, c) in resto.char_indices() {
        match c {
            '"' => comillas = !comillas,
            _ if comillas => {}
            '[' => nivel += 1,
            ']' if nivel <= 1 => break,
            ']' => nivel -= 1,
            'U' if nivel == 1 && resto[i..].starts_with("UNIT[") => {
                let dentro = resto[i + 5..].split(']').next().unwrap_or_default();
                let factor = dentro.split(',').nth(1).and_then(|v| v.trim().parse::<f64>().ok());
                return match factor {
                    Some(f) if f.is_finite() && f > 0.0 => Unidad::Lineal(f),
                    _ => Unidad::SinDeclarar,
                };
            }
            _ => {}
        }
    }
    Unidad::SinDeclarar
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn wkt_toma_la_unidad_del_bloque_y_no_la_de_adentro() {
        let geo = r#"GEOGCS["WGS 84",DATUM["D",SPHEROID["S",6378137,298.25]],UNIT["degree",0.0174532925199433]]"#;
        let utm = format!(
            r#"PROJCS["UTM ] 21S",{geo},PROJECTION["TM"],PARAMETER["false_easting",500000],UNIT["metre",1],AXIS["E",EAST]]"#
        );
        assert_eq!(de_wkt(geo), (Unidad::Grados, Unidad::SinDeclarar));
        assert_eq!(de_wkt(&utm), (METROS, Unidad::SinDeclarar));
        let compuesto = format!(
            r#"COMPD_CS["x",{},VERT_CS["NAVD88",VERT_DATUM["N",2005],UNIT["foot",0.3048]]]"#,
            utm.replace(r#"UNIT["metre",1]"#, r#"UNIT["US survey foot",0.304800609601219]"#)
        );
        assert_eq!(
            de_wkt(&compuesto),
            (Unidad::Lineal(0.304800609601219), Unidad::Lineal(0.3048))
        );
        let iso = r#"PROJCRS["L93",BASEGEOGCRS["R",DATUM["D",ELLIPSOID["G",6378137,298.2,LENGTHUNIT["metre",1]]]],CS[Cartesian,2],AXIS["E",east],LENGTHUNIT["foot",0.3048,ID["EPSG",9002]]]"#;
        assert_eq!(de_wkt(iso), (Unidad::Lineal(0.3048), Unidad::SinDeclarar));
        assert_eq!(de_wkt("PROJCS[\"cortado"), (Unidad::SinDeclarar, Unidad::SinDeclarar));
        assert_eq!(de_wkt(""), (Unidad::SinDeclarar, Unidad::SinDeclarar));
    }
}

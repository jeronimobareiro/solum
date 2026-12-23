// SPDX-License-Identifier: GPL-3.0-or-later
//! Valores que se conocen sin otro programa, y datos que se tienen que rechazar.
#![allow(clippy::unwrap_used)]

use anahi_coord::{Datum, Geografica, Hemisferio, Plana, Utm, a_terreno, factor};

fn sur(zona: u8) -> Utm {
    Utm::nuevo(Datum::Sirgas2000, zona, Hemisferio::Sur).unwrap()
}

/// En el meridiano central el norte es 0,9996 por el arco de meridiano, que acá se integra.
#[test]
fn arco_de_meridiano() {
    let f = 1.0 / 298.257_222_101;
    let e2: f64 = f * (2.0 - f);
    let radio = |lat: f64| 6_378_137.0 * (1.0 - e2) / (1.0 - e2 * lat.sin().powi(2)).powf(1.5);
    let (lat, pasos) = (25.0_f64.to_radians(), 1_000_u32);
    let h = lat / f64::from(pasos);
    let arco: f64 = (0..pasos)
        .map(|i| {
            let x = f64::from(i) * h;
            h / 6.0 * (radio(x) + 4.0 * radio(x + h / 2.0) + radio(x + h))
        })
        .sum();
    let p = sur(21)
        .a_plana(Geografica {
            latitud: -25.0,
            longitud: -57.0,
        })
        .unwrap();
    assert!((p.este - 500_000.0).abs() < 1e-9);
    assert!((p.norte - (10_000_000.0 - 0.9996 * arco)).abs() < 1e-6);
}

/// En el meridiano central la escala es 0,9996. A 6.378 m de altura el terreno es 1/1.000 más largo.
#[test]
fn factor_en_el_meridiano_central() {
    let ecuador = Plana {
        norte: 10_000_000.0,
        este: 500_000.0,
    };
    // Radio medio en el ecuador: el semieje menor de GRS 80.
    let altura = 6_356_752.314 / 1_000.0;
    let f = factor(sur(21), ecuador, altura).unwrap();
    assert!((f.escala - 0.9996).abs() < 1e-12);
    assert!((f.altura - 1.0 / 1.001).abs() < 1e-12);
    let b = Plana {
        norte: 9_999_000.4,
        ..ecuador
    };
    // 999,6 m en la cuadrícula son 1.000 m en el elipsoide y 1.001 m a esa altura.
    assert!((a_terreno(sur(21), ecuador, b, altura).unwrap() - 1_001.0).abs() < 1e-5);
}

#[test]
fn codigos_epsg_y_nombres() {
    for (codigo, nombre) in [
        (32_721, "WGS 84 / UTM 21S"),
        (32_620, "WGS 84 / UTM 20N"),
        (31_981, "SIRGAS 2000 / UTM 21S"),
        (31_976, "SIRGAS 2000 / UTM 22N"),
        (6_210, "SIRGAS 2000 / UTM 23N"),
        (5_396, "SIRGAS 2000 / UTM 26S"),
    ] {
        let u = Utm::desde_epsg(codigo).unwrap();
        assert_eq!(u.nombre(), nombre);
        assert_eq!(u.epsg(), codigo);
    }
    assert!(Utm::desde_epsg(4_326).is_err());
    assert!(Utm::nuevo(Datum::Wgs84, 0, Hemisferio::Sur).is_err());
    assert!(Utm::nuevo(Datum::Wgs84, 61, Hemisferio::Sur).is_err());
    let e = Utm::nuevo(Datum::Sirgas2000, 40, Hemisferio::Norte).unwrap_err();
    assert_eq!(e, "No existe SIRGAS 2000 / UTM 40N: las zonas van de 11 a 24");
}

#[test]
fn mismo_sistema_no_mueve_el_punto() {
    let p = Plana {
        norte: 7_201_234.567,
        este: 451_234.567,
    };
    assert_eq!(sur(21).convertir(sur(21), p).unwrap(), p);
}

#[test]
fn datos_equivocados_dan_error() {
    let p = |norte, este| sur(21).a_geografica(Plana { norte, este });
    assert!(p(7_200_000.0, 450_000.0).is_ok());
    // Columnas cambiadas, coordenadas locales y valores que no son números.
    let e = p(450_000.0, 7_200_000.0).unwrap_err();
    assert!(e.contains("orden de las columnas"), "{e}");
    assert!(p(1_000.0, 1_000.0).is_err());
    assert!(p(f64::NAN, 450_000.0).is_err());
    assert!(p(7_200_000.0, f64::INFINITY).is_err());

    let g = |latitud, longitud| sur(21).a_plana(Geografica { latitud, longitud });
    assert!(g(-85.0, -57.0).is_err());
    assert!(g(-25.0, 57.0).is_err());
    assert!(g(-25.0, 303.0).is_err());
    assert!(g(f64::NAN, -57.0).is_err());
    assert!(g(-25.0, f64::NAN).is_err());

    let q = Plana {
        norte: 7_200_000.0,
        este: 450_000.0,
    };
    assert!(factor(sur(21), q, f64::NAN).is_err());
    assert!(factor(sur(21), q, 72_000.0).is_err());
}

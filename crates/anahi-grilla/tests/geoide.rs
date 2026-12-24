// SPDX-License-Identifier: GPL-3.0-or-later
//! Las alturas coinciden con las que da PROJ 9 (`vgridshift`) con los mismos modelos.
#![allow(clippy::unwrap_used)]

use std::path::Path;

use anahi_grilla::Geoide;

fn abrir(nombre: &str) -> Geoide {
    Geoide::abrir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/datos").join(nombre)).unwrap()
}

#[test]
fn coincide_con_proj() {
    let g = Geoide::egm2008().unwrap();
    for (lat, lon, n) in [
        (-25.2867, -57.6470, 16.113_731_060),
        (-27.3306, -55.8667, 11.131_638_676),
        (-22.0211, -60.6167, 20.154_302_960),
        (-24.05, -54.3, 3.104_343_462),
        (-24.05, 305.7, 3.104_343_462),
    ] {
        let m = g.ondulacion(lat, lon).unwrap();
        assert!((m - n).abs() < 1e-6, "{lat} {lon}: {m}");
    }
    // Los bordes son parte del modelo; afuera no se inventa.
    assert!(g.ondulacion(-15.0, -66.0).is_some() && g.ondulacion(-32.0, -50.0).is_some());
    assert!(g.ondulacion(-14.99, -60.0).is_none() && g.ondulacion(-20.0, -49.9).is_none());
    assert!(g.ondulacion(-20.0, -66.1).is_none());

    let g = abrir("egm96.gtx");
    assert_eq!(g.nombre, "egm96");
    for (lat, lon, n) in [
        (-25.2867, -57.6470, 16.033_040_932),
        (-27.3306, -55.8667, 10.654_649_081),
    ] {
        assert!((g.ondulacion(lat, lon).unwrap() - n).abs() < 1e-6);
    }
}

#[test]
fn isg_en_grados_minutos_y_segundos() {
    let g = abrir("ejemplo.isg");
    // El primer valor va en el centro de la primera celda, a 10' de cada borde.
    let d = |g: f64, m: f64| g + m / 60.0;
    assert!((g.ondulacion(41.0, 120.0).unwrap() - 30.1234).abs() < 1e-5);
    assert!((g.ondulacion(40.0, d(120.0, 20.0)).unwrap() - 62.8888).abs() < 1e-5);
    assert!((g.ondulacion(d(40.0, 50.0), d(120.0, 10.0)).unwrap() - 36.1728).abs() < 1e-4);
    // Con un vecino sin dato no hay altura.
    assert!(g.ondulacion(d(40.0, 10.0), d(121.0, 10.0)).is_none());
}

#[test]
fn rechaza_lo_que_no_es_un_geoide() {
    for n in ["f32-lzw3.tif", "foto.tif", "LEEME.md"] {
        let r = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/datos").join(n);
        assert!(Geoide::abrir(&r).is_err(), "{n}");
    }
    // Un GTX cortado tampoco.
    let r = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/datos/egm96.gtx");
    let b = std::fs::read(r).unwrap();
    assert!(Geoide::leer("x", &b[..b.len() - 4]).is_err());
}

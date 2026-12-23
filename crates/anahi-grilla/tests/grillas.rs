// SPDX-License-Identifier: GPL-3.0-or-later
//! Grillas escritas por GDAL (ver `datos/LEEME.md`) y archivos dañados.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use anahi_grilla::{Grilla, Zona, abrir};

fn datos(n: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/datos").join(n)
}

fn texto(nombre: &str, contenido: &[u8]) -> Result<Grilla, String> {
    let ruta = std::env::temp_dir().join(format!("grilla-{}-{nombre}", std::process::id()));
    std::fs::write(&ruta, contenido).unwrap();
    let g = abrir(&ruta);
    std::fs::remove_file(&ruta).unwrap();
    g
}

#[test]
fn lee_lo_que_escribe_gdal() {
    // Los valores y los lugares son los que da rasterio para los mismos archivos.
    for (n, epsg) in [
        ("f32-lzw3.tif", 32721),
        ("f64-tiles.tif", 31981),
        ("punto-be.tif", 32721),
    ] {
        let g = abrir(&datos(n)).unwrap();
        assert_eq!(
            (g.columnas, g.filas, g.epsg, g.metros),
            (70, 50, Some(epsg), Some(1.0)),
            "{n}"
        );
        assert_eq!(
            (g.lugar(0, 0), g.lugar(49, 69)),
            ([7_240_498.5, 435_001.0], [7_240_351.5, 435_139.0]),
            "{n}"
        );
        assert_eq!(g.cota(3, 5), None, "{n}");
        assert!((g.cota(49, 69).unwrap() - 117.462_144).abs() < 1e-5, "{n}");
        assert!((g.cota(17, 40).unwrap() - 113.418_198).abs() < 1e-5, "{n}");
    }
    let g = abrir(&datos("i16-geo.tif")).unwrap();
    assert!(g.geografica && g.epsg == Some(4326));
    assert_eq!(
        (g.cota(49, 69), g.cota(17, 40), g.cota(3, 5)),
        (Some(117.0), Some(113.0), None)
    );
    let [lat, lon] = g.lugar(49, 69);
    assert!((lat + 25.013_75).abs() < 1e-9 && (lon + 56.980_694_444_444_44).abs() < 1e-9);
}

#[test]
fn una_foto_no_es_un_terreno() {
    assert!(abrir(&datos("foto.tif")).unwrap_err().contains("bandas"));
}

#[test]
fn ascii_de_esri() {
    let cuerpo = "1 2 3\n4 -9999 6\n";
    let g = texto(
        "a.asc",
        format!("ncols 3\nnrows 2\nxllcorner 100\nyllcorner 50\ncellsize 10\nNODATA_value -9999\n{cuerpo}").as_bytes(),
    )
    .unwrap();
    assert_eq!((g.lugar(0, 0), g.lugar(1, 2)), ([65.0, 105.0], [55.0, 125.0]));
    assert_eq!((g.cota(0, 2), g.cota(1, 1), g.cota(1, 2)), (Some(3.0), None, Some(6.0)));
    // GDAL escribe lados distintos y esta biblioteca de centros, sin declarar huecos.
    let g = texto(
        "b.asc",
        b"NCOLS 2\nNROWS 2\nXLLCENTER 0\nYLLCENTER 0\nDX 2\nDY 3\n1 2\n3 4\n",
    )
    .unwrap();
    assert_eq!((g.lugar(0, 1), g.paso), ([3.0, 2.0], [3.0, 2.0]));
    for (malo, dice) in [
        (
            "ncols 3\nnrows 2\nxllcorner 0\nyllcorner 0\ncellsize 1\n1 2 3",
            "trae 3",
        ),
        ("ncols 3\nnrows 2\nxllcorner 0\nyllcorner 0\n1 2 3 4 5 6", "dx"),
        ("ncols 99999999\nnrows 99999999\ncellsize 1\n", "demasiado grande"),
        ("ncols -3\nnrows 2\n", "cantidad"),
        ("ncols 2\nnrows 2\nxllcorner 0\nyllcorner 0\ncellsize 1\n1 2 3 x", "«x»"),
        ("ncols\n", "ncols"),
    ] {
        let e = texto("c.asc", malo.as_bytes()).unwrap_err();
        assert!(e.contains(dice), "{e}");
    }
}

#[test]
fn error_al_saltear() {
    let g = abrir(&datos("f64-tiles.tif")).unwrap();
    assert_eq!(g.error(g.toda(), 1), 0.0);
    let (a, b) = (g.error(g.toda(), 2), g.error(g.toda(), 8));
    assert!(a > 0.0 && a < 0.1 && b > a && b < 1.5, "{a} {b}");
    let z = Zona {
        filas: [10, 20],
        columnas: [10, 13],
    };
    assert_eq!((Grilla::cuantos(z, 1), Grilla::cuantos(z, 4)), (44, 8));
}

/// Un archivo roto da un error y nunca un cuelgue ni una caída.
#[test]
fn archivos_danados() {
    let bueno = std::fs::read(datos("f64-tiles.tif")).unwrap();
    for k in (0..bueno.len()).step_by(997) {
        let _ = texto("corto.tif", &bueno[..k]);
    }
    for k in 0..600 {
        let mut b = bueno.clone();
        let i = if k < 400 { k } else { k * 7919 % b.len() };
        b[i] ^= 0xff;
        let _ = texto("roto.tif", &b);
    }
}

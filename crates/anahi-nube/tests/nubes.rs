// SPDX-License-Identifier: GPL-3.0-or-later
//! Nubes escritas por otras bibliotecas y archivos dañados (ver `datos/LEEME.md`).
#![allow(clippy::unwrap_used)]

use anahi_nube::{Ajuste, Aligerador, Formato, Nube, PuntoNube, Recuento, Unidad, nombre_clase};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

fn datos(nombre: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/datos").join(nombre)
}

fn todo(nube: &Nube, bloque: usize) -> (Vec<PuntoNube>, Recuento) {
    let mut v = Vec::new();
    let r = nube
        .recorrer(bloque, |p, _| {
            assert!(p.len() <= bloque);
            v.extend_from_slice(p);
            ControlFlow::Continue(())
        })
        .unwrap();
    assert!(r.completo);
    assert_eq!(r.leidos, nube.ficha().puntos);
    assert_eq!(r.entregados(), v.len() as u64);
    assert_eq!(r.leidos, r.entregados() + r.retirados + r.sin_coordenada);
    (v, r)
}

/// Archivo temporal que se borra solo.
struct Temporal(PathBuf);
impl Temporal {
    fn nuevo(nombre: &str, contenido: &[u8]) -> Self {
        let ruta = std::env::temp_dir().join(format!("anahi-nube-{}-{nombre}", std::process::id()));
        std::fs::write(&ruta, contenido).unwrap();
        Self(ruta)
    }
}
impl Drop for Temporal {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn cerca(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} no es {b}");
}

/// Punto `i` del plano inventado.
fn ladera(i: usize) -> PuntoNube {
    let (x, y) = ((i % 60) as f64 * 0.5, (i / 60) as f64 * 0.5);
    PuntoNube {
        este: 435000.25 + x,
        norte: 7240000.5 + y,
        cota: 100.0 + 0.05 * x - 0.03 * y,
        clase: if i.is_multiple_of(10) { 5 } else { 2 },
    }
}

fn comprobar_ladera(puntos: &[PuntoNube], indices: impl Iterator<Item = usize>) {
    let mut n = 0;
    for (p, i) in puntos.iter().zip(indices) {
        let q = ladera(i);
        // El archivo guarda al milímetro.
        for (a, b) in [(p.este, q.este), (p.norte, q.norte), (p.cota, q.cota)] {
            assert!((a - b).abs() <= 0.000_501, "punto {i}: {a} no es {b}");
        }
        assert_eq!(p.clase, q.clase, "punto {i}");
        n += 1;
    }
    assert_eq!(n, puntos.len());
}

/// Los valores esperados salen de leer los bytes de autzen.las a mano con la tabla de la norma.
#[test]
fn nube_real_conserva_coordenadas_y_clases() {
    let las = Nube::abrir(&datos("autzen.las")).unwrap();
    let laz = Nube::abrir(&datos("autzen.laz")).unwrap();
    assert_eq!((las.ficha().formato, laz.ficha().formato), (Formato::Las, Formato::Laz));
    // La nube está en pies y hay que saberlo antes de usarla.
    assert_eq!(las.ficha().unidad, Unidad::Lineal(0.3048));
    let (v, r) = todo(&las, 1000);
    assert_eq!(v.len(), 106);
    for (p, (e, n, c)) in [
        (v[0], (636083.3, 849398.65, 407.35)),
        (v[105], (637857.41, 853213.98, 424.87)),
    ] {
        cerca(p.este, e);
        cerca(p.norte, n);
        cerca(p.cota, c);
    }
    cerca(v.iter().map(|p| p.este).sum(), 67_552_801.77);
    cerca(v.iter().map(|p| p.norte).sum(), 90_238_172.03);
    cerca(v.iter().map(|p| p.cota).sum(), 46_114.44);
    assert_eq!((r.por_clase[1], r.por_clase[2]), (82, 24));
    assert_eq!(todo(&laz, 1000).0, v);
}

#[test]
fn laz_de_laszip_y_puntos_retirados() {
    let nube = Nube::abrir(&datos("ladera.laz")).unwrap();
    assert_eq!(nube.ficha().version, "1.4");
    let (v, r) = todo(&nube, 1_000_000);
    assert_eq!((r.retirados, r.por_clase[5], r.por_clase[2]), (1, 300, 2699));
    comprobar_ladera(&v, (0..3000).filter(|i| *i != 7));
    let (min, max) = r.limites.unwrap();
    cerca(min[0], 435000.25);
    cerca(max[1], 7240025.0);
    // El tamaño del bloque no cambia el resultado.
    for bloque in [1, 7, 2999, 3000] {
        assert_eq!(todo(&nube, bloque).0, v);
    }
}

#[test]
fn e57_con_clases_poses_y_rayos_sin_rebote() {
    let nube = Nube::abrir(&datos("escaneos.e57")).unwrap();
    let f = nube.ficha();
    assert_eq!((f.formato, f.escaneos, f.puntos), (Formato::E57, 2, 3004));
    assert!(f.trae_clases);
    assert_eq!(f.unidad, Unidad::Lineal(1.0));
    let (v, r) = todo(&nube, 1000);
    assert_eq!(r.sin_coordenada, 1);
    comprobar_ladera(&v[..3000], 0..3000);
    // Giro de 90° sobre z y traslado (1000, 2000, 50): (x, y, z) pasa a (1000 − y, 2000 + x, 50 + z).
    let esperados = [
        (1000.0, 2010.0, 50.0),
        (980.0, 2000.0, 50.0),
        (1000.0, 2000.0 + 5.0 * 0.75f64.sqrt(), 52.5),
    ];
    assert_eq!(v.len(), 3003);
    for (p, (e, n, c)) in v[3000..].iter().zip(esperados) {
        cerca(p.este, e);
        cerca(p.norte, n);
        cerca(p.cota, c);
        assert_eq!(p.clase, 0);
    }
}

#[test]
fn se_puede_cortar_y_muestra_avance() {
    for archivo in ["ladera.laz", "escaneos.e57"] {
        let nube = Nube::abrir(&datos(archivo)).unwrap();
        let mut avances = Vec::new();
        let r = nube
            .recorrer(1000, |_, a| {
                avances.push(a.leidos);
                if a.leidos >= 2000 {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            })
            .unwrap();
        assert!(!r.completo);
        assert_eq!(avances, [1000, 2000]);
    }
}

fn ajuste(celda: f64, error_max: Option<f64>) -> Ajuste {
    Ajuste {
        celda,
        error_max,
        clases: vec![2],
        tope: 1_000_000,
    }
}

#[test]
fn aligerar_deja_un_punto_de_suelo_por_celda() {
    let nube = Nube::abrir(&datos("ladera.laz")).unwrap();
    let (a, r) = nube
        .aligerar(&ajuste(5.0, None), |_| ControlFlow::Continue(()))
        .unwrap();
    assert_eq!((a.considerados, r.leidos), (2699, 3000));
    // 30 m de este dan 6 celdas de 5 m; los nortes van de 0,5 a 25,0 y el último cae en una sexta fila.
    assert_eq!(a.puntos.len(), 6 * 6);
    let (todos, _) = todo(&nube, 1000);
    assert!(a.puntos.iter().all(|p| p.clase == 2 && todos.contains(p)));
}

/// Comprueba el error por fuerza bruta: cada punto original contra los conservados de su celda.
#[test]
fn aligerar_respeta_el_error_maximo() {
    let puntos: Vec<PuntoNube> = (0..40_000)
        .map(|i| {
            let (x, y) = ((i % 200) as f64 * 0.1, (i / 200) as f64 * 0.1);
            PuntoNube {
                este: 435_000.0 + x,
                norte: 7_240_000.0 + y,
                // Lomas con un escalón de 3 m, como un talud.
                cota: (x * 0.7).sin() * 2.0 + if y > 11.05 { 3.0 } else { 0.0 } - 1.0,
                clase: 2,
            }
        })
        .collect();
    let celda = |p: &PuntoNube| ((p.este / 2.0).floor(), (p.norte / 2.0).floor());
    let mut cantidades = Vec::new();
    for maximo in [Some(0.05), Some(0.5), None] {
        let mut a = Aligerador::nuevo(&ajuste(2.0, maximo)).unwrap();
        for bloque in puntos.chunks(777) {
            a.agregar(bloque).unwrap();
        }
        let a = a.terminar();
        let peor = puntos
            .iter()
            .map(|p| {
                a.puntos
                    .iter()
                    .filter(|q| celda(q) == celda(p))
                    .map(|q| (q.cota - p.cota).abs())
                    .fold(f64::INFINITY, f64::min)
            })
            .fold(0.0, f64::max);
        assert!(peor <= a.error, "{peor} supera el error informado {}", a.error);
        match maximo {
            Some(m) => assert!(a.error <= m + 1e-9, "{} supera {m}", a.error),
            None => assert!(a.error > 3.0),
        }
        cantidades.push(a.puntos.len());
    }
    assert!(cantidades[0] > cantidades[1] && cantidades[1] > cantidades[2]);
    assert_eq!(cantidades[2], 100);
}

#[test]
fn ajustes_que_no_sirven() {
    for (celda, error) in [(0.0, None), (-1.0, None), (f64::NAN, None), (1.0, Some(0.0))] {
        assert!(Aligerador::nuevo(&ajuste(celda, error)).is_err());
    }
    let nube = Nube::abrir(&datos("ladera.laz")).unwrap();
    let mut a = ajuste(1.0, None);
    a.tope = 10;
    let e = nube.aligerar(&a, |_| ControlFlow::Continue(())).unwrap_err();
    assert!(e.contains("más de 10 puntos"), "{e}");
}

/// Abre y recorre un archivo; el error puede salir en cualquiera de los dos pasos.
fn leer(nombre: &str, contenido: &[u8]) -> Result<Recuento, String> {
    let t = Temporal::nuevo(nombre, contenido);
    Nube::abrir(&t.0)?.recorrer(1000, |_, _| ControlFlow::Continue(()))
}

#[test]
fn archivos_cortados_y_ajenos_dan_error_claro() {
    let las = std::fs::read(datos("autzen.las")).unwrap();
    let cortado = &las[..las.len() - 28 * 6];
    let e = leer("cortado.las", cortado).unwrap_err();
    assert_eq!(
        e,
        "La nube está cortada: dice tener 106 puntos y en el archivo hay 100."
    );

    let mut escala = las.clone();
    escala[131..139].copy_from_slice(&0f64.to_le_bytes());
    assert!(leer("escala.las", &escala).unwrap_err().contains("escala de este"));

    let mut vacia = las.clone();
    vacia[107..111].copy_from_slice(&0u32.to_le_bytes());
    assert!(leer("vacia.las", &vacia).unwrap_err().contains("ningún punto"));

    for nombre in ["autzen.laz", "ladera.laz", "escaneos.e57"] {
        let b = std::fs::read(datos(nombre)).unwrap();
        for parte in [10, b.len() / 2, b.len() - 100] {
            assert!(leer(nombre, &b[..parte]).is_err(), "{nombre} cortado en {parte}");
        }
    }
    // El registro de LASzip lista los componentes del punto; con el largo del primero cambiado
    // no coincide con el encabezado y el descompresor no tiene que llegar a usarse.
    let mut laz = std::fs::read(datos("autzen.laz")).unwrap();
    let registro = laz.windows(14).position(|v| v == b"laszip encoded").unwrap() + 52;
    let largo = registro + 34 + 2;
    assert_eq!(laz[largo..largo + 2], [20, 0]);
    laz[largo] = 24;
    assert!(leer("componentes.laz", &laz).unwrap_err().contains("LAZ"));

    for ajeno in [&b""[..], b"LAS", b"1,2,3,4\n5,6,7,8\n"] {
        assert!(leer("ajeno", ajeno).unwrap_err().contains("no es una nube"));
    }
    let e = Nube::abrir(Path::new("/no/existe.las")).unwrap_err();
    assert_eq!(e, "No se encontró el archivo.");
}

#[test]
fn nombres_de_clase() {
    assert_eq!(nombre_clase(2), "Suelo");
    assert_eq!(nombre_clase(40), "Reservada");
    assert_eq!(nombre_clase(200), "Propia del archivo");
}

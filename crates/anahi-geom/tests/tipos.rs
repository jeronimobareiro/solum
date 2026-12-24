// SPDX-License-Identifier: GPL-3.0-or-later
//! Líneas que siguen la superficie, muros y recortes de más.
#![allow(clippy::unwrap_used)]

use anahi_geom::{Punto, Tin, comparar, paralela};

fn relieve() -> Tin {
    let mut v = Vec::new();
    for i in 0..15 {
        for j in 0..15 {
            let (x, y) = (
                f64::from(i) * 7.0 + f64::from(j % 3),
                f64::from(j) * 7.0 + f64::from(i % 2),
            );
            v.push(Punto {
                x,
                y,
                z: 100.0 + (x / 9.0).sin() * 3.0 + (y / 13.0).cos() * 4.0,
            });
        }
    }
    let quiebre = vec![
        Punto {
            x: 3.0,
            y: 50.5,
            z: 104.0,
        },
        Punto {
            x: 90.0,
            y: 48.3,
            z: 99.0,
        },
    ];
    Tin::nuevo(&v, &[quiebre]).unwrap().0
}

#[test]
fn una_linea_apoyada_no_cambia_el_terreno() {
    let antes = relieve();
    let mut t = antes.clone();
    let duros = t.en_breakline().len();
    // La segunda sale del terreno y vuelve a entrar.
    t.apoyar(&[
        vec![[5.3, 8.1], [44.4, 90.2], [80.7, 12.6]],
        vec![[20.0, 20.0], [20.0, -50.0], [60.0, 20.0], [61.0, 70.0]],
    ])
    .unwrap();
    assert!(t.caras.len() > antes.caras.len() + 50 && t.en_breakline().len() > duros + 20);
    let c = comparar(&antes, &t);
    assert!(c.volumen.corte + c.volumen.relleno < 1e-6, "{:?}", c.volumen);
    assert!((antes.estadisticas().area_real - t.estadisticas().area_real).abs() < 1e-6);
    // La línea es un camino de lados: ninguno se puede voltear, y la breakline cruzada tampoco.
    assert!(
        t.volteo([44.4 - 1.0 * 39.1 / 82.1, 89.2])
            .is_none_or(|v| v.distancia > 0.1)
    );
    let cruza = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let (p, q) = ([3.0, 50.5], [90.0, 48.3]);
    for c in &t.caras {
        for k in 0..3 {
            let [a, b] = [c[k], c[(k + 1) % 3]].map(|i| [t.vertices[i].x, t.vertices[i].y]);
            let (s1, s2) = (cruza(p, q, a) / 87.0, cruza(p, q, b) / 87.0);
            let (s3, s4) = (cruza(a, b, p), cruza(a, b, q));
            assert!(
                !(s1 * s2 < 0.0 && s1.abs().min(s2.abs()) > 1e-6 && s3 * s4 < 0.0),
                "{a:?} {b:?}"
            );
        }
    }
}

#[test]
fn un_muro_deja_un_escalon() {
    let v: Vec<Punto> = [
        [0.0, 0.0, 10.0],
        [40.0, 0.0, 10.0],
        [0.0, 20.0, 13.0],
        [40.0, 20.0, 13.0],
    ]
    .map(|[x, y, z]| Punto { x, y, z })
    .to_vec();
    let pie: Vec<Punto> = [0.0, 25.0, 40.0].map(|x| Punto { x, y: 10.0, z: 10.0 }).to_vec();
    let arriba = paralela(&pie, 0.01, 3.0);
    assert!(arriba.iter().all(|p| (p.y - 10.01).abs() < 1e-12 && p.z == 13.0));
    let t = Tin::nuevo(&v, &[pie, arriba]).unwrap().0;
    assert_eq!((t.cota(20.0, 9.9), t.cota(20.0, 10.2)), (Some(10.0), Some(13.0)));
    // En una esquina la paralela queda a la misma distancia de los dos lados.
    let l = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]].map(|[x, y]| Punto { x, y, z: 0.0 });
    let q = paralela(&l, 0.5, 0.0)[1];
    assert!((q.x - 9.5).abs() < 1e-12 && (q.y - 0.5).abs() < 1e-12);
}

#[test]
fn recortada_deja_lo_que_esta_en_las_dos_zonas() {
    let mut t = relieve();
    let cuadrado = |a: f64, b: f64| vec![[a, a], [b, a], [b, b], [a, b]];
    t.recortar(vec![cuadrado(10.0, 60.0)], Vec::new()).unwrap();
    let v = t
        .recortada(vec![cuadrado(40.0, 90.0)], vec![cuadrado(45.0, 50.0)])
        .unwrap();
    assert!((v.estadisticas().area - (400.0 - 25.0)).abs() < 1e-6);
    assert!((t.estadisticas().area - 2500.0).abs() < 1e-6);
}

// SPDX-License-Identifier: GPL-3.0-or-later
#![allow(clippy::unwrap_used)]
use anahi_geom::{Punto, Suelo, Tin, comparar};

/// Grilla irregular sobre `z`, corrida según `semilla` para que los triángulos no coincidan.
fn terreno(desde: f64, hasta: f64, n: u32, semilla: u64, z: impl Fn(f64, f64) -> f64) -> Tin {
    let mut e = semilla;
    let mut azar = || {
        e = e
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (e >> 40) as f64 / f64::from(1_u32 << 24) - 0.5
    };
    let paso = (hasta - desde) / f64::from(n);
    let mut v = Vec::new();
    for j in 0..=n {
        for i in 0..=n {
            let mut eje = |k: u32| {
                let corre = if k == 0 || k == n { 0.0 } else { 0.7 * azar() };
                desde + (f64::from(k) + corre) * paso
            };
            let (x, y) = (eje(i), eje(j));
            v.push(Punto { x, y, z: z(x, y) });
        }
    }
    Tin::nuevo(&v, &[]).unwrap().0
}

fn cerca(a: f64, b: f64, tolerancia: f64) {
    assert!((a - b).abs() <= tolerancia, "{a} frente a {b}");
}

#[test]
fn casos_con_solucion_exacta() {
    let plano = |x: f64, y: f64| 10.0 + 0.1 * x - 0.05 * y;
    let antes = terreno(0.0, 100.0, 23, 1, plano);
    // Medio metro más arriba en todo lo común, que es un cuadrado de 50 × 50.
    let c = comparar(&antes, &terreno(50.0, 150.0, 17, 2, |x, y| plano(x, y) + 0.5));
    cerca(c.area, 2500.0, 1e-7);
    cerca(c.volumen.relleno, 1250.0, 1e-7);
    cerca(c.volumen.corte, 0.0, 1e-9);
    // Planos que se cruzan en x = 40: dos cuñas.
    let c = comparar(
        &antes,
        &terreno(0.0, 100.0, 31, 3, |x, y| plano(x, y) + 0.02 * (x - 40.0)),
    );
    cerca(c.volumen.corte, 0.02 * 40.0 * 40.0 / 2.0 * 100.0, 1e-7);
    cerca(c.volumen.relleno, 0.02 * 60.0 * 60.0 / 2.0 * 100.0, 1e-7);
    cerca(c.alturas[0], 0.8, 1e-9);
    cerca(c.alturas[1], 1.2, 1e-9);
    // Contra sí mismo no se movió nada.
    let c = comparar(&antes, &antes);
    cerca(c.area, 10_000.0, 1e-6);
    cerca(c.volumen.corte + c.volumen.relleno, 0.0, 1e-9);
    assert!(c.piezas.iter().all(|(_, s)| *s == Suelo::Natural));
    // Sin nada en común.
    assert_eq!(comparar(&antes, &terreno(200.0, 300.0, 5, 4, plano)).area, 0.0);
}

#[test]
fn intercambiar_los_terrenos_intercambia_corte_y_relleno() {
    let a = terreno(0.0, 100.0, 20, 5, |x, y| 3.0 * (x / 17.0).sin() + (y / 11.0).cos());
    let b = terreno(-10.0, 90.0, 27, 6, |x, y| 2.0 * (y / 13.0).sin() + 0.02 * x);
    let (ida, vuelta) = (comparar(&a, &b), comparar(&b, &a));
    assert!(ida.volumen.corte > 100.0 && ida.volumen.relleno > 100.0);
    cerca(ida.volumen.corte, vuelta.volumen.relleno, 1e-7);
    cerca(ida.volumen.relleno, vuelta.volumen.corte, 1e-7);
    cerca(ida.area, 8100.0, 1e-6);
    // Contra la suma de cotas en una grilla fina, que no usa los triángulos cortados.
    let (mut corte, mut relleno) = (0.0, 0.0);
    for j in 0..900 {
        for i in 0..900 {
            let (x, y) = (f64::from(i) * 0.1 + 0.05, f64::from(j) * 0.1 + 0.05);
            let dz = b.cota(x, y).unwrap() - a.cota(x, y).unwrap();
            *(if dz < 0.0 { &mut corte } else { &mut relleno }) += dz.abs() * 0.01;
        }
    }
    cerca(ida.volumen.corte, corte, 2e-3 * corte);
    cerca(ida.volumen.relleno, relleno, 2e-3 * relleno);
}

/// Grilla de 6 × 5 con todas las diagonales para el mismo lado, distinta de la que haría Delaunay,
/// y un entrante sin triángulos.
#[test]
fn respeta_los_triangulos_que_vinieron_hechos() {
    let en = |i: usize, j: usize| Punto {
        x: i as f64 * 10.0 + if j.is_multiple_of(2) { 3.0 } else { 0.0 },
        y: j as f64 * 7.0,
        z: ((i * 7 + j * 5) % 4) as f64,
    };
    let puntos: Vec<Punto> = (0..30).map(|k| en(k % 6, k / 6)).collect();
    let mut caras = Vec::new();
    for j in 0..4 {
        for i in (0..5).filter(|i| (*i, j) != (4, 1)) {
            let k = j * 6 + i;
            caras.push([k, k + 1, k + 7]);
            caras.push([k, k + 7, k + 6]);
        }
    }
    let lugares: Vec<[[f64; 2]; 3]> = caras.iter().map(|c| c.map(|i| [puntos[i].x, puntos[i].y])).collect();
    let mut t = Tin::nuevo(&puntos, &[]).unwrap().0;
    t.respetar(&lugares).unwrap();
    let orden = |v: &[[usize; 3]]| {
        let mut v: Vec<[usize; 3]> = v
            .iter()
            .map(|c| {
                let mut c = *c;
                c.sort_unstable();
                c
            })
            .collect();
        v.sort_unstable();
        v
    };
    assert_eq!(orden(&t.caras), orden(&caras));
    assert!(t.cota(46.0, 10.5).is_none() && t.cota(36.0, 10.5).is_some());
    // Sin un punto de adentro, el hueco se cierra y el entrante sigue afuera.
    let area = t.estadisticas().area;
    let menos: Vec<Punto> = (0..30).filter(|k| *k != 14).map(|k| puntos[k]).collect();
    let mut u = Tin::nuevo(&menos, &[]).unwrap().0;
    u.respetar(&lugares).unwrap();
    cerca(u.estadisticas().area, area, 1e-9);
    assert_eq!(u.caras.len(), t.caras.len() - 2);
}

// SPDX-License-Identifier: GPL-3.0-or-later
#![allow(clippy::unwrap_used)]

use anahi_geom::{Cortador, Explanacion, Plataforma, Punto, Tin, explanar};

fn terreno(z: impl Fn(f64, f64) -> f64) -> Tin {
    let mut v = Vec::new();
    for i in 0..21 {
        for j in 0..21 {
            // Corridos, para que los lados no caigan sobre el corte.
            let x = f64::from(i) * 5.0 + f64::from((i * 7 + j * 3) % 5) * 0.3;
            let y = f64::from(j) * 5.0 + f64::from((i * 5 + j * 11) % 7) * 0.2;
            v.push(Punto { x, y, z: z(x, y) });
        }
    }
    Tin::nuevo(&v, &[]).unwrap().0
}

#[test]
fn sobre_un_plano_es_una_recta() {
    let t = terreno(|x, y| 100.0 + 0.1 * x - 0.05 * y);
    let c = Cortador::nuevo(&t, &Explanacion::default());
    let v = c.cortar([10.0, 20.0], [70.0, 65.0]);
    assert_eq!(v.len(), 1);
    assert!((v[0][0][0]).abs() < 1e-9 && (v[0].last().unwrap()[0] - 75.0).abs() < 1e-9);
    for [d, z, f] in &v[0] {
        assert!((z - (100.0 + 1.0 - 1.0 + d * (0.1 * 0.8 - 0.05 * 0.6))).abs() < 1e-9);
        assert_eq!(z, f);
    }
    assert!(v[0].windows(2).all(|w| w[1][0] > w[0][0]));
}

#[test]
fn coincide_con_la_superficie_y_con_el_diseno() {
    let t = terreno(|x, y| 100.0 + 2.0 * (x / 17.0).sin() + 1.5 * (y / 11.0).cos());
    let f = Plataforma {
        vertices: Plataforma::rectangulo([50.0, 50.0], 30.0, 20.0),
        cota: 100.5,
        talud_corte: 1.0,
        talud_relleno: 1.5,
        ..Plataforma::default()
    };
    let e = explanar(&t, &[f]).unwrap();
    let c = Cortador::nuevo(&t, &e);
    for (a, b) in [
        ([12.0, 9.0], [88.0, 93.0]),
        ([50.0, 5.0], [50.0, 95.0]),
        ([20.0, 50.0], [80.0, 50.0]),
    ] {
        let v = c.cortar(a, b);
        assert_eq!(v.len(), 1, "{a:?}");
        let largo = (b[0] - a[0] as f64).hypot(b[1] - a[1]);
        for w in v[0].windows(2) {
            // En los vértices y también en el medio: entre dos vértices no hay nada escondido.
            for k in [0.0, 0.5] {
                let q: Vec<f64> = (0..3).map(|i| w[0][i] + k * (w[1][i] - w[0][i])).collect();
                let [x, y] = [0, 1].map(|i| a[i] + (b[i] - a[i]) * q[0] / largo);
                let z = t.cota(x, y).unwrap();
                let fin = z + e.en(x, y).map_or(0.0, |(_, d)| d);
                assert!((q[1] - z).abs() < 1e-7 && (q[2] - fin).abs() < 1e-7, "{x} {y}");
            }
        }
    }
}

#[test]
fn un_hueco_lo_interrumpe() {
    let mut t = terreno(|_, _| 10.0);
    t.recortar(
        Vec::new(),
        vec![vec![[40.0, 40.0], [60.0, 40.0], [60.0, 60.0], [40.0, 60.0]]],
    )
    .unwrap();
    let c = Cortador::nuevo(&t, &Explanacion::default());
    let v = c.cortar([20.0, 50.0], [80.0, 50.0]);
    assert_eq!(v.len(), 2);
    assert!((v[0].last().unwrap()[0] - 20.0).abs() < 1e-6);
    assert!((v[1][0][0] - 40.0).abs() < 1e-6);
    assert!(c.cortar([200.0, 0.0], [300.0, 0.0]).is_empty());
}

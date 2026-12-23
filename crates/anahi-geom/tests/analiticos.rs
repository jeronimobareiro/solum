// SPDX-License-Identifier: GPL-3.0-or-later
//! Casos con valor de referencia calculado aparte (propuesta, «Casos analíticos de volumen»).
#![allow(clippy::unwrap_used)]

use anahi_geom::{Plataforma, Punto, Tin};

fn base() -> Plataforma {
    Plataforma {
        centro: [0.0, 0.0],
        largo: 40.0,
        ancho: 25.0,
        cota: 0.0,
        talud_corte: 1.5,
        talud_relleno: 1.5,
    }
}

fn cerca(a: f64, b: f64, rel: f64) {
    assert!((a - b).abs() <= rel * b.abs(), "{a} frente a {b}");
}

/// Plano inclinado como TIN de puntos dispersos.
fn plano(gx: f64, gy: f64, z0: f64) -> Tin {
    let mut p = Vec::new();
    for i in 0..=20 {
        for j in 0..=20 {
            let (x, y) = (
                f64::from(i) * 8.0 - 80.0 + f64::from((i * 7 + j * 3) % 5) * 0.3,
                f64::from(j) * 8.0 - 80.0,
            );
            p.push(Punto {
                x,
                y,
                z: z0 + gx * x + gy * y,
            });
        }
    }
    Tin::nuevo(&p, &[]).unwrap().0
}

#[test]
fn excavacion_en_terreno_plano() {
    let t = plano(0.0, 0.0, 5.0);
    let v = base().volumen(|x, y| t.cota(x, y), 20.0, 0.25);
    cerca(v.corte, 7812.5, 1e-4);
    assert_eq!((v.relleno, v.celdas_sin_terreno), (0.0, 0));
}

#[test]
fn excavacion_en_terreno_inclinado() {
    let t = plano(0.05, 0.02, 5.0);
    let v = base().volumen(|x, y| t.cota(x, y), 20.0, 0.25);
    cerca(v.corte, 7996.4835, 1e-4);
}

#[test]
fn media_ladera_con_dos_taludes() {
    let t = plano(0.1, 0.0, 0.0);
    let p = Plataforma {
        talud_corte: 1.0,
        ..base()
    };
    let v = p.volumen(|x, y| t.cota(x, y), 20.0, 0.25);
    cerca(v.corte, 588.4774, 5e-4);
    cerca(v.relleno, 643.5986, 5e-4);
}

#[test]
fn pie_de_talud_en_terreno_plano() {
    let t = plano(0.0, 0.0, 5.0);
    for s in base().taludes(|x, y| t.cota(x, y), 1.0) {
        let pie = s.pie.unwrap();
        assert!(s.corte);
        assert!((base().distancia(pie[0], pie[1]) - 7.5).abs() < 1e-9);
    }
}

#[test]
fn talud_que_sale_del_levantamiento_se_informa() {
    let t = plano(0.0, 0.0, 200.0);
    assert!(base().taludes(|x, y| t.cota(x, y), 5.0).iter().all(|s| s.pie.is_none()));
}

#[test]
fn curva_de_un_plano_es_una_recta() {
    let t = plano(0.1, 0.0, 0.0);
    let c = t.curva(2.0);
    assert_eq!(c.len(), 1);
    assert!(c[0].iter().all(|p| (p[0] - 20.0).abs() < 1e-9));
}

#[test]
fn curva_de_una_piramide_es_cerrada() {
    let p = [
        (-10.0, -10.0, 0.0),
        (10.0, -10.0, 0.0),
        (10.0, 10.0, 0.0),
        (-10.0, 10.0, 0.0),
        (0.0, 0.0, 10.0),
    ]
    .map(|(x, y, z)| Punto { x, y, z });
    let c = Tin::nuevo(&p, &[]).unwrap().0.curva(5.0);
    assert_eq!(c.len(), 1);
    assert_eq!(c[0].first(), c[0].last());
    assert!(c[0].iter().all(|q| (q[0].abs().max(q[1].abs()) - 5.0).abs() < 1e-12));
}

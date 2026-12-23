// SPDX-License-Identifier: GPL-3.0-or-later
//! Casos con valor de referencia calculado aparte (propuesta, «Casos analíticos de volumen»).
#![allow(clippy::unwrap_used)]

use anahi_geom::{Atipico, Plataforma, Punto, Repetidos, Tin, atipicos, repetidos, unificar};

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

fn malla(n: i32, z: impl Fn(f64, f64) -> f64) -> Vec<Punto> {
    (0..n * n)
        .map(|k| (f64::from(k % n) * 5.0, f64::from(k / n) * 5.0))
        .map(|(x, y)| Punto { x, y, z: z(x, y) })
        .collect()
}

#[test]
fn el_lado_maximo_abre_el_entrante_de_una_l() {
    // Una L de 50 × 50 m sin el cuarto de arriba a la derecha.
    let puntos: Vec<Punto> = malla(11, |x, _| x)
        .into_iter()
        .filter(|p| p.x <= 25.0 || p.y <= 25.0)
        .collect();
    let (mut tin, _) = Tin::nuevo(&puntos, &[]).unwrap();
    assert!(tin.area() > 1900.0);
    assert!(tin.cota(30.0, 35.0).is_some());
    tin.limitar(Some(8.0));
    // Queda el triángulo del rincón, con hipotenusa de 7,07 m: 12,5 m² más que la L.
    cerca(tin.area(), 1887.5, 1e-12);
    assert_eq!(tin.cota(30.0, 35.0), None);
    cerca(tin.cota(20.0, 40.0).unwrap(), 20.0, 1e-12);
    tin.limitar(None);
    assert!(tin.cota(30.0, 35.0).is_some());
}

#[test]
fn puntos_repetidos() {
    let p = |x: f64, z: f64| Punto { x, y: 0.0, z };
    let v = [p(0.0, 10.0), p(5.0, 1.0), p(0.0004, 12.0), p(-0.0004, 17.0)];
    assert_eq!(repetidos(&v, 0.001), [vec![0, 2, 3]]);
    for (regla, z) in [
        (Repetidos::Promedio, 13.0),
        (Repetidos::Primero, 10.0),
        (Repetidos::Ultimo, 17.0),
        (Repetidos::Minima, 10.0),
        (Repetidos::Maxima, 17.0),
    ] {
        assert_eq!(unificar(&v, 0.001, regla), [p(0.0, z), p(5.0, 1.0)]);
    }
}

#[test]
fn atipicos_en_una_ladera() {
    let mut v = malla(15, |x, y| 100.0 + 0.3 * x + 0.1 * y);
    assert_eq!(atipicos(&v), []);
    v[112].z += 900.0;
    v[50].z -= 40.0;
    v[51].z -= 40.0; // dos malos juntos
    v[0].z += 8.0; // y uno en la esquina
    v.push(Punto {
        x: 0.0,
        y: -7.0e6,
        z: 100.0,
    });
    let a = atipicos(&v);
    assert_eq!(a.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [0, 50, 51, 112, 225]);
    assert_eq!(a[4].1, Atipico::Lejos);
}

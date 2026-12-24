// SPDX-License-Identifier: GPL-3.0-or-later
#![allow(clippy::unwrap_used)]
use anahi_eje::{Eje, Limites, Quiebre, Rasante, Regla, Vertice, controlar};

fn eje(radio: f64, clotoides: [f64; 2]) -> Eje {
    let v = |punto, radio, clotoides| Vertice {
        punto,
        radio,
        clotoides,
    };
    Eje::nuevo(&[
        v([0.0, 0.0], 0.0, [0.0; 2]),
        v([500.0, 0.0], radio, clotoides),
        v([500.0, 500.0], 0.0, [0.0; 2]),
    ])
    .unwrap()
}

#[test]
fn radio_y_clotoides() {
    let l = Limites {
        radio: Some(120.0),
        clotoide: Some(40.0),
        ..Limites::default()
    };
    let v = controlar(&eje(100.0, [50.0, 0.0]), None, None, &l);
    let faltas: Vec<_> = v
        .iter()
        .filter(|c| !c.cumple())
        .map(|c| (c.regla, c.vale.round()))
        .collect();
    assert_eq!(v.len(), 3);
    assert_eq!(faltas, [(Regla::Radio, 100.0), (Regla::Clotoide, 0.0)]);
    // El radio justo cumple, y desde cierto radio la clotoide no se pide.
    let sin = Limites {
        radio_sin_clotoide: Some(110.0),
        ..l
    };
    let v = controlar(&eje(120.0, [0.0; 2]), None, None, &sin);
    assert!(v.len() == 1 && v[0].cumple());
    assert!(controlar(&eje(10.0, [0.0; 2]), None, None, &Limites::default()).is_empty());
}

#[test]
fn guiado_optico() {
    // R = 90, L = 40: A = 60. El tercio del radio es 30; el retranqueo pide (12·90³)^¼ = 54,4.
    let con = |radio, a| Limites {
        radio: Some(radio),
        clotoide_a: a,
        guiado_optico: true,
        ..Limites::default()
    };
    let minimo = |l: &Limites| {
        let v = controlar(&eje(90.0, [40.0; 2]), None, None, l);
        let c = v.iter().find(|c| c.regla == Regla::ParametroMinimo).unwrap();
        assert!((c.vale - 60.0).abs() < 1e-9);
        (c.limite * 10.0).round() / 10.0
    };
    assert!((minimo(&con(90.0, None)) - 30.0).abs() < 1e-9);
    assert!((minimo(&con(75.0, None)) - 54.4).abs() < 1e-9);
    assert!((minimo(&con(75.0, Some(70.0))) - 70.0).abs() < 1e-9);
    // Con A mayor que el radio la curva gira de más antes de llegar al arco.
    let v = controlar(&eje(90.0, [100.0; 2]), None, None, &con(90.0, None));
    assert_eq!(
        v.iter()
            .filter(|c| !c.cumple() && c.regla == Regla::ParametroMaximo)
            .count(),
        2
    );
}

#[test]
fn pendientes_y_curvas_verticales() {
    let q = |distancia, cota, largo| Quiebre { distancia, cota, largo };
    // Sube 6 %, baja 2 % y sube 1 %: K 10 en la cresta y sin curva en el bajo.
    let r = Rasante::nueva(&[
        q(0.0, 0.0, 0.0),
        q(200.0, 12.0, 80.0),
        q(400.0, 8.0, 0.0),
        q(600.0, 10.0, 0.0),
    ])
    .unwrap();
    let l = Limites {
        pendiente_maxima: Some(0.05),
        pendiente_minima: Some(0.015),
        k_convexa: Some(10.0),
        k_concava: Some(5.0),
        curva_vertical: Some(100.0),
        ..Limites::default()
    };
    let v = controlar(&eje(100.0, [0.0; 2]), Some(&r), None, &l);
    let faltas: Vec<_> = v.iter().filter(|c| !c.cumple()).map(|c| (c.regla, c.desde)).collect();
    assert_eq!(
        faltas,
        [
            (Regla::PendienteMaxima, 0.0),
            (Regla::PendienteMinima, 400.0),
            (Regla::CurvaVertical, 160.0),
            (Regla::KConcava, 400.0),
            (Regla::CurvaVertical, 400.0),
        ]
    );
    let k = v.iter().find(|c| c.regla == Regla::KConvexa).unwrap();
    assert!((k.vale - 10.0).abs() < 1e-9 && k.cumple());
}

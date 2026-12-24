// SPDX-License-Identifier: GPL-3.0-or-later
#![allow(clippy::unwrap_used)]
use anahi_eje::{Eje, Parte, Sobreancho, Tipo, Vertice};

fn v(punto: [f64; 2], radio: f64, clotoide: f64) -> Vertice {
    Vertice {
        punto,
        radio,
        clotoides: [clotoide; 2],
    }
}

fn curva(clotoide: f64) -> Eje {
    // Dobla a la derecha.
    Eje::nuevo(&[
        v([0.0, 0.0], 0.0, 0.0),
        v([0.0, 500.0], 120.0, clotoide),
        v([500.0, 500.0], 0.0, 0.0),
    ])
    .unwrap()
}

#[test]
fn se_gana_del_lado_de_adentro() {
    for (clotoide, largo) in [(60.0, 40.0), (25.0, 25.0), (0.0, 40.0)] {
        let s = Sobreancho::nuevo(&curva(clotoide), 40.0, |_, _| Some(1.2));
        let c = s.curvas[0];
        let [a, b, d, f] = c.lugares;
        assert!((b - a - largo).abs() < 1e-9 && (f - d - largo).abs() < 1e-9, "{c:?}");
        // En el arco va entero: un giro de 90° menos lo que doblan las clotoides.
        assert!((d - b - (120.0 * std::f64::consts::FRAC_PI_2 - clotoide)).abs() < 1e-6);
        assert_eq!(s.en(a - 1.0), [0.0, 0.0]);
        assert!((s.en(a + largo / 4.0)[1] - 0.3).abs() < 1e-9);
        assert_eq!(s.en(f64::midpoint(b, d)), [0.0, 1.2]);
        assert!((s.en(f - largo / 2.0)[1] - 0.6).abs() < 1e-9);
    }
    assert!(Sobreancho::nuevo(&curva(0.0), 40.0, |_, _| None).curvas.is_empty());
}

#[test]
fn la_calzada_se_ensancha_y_la_banquina_se_corre() {
    let parte = |ancho, pendiente, solo_corte, gira| Parte {
        ancho,
        pendiente,
        paquete: gira,
        solo_corte,
        gira,
    };
    let lado = vec![
        parte(3.3, -0.02, false, true),
        parte(1.0, -0.04, false, true),
        parte(0.8, -0.4, true, false),
    ];
    let mut t = Tipo {
        lados: [lado.clone(), lado],
        ..Tipo::default()
    };
    assert!((t.ancho_de_calzada() - 6.6).abs() < 1e-12);
    let e = t.ensanchada([0.0, 1.2]);
    assert_eq!(e.lados[0], t.lados[0]);
    assert!((e.lados[1][0].ancho - 4.5).abs() < 1e-12);
    assert_eq!(e.lados[1][1..], t.lados[1][1..]);
    // Si nada gira, la calzada es lo primero que se construye siempre.
    for p in t.lados.iter_mut().flatten() {
        p.gira = false;
    }
    assert!((t.ancho_de_calzada() - 6.6).abs() < 1e-12);
    assert!((t.ensanchada([0.5, 0.0]).lados[0][0].ancho - 3.8).abs() < 1e-12);
}

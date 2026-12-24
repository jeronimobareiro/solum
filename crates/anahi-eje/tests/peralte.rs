// SPDX-License-Identifier: GPL-3.0-or-later
#![allow(clippy::unwrap_used)]
use anahi_eje::{Eje, Giro, Parte, Peralte, Tipo, Vertice, armar, despeje};

const G: Giro = Giro {
    recta: [-0.02, -0.02],
    ancho: 3.5,
    borde: 0.007,
    en_recta: 0.7,
};

fn v(punto: [f64; 2], radio: f64, clotoide: f64) -> Vertice {
    Vertice {
        punto,
        radio,
        clotoides: [clotoide; 2],
    }
}

fn cerca(p: &Peralte, s: f64, quiero: [f64; 2]) {
    let q = p.en(s).unwrap();
    assert!((0..2).all(|i| (q[i] - quiero[i]).abs() < 1e-9), "{s}: {q:?} {quiero:?}");
}

#[test]
fn con_clotoide() {
    // Dobla a la derecha: se levanta la izquierda. Aplanar 3,5 m · 2 % al 0,7 % lleva 10 m.
    let eje = Eje::nuevo(&[
        v([0.0, 0.0], 0.0, 0.0),
        v([0.0, 500.0], 120.0, 40.0),
        v([500.0, 500.0], 0.0, 0.0),
    ])
    .unwrap();
    let p = Peralte::nuevo(&eje, &G, |_, _| Some(0.07));
    let [a, b, c, d] = p.curvas[0].lugares;
    assert!((b - a - 40.0).abs() < 1e-9 && (d - c - 40.0).abs() < 1e-9 && p.curvas[0].signo > 0.0);
    cerca(&p, 0.0, [-0.02, -0.02]);
    cerca(&p, a - 10.0, [-0.02, -0.02]);
    cerca(&p, a - 5.0, [-0.01, -0.02]);
    cerca(&p, a, [0.0, -0.02]);
    cerca(&p, a + 10.0, [0.02, -0.02]);
    cerca(&p, a + 25.0, [0.045, -0.045]);
    cerca(&p, f64::midpoint(b, c), [0.07, -0.07]);
    cerca(&p, d + 10.0, [-0.02, -0.02]);
    assert_eq!(p.curvas[0].completo, [b, c]);
    // En la recta gira al 0,7 %; en el resto de la clotoide, 5 % en 30 m.
    let bordes: Vec<f64> = p.transiciones.iter().map(|t| (t.borde * 1e6).round()).collect();
    assert_eq!(bordes, [7000.0, 7000.0, 5833.0, 5833.0, 7000.0, 7000.0]);
}

#[test]
fn sin_clotoide_el_setenta_por_ciento_va_en_la_recta() {
    let eje = Eje::nuevo(&[
        v([0.0, 0.0], 0.0, 0.0),
        v([0.0, 500.0], 200.0, 0.0),
        v([-500.0, 500.0], 0.0, 0.0),
    ])
    .unwrap();
    let p = Peralte::nuevo(&eje, &G, |_, _| Some(0.06));
    let [_, a, _, _] = p.curvas[0].lugares;
    // Dobla a la izquierda: se levanta la derecha.
    cerca(&p, a, [-0.042, 0.042]);
    // De −2 a 6 % son 40 m.
    let t: Vec<f64> = p.transiciones.iter().map(|t| t.desde).collect();
    assert!((p.curvas[0].completo[0] - t[0] - 40.0).abs() < 1e-9);
}

#[test]
fn curvas_opuestas_pegadas() {
    let eje = Eje::nuevo(&[
        v([0.0, 0.0], 0.0, 0.0),
        v([0.0, 300.0], 100.0, 40.0),
        v([245.0, 300.0], 100.0, 40.0),
        v([245.0, 700.0], 0.0, 0.0),
    ])
    .unwrap();
    let p = Peralte::nuevo(&eje, &G, |_, _| Some(0.07));
    let [a, b] = [p.curvas[0].lugares[3], p.curvas[1].lugares[0]];
    assert!(b - a > 0.0 && b - a < 20.0);
    cerca(&p, f64::midpoint(a, b), [0.0, 0.0]);
    cerca(&p, p.curvas[0].lugares[2], [0.07, -0.07]);
    cerca(&p, p.curvas[1].lugares[1], [-0.07, 0.07]);
    // Nunca vuelve al bombeo entre las dos, y no pega saltos.
    assert!(p.puntos().windows(2).all(|w| w[1].0 > w[0].0));
    assert!(p.transiciones.iter().all(|t| t.borde < 0.0085));
}

#[test]
fn una_curva_corta_no_llega_a_tenerlo_completo() {
    let eje = Eje::nuevo(&[
        v([0.0, 0.0], 0.0, 0.0),
        v([0.0, 500.0], 100.0, 0.0),
        v([15.0, 1000.0], 0.0, 0.0),
    ])
    .unwrap();
    let p = Peralte::nuevo(&eje, &G, |_, _| Some(0.07));
    let [a, b] = p.curvas[0].completo;
    assert!((a - b).abs() < 1e-9);
    cerca(&p, a, [0.07, -0.07]);
    assert!(Peralte::nuevo(&eje, &G, |_, _| None).en(10.0).is_none());
}

#[test]
fn la_seccion_gira_con_su_banquina() {
    let parte = |ancho, pendiente, solo_corte, gira| Parte {
        ancho,
        pendiente,
        paquete: false,
        solo_corte,
        gira,
    };
    let lado = vec![
        parte(3.5, -0.02, false, true),
        parte(1.0, -0.04, false, true),
        parte(0.5, -0.5, true, false),
    ];
    let t = Tipo {
        lados: [lado.clone(), lado],
        talud_corte: 1.0,
        talud_relleno: 1.0,
        ..Tipo::default()
    };
    assert_eq!(t.calzada(), Some(([-0.02, -0.02], 3.5)));
    let cotas = |p| {
        let a = armar(&t, 10.0, p, &[[-20.0, 5.0], [20.0, 5.0]]);
        let z = |i: usize, j: usize| ((a.lados[i][j].cota - 10.0) * 1e6).round() / 1e6;
        [z(0, 1), z(0, 2), z(1, 1), z(1, 2)]
    };
    let recta = [-0.07, -0.11, -0.07, -0.11];
    assert_eq!(cotas(None), recta);
    assert_eq!(cotas(Some([-0.02, -0.02])), recta);
    // Todo en un plano al 7 %.
    assert_eq!(cotas(Some([0.07, -0.07])), [0.245, 0.315, -0.245, -0.315]);
    // Con 3 % la banquina de adentro sigue bajando 4 %.
    assert_eq!(cotas(Some([0.03, -0.03])), [0.105, 0.135, -0.105, -0.145]);
}

/// En el medio de un arco largo, el despeje es la flecha de la cuerda: R·(1 − cos(D / 2R)).
#[test]
fn despeje_en_una_curva() {
    let eje = Eje::nuevo(&[
        v([0.0, 0.0], 0.0, 0.0),
        v([0.0, 500.0], 200.0, 0.0),
        v([500.0, 500.0], 0.0, 0.0),
    ])
    .unwrap();
    let p = Peralte::nuevo(&eje, &G, |_, _| Some(0.06));
    let [a, _, b, _] = p.curvas[0].lugares;
    let (r, d) = (198.5, 70.0f64);
    let flecha = r * (1.0 - (d / (2.0 * r)).cos());
    let n = despeje(&eje, f64::midpoint(a, b), 1.5, d);
    assert!((n - flecha).abs() < 0.01, "{n} {flecha}");
    // Afuera de la curva y lejos no hace falta nada; en su comienzo, menos que en el medio.
    assert!(despeje(&eje, a - 80.0, 1.5, d) < 1e-6);
    let n = despeje(&eje, a, 1.5, d);
    assert!(n > 0.1 && n < flecha);
}

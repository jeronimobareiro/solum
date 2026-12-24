// SPDX-License-Identifier: GPL-3.0-or-later
#![allow(clippy::unwrap_used)]

use std::f64::consts::{FRAC_PI_2, PI};

use anahi_eje::{
    Areas, Clase, Ecuacion, Eje, Error, Progresivas, Quiebre, Rasante, Vertice, areas, leer, texto, volumen,
};

fn v(x: f64, y: f64, radio: f64, clotoides: [f64; 2]) -> Vertice {
    Vertice {
        punto: [x, y],
        radio,
        clotoides,
    }
}

fn cerca(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() < tol, "{a} no es {b}");
}

#[test]
fn curva_circular_como_en_el_replanteo_a_mano() {
    // Dos rectas a escuadra y radio 100: tangente 100, desarrollo 50π, externa 100(√2−1).
    let e = Eje::nuevo(&[
        v(0.0, 0.0, 0.0, [0.0; 2]),
        v(0.0, 300.0, 100.0, [0.0; 2]),
        v(400.0, 300.0, 0.0, [0.0; 2]),
    ])
    .unwrap();
    let t = e.tramos();
    assert_eq!(
        t.iter().map(|t| t.clase()).collect::<Vec<_>>(),
        [Clase::Recta, Clase::Arco, Clase::Recta]
    );
    cerca(t[0].largo, 200.0, 1e-9);
    cerca(t[1].largo, 50.0 * PI, 1e-9);
    cerca(e.largo(), 200.0 + 50.0 * PI + 300.0, 1e-9);
    let m = e.en(200.0 + 25.0 * PI).unwrap();
    cerca(
        (m.punto[0]).hypot(m.punto[1] - 300.0),
        100.0 * (2f64.sqrt() - 1.0),
        1e-9,
    );
    cerca(m.acimut, PI / 4.0, 1e-12);
    // Deflexiones desde el comienzo de la curva: la mitad del giro, con la cuerda 2R·sen.
    for largo in [20.0, 40.0, 100.0] {
        let p = e.en(200.0 + largo).unwrap().punto;
        cerca(p[0].atan2(p[1] - 200.0), largo / 200.0, 1e-12);
        cerca(p[0].hypot(p[1] - 200.0), 200.0 * (largo / 200.0).sin(), 1e-9);
    }
}

#[test]
fn clotoide_como_en_las_tablas() {
    // Giro de 30° a la izquierda, radio 200 y clotoides de 60 m.
    let giro = 30f64.to_radians();
    let fin = [-500.0 * giro.sin(), 500.0 + 500.0 * giro.cos()];
    let e = Eje::nuevo(&[
        v(0.0, 0.0, 0.0, [0.0; 2]),
        v(0.0, 500.0, 200.0, [60.0, 60.0]),
        v(fin[0], fin[1], 0.0, [0.0; 2]),
    ])
    .unwrap();
    // Series publicadas de la clotoide, con θ = L/2R.
    let (l, r) = (60.0, 200.0);
    let q: f64 = l / (2.0 * r);
    let x = l * (1.0 - q.powi(2) / 10.0 + q.powi(4) / 216.0 - q.powi(6) / 9360.0);
    let y = l * (q / 3.0 - q.powi(3) / 42.0 + q.powi(5) / 1320.0 - q.powi(7) / 75600.0);
    let (p, k) = (y - r * (1.0 - q.cos()), x - r * q.sin());
    let tangente = (r + p) * (giro / 2.0).tan() + k;
    let t = e.tramos();
    assert_eq!(t.len(), 5);
    cerca(t[0].largo, 500.0 - tangente, 1e-9);
    cerca(t[2].largo, r * giro - l, 1e-9);
    let ec = t[2].punto;
    cerca(ec[0], -y, 1e-9);
    cerca(ec[1] - t[1].punto[1], x, 1e-9);
    // El eje llega justo al último vértice.
    let u = e.en(e.largo()).unwrap();
    cerca(u.punto[0], fin[0], 1e-9);
    cerca(u.punto[1], fin[1], 1e-9);
}

#[test]
fn cierra_con_clotoides_distintas_y_varias_curvas() {
    let vertices = [
        v(435_000.0, 7_240_000.0, 0.0, [0.0; 2]),
        v(435_300.0, 7_240_120.0, 150.0, [40.0, 70.0]),
        v(435_520.0, 7_239_900.0, 90.0, [30.0, 0.0]),
        v(435_800.0, 7_239_950.0, 0.0, [0.0; 2]),
        v(436_000.0, 7_240_200.0, 120.0, [0.0, 55.0]),
        v(436_300.0, 7_240_210.0, 0.0, [0.0; 2]),
    ];
    let e = Eje::nuevo(&vertices).unwrap();
    let u = e.en(e.largo()).unwrap().punto;
    cerca(u[0], 436_300.0, 1e-6);
    cerca(u[1], 7_240_210.0, 1e-6);
    // Sin saltos de lugar, y de dirección solo en el quiebre.
    let (mut quiebres, mut quiebre) = (0, 0.0);
    for w in e.tramos().windows(2) {
        let a = e.en(w[1].desde - 1e-7).unwrap();
        cerca(a.punto[0], w[1].punto[0], 1e-6);
        cerca(a.punto[1], w[1].punto[1], 1e-6);
        if (a.acimut - w[1].acimut).abs() > 1e-6 {
            quiebres += 1;
            quiebre = w[1].desde;
        }
    }
    assert_eq!(quiebres, 1);
    // Ida y vuelta entre progresiva y desvío, en todo el eje.
    let mut s = 0.5;
    while s < e.largo() {
        let l = e.en(s).unwrap();
        for d in [-12.0, 0.0, 9.0] {
            let Some((s2, d2)) = e.proyectar(l.al_costado(d)) else {
                panic!("sin pie en {s}")
            };
            // Cerca del quiebre, el lado de adentro está más cerca del otro tramo.
            if (s - quiebre).abs() > 12.0 {
                cerca(s2, s, 1e-6);
                cerca(d2, d, 1e-6);
            }
        }
        s += 7.3;
    }
    assert!(e.proyectar([434_990.0, 7_240_000.0]).is_none());
}

#[test]
fn curva_compuesta() {
    let mut q = [
        v(0.0, 0.0, 0.0, [0.0; 2]),
        v(0.0, 200.0, 150.0, [0.0; 2]),
        v(120.0, 320.0, 0.0, [0.0; 2]),
        v(400.0, 330.0, 0.0, [0.0; 2]),
    ];
    let r = Eje::radio_de_empalme(&q, 2).unwrap();
    q[2].radio = r;
    let e = Eje::nuevo(&q).unwrap();
    let c: Vec<_> = e.tramos().iter().map(|t| t.clase()).collect();
    assert_eq!(c, [Clase::Recta, Clase::Arco, Clase::Arco, Clase::Recta]);
    // La tangente de la primera es 150·tan(22,5°); lo que queda del lado es la de la segunda.
    let queda = 120.0 * 2f64.sqrt() - 150.0 * (PI / 8.0).tan();
    let giro = (280f64.atan2(10.0) - PI / 4.0).abs();
    cerca(r, queda / (giro / 2.0).tan(), 1e-9);
    q[2].radio = r + 1.0;
    assert!(matches!(Eje::nuevo(&q), Err(Error::NoEntra { vertice: 1, .. })));
}

#[test]
fn dice_que_no_entra() {
    let q = |r, c| {
        Eje::nuevo(&[
            v(0.0, 0.0, 0.0, [0.0; 2]),
            v(0.0, 50.0, r, c),
            v(50.0, 50.0, 0.0, [0.0; 2]),
        ])
    };
    let Err(Error::NoEntra { vertice: 0, faltan }) = q(60.0, [0.0; 2]) else {
        panic!("tenía que faltar lugar")
    };
    cerca(faltan, 10.0, 1e-9);
    let Err(Error::ClotoidesLargas { vertice: 1, maximo }) = q(10.0, [20.0, 20.0]) else {
        panic!("las clotoides no entran")
    };
    cerca(maximo, 2.0 * 10.0 * FRAC_PI_2, 1e-9);
    assert!(matches!(q(f64::NAN, [0.0; 2]), Err(Error::Dato { vertice: 1 })));
}

#[test]
fn el_borde_mantiene_la_distancia() {
    let e = Eje::nuevo(&[
        v(0.0, 0.0, 0.0, [0.0; 2]),
        v(0.0, 300.0, 80.0, [30.0, 30.0]),
        v(300.0, 400.0, 0.0, [0.0; 2]),
    ])
    .unwrap();
    for d in [-3.65, 3.65] {
        let b = e.borde([0.0, e.largo()], |_| d, 0.001).unwrap();
        assert!(b.len() > 50);
        for p in &b[1..b.len() - 1] {
            cerca(e.proyectar(*p).unwrap().1, d, 1e-7);
        }
        // También en la mitad de cada cuerda, dentro de la flecha pedida.
        for w in b.windows(2) {
            let m = [(w[0][0] + w[1][0]) / 2.0, (w[0][1] + w[1][1]) / 2.0];
            cerca(e.proyectar(m).unwrap().1, d, 0.0012);
        }
    }
    // Un ensanche parejo de 3 a 5 m.
    let l = e.largo();
    let b = e.borde([0.0, l], |s| 3.0 + 2.0 * s / l, 0.001).unwrap();
    for p in &b[1..b.len() - 1] {
        let (s, d) = e.proyectar(*p).unwrap();
        cerca(d, 3.0 + 2.0 * s / l, 1e-6);
    }
    assert!(e.borde([0.0, l], |_| 81.0, 0.01).is_none());
}

#[test]
fn ecuacion_de_progresiva_en_los_dos_sentidos() {
    // El eje arranca en 1+000. En 1+500 la cuenta salta a 2+000, y en 2+300 vuelve a 2+100.
    let ec = [
        Ecuacion {
            atras: 1500.0,
            adelante: 2000.0,
        },
        Ecuacion {
            atras: 2300.0,
            adelante: 2100.0,
        },
    ];
    let p = Progresivas::nuevas(1000.0, &ec, 1200.0).unwrap();
    for s in [0.0, 499.99, 500.0, 650.0, 800.0, 1200.0] {
        let d = p.distancias(p.en(s));
        assert!(d.iter().any(|d| (d - s).abs() < 1e-9), "{s}: {d:?}");
    }
    cerca(p.en(500.0), 2000.0, 1e-9);
    assert!(p.distancias(1700.0).is_empty());
    assert_eq!(p.distancias(2200.0), [700.0, 900.0]);
    assert_eq!(p.redondas(250.0), [0.0, 250.0, 500.0, 750.0, 950.0, 1200.0]);
    assert_eq!(Progresivas::nuevas(1000.0, &ec, 700.0), Err(1));
}

#[test]
fn progresiva_escrita() {
    assert_eq!(texto(1234.567, 2), "1+234,57");
    assert_eq!(texto(999.999, 2), "1+000,00");
    assert_eq!(texto(20.0, 0), "0+020");
    assert_eq!(texto(-5.5, 1), "-0+005,5");
    assert_eq!(texto(-0.001, 2), "0+000,00");
    assert_eq!(leer("1+234,57"), Some(1234.57));
    assert_eq!(leer(" 12 + 005.5"), Some(12005.5));
    assert_eq!(leer("-0+005,5"), Some(-5.5));
    assert_eq!(leer("850"), Some(850.0));
    assert_eq!(leer("1+2+3"), None);
    assert_eq!(leer("a"), None);
}

#[test]
fn rasante_con_su_punto_alto() {
    // +3 % y −2 % con curva de 100 m: el punto alto está a 3·100/5 = 60 m del comienzo de la curva.
    let q = |distancia, cota, largo| Quiebre { distancia, cota, largo };
    let r = Rasante::nueva(&[q(0.0, 100.0, 0.0), q(200.0, 106.0, 100.0), q(500.0, 100.0, 0.0)]).unwrap();
    let c = r.curvas()[0];
    cerca(c.k(), 20.0, 1e-9);
    assert!(c.convexa());
    let [s, z] = c.extremo().unwrap();
    cerca(s, 210.0, 1e-9);
    cerca(z, 104.5 + 0.03 * 60.0 / 2.0, 1e-9);
    // En el vértice la curva pasa a A·L/8 por debajo.
    cerca(r.en(200.0).unwrap()[0], 106.0 - 0.05 * 100.0 / 8.0, 1e-9);
    for s in [150.0, 250.0] {
        let (a, b) = (r.en(s - 1e-7).unwrap(), r.en(s + 1e-7).unwrap());
        cerca(a[0], b[0], 1e-7);
        cerca(a[1], b[1], 1e-7);
    }
    cerca(r.en(500.0).unwrap()[0], 100.0, 1e-9);
    assert!(r.en(501.0).is_none());
    let mut apretada = [
        q(0.0, 1.0, 9.0),
        q(40.0, 2.0, 100.0),
        q(70.0, 1.0, 60.0),
        q(90.0, 2.0, 0.0),
    ];
    assert!(Rasante::nueva(&apretada).is_err());
    Rasante::ajustar(&mut apretada);
    assert_eq!(apretada.map(|q| q.largo), [0.0, 34.28, 25.71, 0.0]);
    assert!(Rasante::nueva(&apretada).is_ok());
    assert!(Rasante::nueva(&[q(0.0, 1.0, 0.0), q(40.0, 2.0, 100.0), q(500.0, 1.0, 0.0)]).is_err());
}

#[test]
fn prismoidal_exacto_en_un_tronco_de_piramide() {
    // Sección cuadrada de 10×10 que en 30 m pasa a 4×4.
    let seccion = |t: f64| {
        let l = 10.0 - 6.0 * t;
        let a = areas(&[[-l / 2.0, l], [l / 2.0, l]], &[[-l / 2.0, 0.0], [l / 2.0, 0.0]]);
        (a, 0.0)
    };
    let v = volumen([seccion(0.0), seccion(0.5), seccion(1.0)], 30.0);
    cerca(v.prismoidal[0], 30.0 / 3.0 * (100.0 + 40.0 + 16.0), 1e-9);
    cerca(v.area_media[0], 30.0 * 58.0, 1e-9);
}

#[test]
fn en_curva_cuenta_lo_que_recorre_cada_lado() {
    // Un cuarto de anillo, todo del lado de afuera de una curva de radio 50 a la derecha.
    let a = areas(&[[-10.0, 2.0], [0.0, 2.0]], &[[-10.0, 0.0], [0.0, 0.0]]);
    let k = 1.0 / 50.0;
    let v = volumen([(a, k); 3], 50.0 * FRAC_PI_2);
    cerca(v.prismoidal[0], 2.0 * PI / 4.0 * (60.0 * 60.0 - 50.0 * 50.0), 1e-9);
}

#[test]
fn separa_corte_de_relleno() {
    // El terreno cruza al proyecto en el medio y el proyecto tiene una pared.
    let a = areas(
        &[[-10.0, -1.0], [10.0, 1.0]],
        &[[-20.0, 0.0], [5.0, 0.0], [5.0, 3.0], [20.0, 3.0]],
    );
    cerca(a.corte, 0.5 * 5.0 * 0.5, 1e-12);
    cerca(a.relleno, 5.0 + 5.0 * 2.25, 1e-12);
    assert_eq!(
        areas(&[[0.0, 1.0], [1.0, 1.0]], &[[2.0, 0.0], [3.0, 0.0]]),
        Areas::default()
    );
}

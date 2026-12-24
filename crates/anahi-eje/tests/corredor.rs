// SPDX-License-Identifier: GPL-3.0-or-later

use anahi_eje::{Areas, Cara, Parte, Tipo, armar, volumen};

fn cerca(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() < tol, "{a} no es {b}");
}

fn tipo() -> Tipo {
    let calzada = Parte {
        ancho: 3.5,
        pendiente: -0.02,
        paquete: true,
        solo_corte: false,
        gira: false,
    };
    let cuneta = Parte {
        ancho: 1.0,
        pendiente: -0.5,
        paquete: false,
        solo_corte: true,
        gira: false,
    };
    Tipo {
        lados: [vec![calzada, cuneta], vec![calzada, cuneta]],
        talud_corte: 1.0,
        talud_relleno: 1.5,
        espesor: 0.0,
    }
}

#[test]
fn terraplen_en_terreno_plano() {
    let s = armar(&tipo(), 12.0, None, &[[-30.0, 10.0], [30.0, 10.0]]);
    // El borde está a 1,93 m del suelo; el pie, a 1,5 veces eso.
    let h = 2.0 - 0.07;
    assert_eq!(s.cierra, [true, true]);
    assert_eq!(s.lados[1].len(), 3);
    let pie = s.lados[1][2];
    assert_eq!(pie.cara, Cara::Relleno);
    cerca(pie.distancia, 3.5 + 1.5 * h, 1e-9);
    cerca(pie.cota, 10.0, 1e-9);
    cerca(s.areas.relleno, 2.0 * (3.5 * (2.0 + h) / 2.0 + 1.5 * h * h / 2.0), 1e-9);
    cerca(s.areas.corte, 0.0, 1e-12);
    // En recta y con pendiente constante, el volumen es área por longitud.
    let v = volumen([(s.areas, 0.0); 3], 120.0);
    cerca(v.prismoidal[1], 120.0 * s.areas.relleno, 1e-9);
    cerca(v.area_media[1], 120.0 * s.areas.relleno, 1e-9);
}

#[test]
fn trinchera_con_cuneta_y_paquete() {
    let sin = armar(&tipo(), 8.0, None, &[[-30.0, 10.0], [30.0, 10.0]]);
    let c = &sin.lados[0];
    assert_eq!(
        c.iter().map(|n| n.cara).collect::<Vec<_>>()[1..],
        [Cara::Parte(0), Cara::Parte(1), Cara::Corte]
    );
    // La cuneta baja medio metro; el talud 1:1 sube desde ahí.
    cerca(c[2].cota, 7.43, 1e-9);
    cerca(c[3].distancia, 4.5 + 2.57, 1e-9);
    // Con 40 cm de paquete se excava eso más, en los 7 m de calzada.
    let t = Tipo { espesor: 0.4, ..tipo() };
    let con = armar(&t, 8.0, None, &[[-30.0, 10.0], [30.0, 10.0]]);
    cerca(con.areas.corte - sin.areas.corte, 7.0 * 0.4, 1e-9);
    assert_eq!(con.paquete, [7.0, 0.0]);
    assert_eq!(con.superficie(), sin.superficie());
}

#[test]
fn a_media_ladera_cada_lado_usa_su_regla() {
    let s = armar(&tipo(), 10.0, None, &[[-30.0, 16.0], [30.0, 4.0]]);
    assert_eq!(s.lados[0].last().map(|n| n.cara), Some(Cara::Corte));
    assert_eq!(s.lados[1].last().map(|n| n.cara), Some(Cara::Relleno));
    // Solo el lado en corte lleva cuneta.
    assert_eq!((s.lados[0].len(), s.lados[1].len()), (4, 3));
    // El pie está en el terreno, que baja 20 %.
    for (n, signo) in [(s.lados[0][3], -1.0), (s.lados[1][2], 1.0)] {
        cerca(n.cota, 10.0 - 0.2 * signo * n.distancia, 1e-9);
    }
}

#[test]
fn avisa_si_no_llega_al_terreno() {
    let s = armar(&tipo(), 30.0, None, &[[-10.0, 10.0], [40.0, 10.0]]);
    assert_eq!(s.cierra, [false, true]);
    assert_eq!(armar(&tipo(), 30.0, None, &[]).areas, Areas::default());
}

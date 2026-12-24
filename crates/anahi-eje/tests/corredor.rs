// SPDX-License-Identifier: GPL-3.0-or-later
#![allow(clippy::unwrap_used)]

use anahi_eje::{Areas, Cara, Muro, Parte, ReglaDeTalud, Tipo, armar, volumen};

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
        ..Tipo::default()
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

#[test]
fn banquetas_en_taludes_altos() {
    let llano = [[-80.0, 10.0], [80.0, 10.0]];
    let regla = ReglaDeTalud {
        banqueta: Some([5.0, 2.0]),
        ..ReglaDeTalud::default()
    };
    let t = Tipo {
        regla_corte: regla,
        regla_relleno: regla,
        ..tipo()
    };
    // 11,93 m de terraplén: dos banquetas, y el pie corrido por ellas.
    let h = 11.93;
    let s = armar(&t, 22.0, None, &llano);
    let caras: Vec<Cara> = s.lados[1].iter().skip(1).map(|n| n.cara).collect();
    assert_eq!(
        caras,
        [
            Cara::Parte(0),
            Cara::RellenoAlto(0),
            Cara::Banqueta(0),
            Cara::RellenoAlto(1),
            Cara::Banqueta(1),
            Cara::Relleno
        ]
    );
    cerca(s.lados[1][6].distancia, 3.5 + 1.5 * h + 4.0, 1e-9);
    let lado = 3.5 * (12.0 + h) / 2.0 + 1.5 * h * h / 2.0 + 2.0 * (h - 5.0) + 2.0 * (h - 10.0);
    cerca(s.areas.relleno, 2.0 * lado, 1e-9);
    // En corte se cuentan desde el fondo de la cuneta.
    let h = 10.57;
    let s = armar(&t, 0.0, None, &llano);
    assert_eq!(s.lados[0][3].cara, Cara::CorteAlto(0));
    cerca(s.lados[0][7].distancia, 4.5 + h + 4.0, 1e-9);
    let sin = armar(&tipo(), 0.0, None, &llano);
    cerca(
        s.areas.corte - sin.areas.corte,
        2.0 * (2.0 * (h - 5.0) + 2.0 * (h - 10.0)),
        1e-9,
    );
    // Un talud que no llega a la primera banqueta queda como siempre.
    assert_eq!(armar(&t, 12.0, None, &llano), armar(&tipo(), 12.0, None, &llano));
}

#[test]
fn el_talud_puede_terminar_en_la_banqueta() {
    // El terreno sube 5 m y después baja: corta la banqueta a la mitad.
    let t = Tipo {
        regla_corte: ReglaDeTalud {
            banqueta: Some([5.0, 2.0]),
            ..ReglaDeTalud::default()
        },
        ..tipo()
    };
    let z = 10.0 - 0.57 + 5.0;
    let terreno = [[-60.0, 14.6], [0.0, 14.6], [10.0, 14.6], [11.0, z - 0.17], [60.0, 0.0]];
    let s = armar(&t, 10.0, None, &terreno);
    let pie = s.lados[1].last().unwrap();
    assert_eq!((pie.cara, s.cierra[1]), (Cara::Corte, true));
    cerca(pie.cota, z, 1e-9);
    cerca(pie.distancia, 10.5, 1e-9);
}

#[test]
fn un_talud_bajo_puede_ser_mas_tendido() {
    let t = Tipo {
        regla_relleno: ReglaDeTalud {
            bajo: Some([2.0, 3.0]),
            ..ReglaDeTalud::default()
        },
        ..tipo()
    };
    let pie = |rasante: f64| {
        let s = armar(&t, rasante, None, &[[-30.0, 10.0], [30.0, 10.0]]);
        s.lados[1].last().unwrap().distancia
    };
    // Con 1,93 m usa 3:1, y con 2,43 m vuelve a 1,5:1.
    cerca(pie(12.0), 3.5 + 3.0 * 1.93, 1e-9);
    cerca(pie(12.5), 3.5 + 1.5 * 2.43, 1e-9);
}

fn con_muro(limite: f64) -> Tipo {
    let regla = ReglaDeTalud {
        muro: Some(Muro { limite, cara: 0.1 }),
        ..ReglaDeTalud::default()
    };
    Tipo {
        regla_corte: regla,
        regla_relleno: regla,
        ..tipo()
    }
}

#[test]
fn un_muro_al_pie_del_terraplen() {
    // 5,93 m de alto y 4 m de ancho para bajarlos: el talud solo pediría 8,895 m.
    let llano = [[-80.0, 10.0], [80.0, 10.0]];
    let s = armar(&con_muro(7.5), 16.0, None, &llano);
    let v = &s.lados[1];
    assert_eq!((v[2].cara, v[3].cara), (Cara::RellenoAlto(0), Cara::Muro));
    // Talud y cara juntos: 1,5 · (5,93 − h) + 0,1 · h = 4.
    let h = (1.5 * 5.93 - 4.0) / 1.4;
    cerca(v[2].cota - 10.0, h, 1e-9);
    cerca(v[3].distancia, 7.5, 1e-9);
    cerca(v[3].cota, 10.0, 1e-9);
    let ancho = 1.5 * (5.93 - h);
    let lado = 3.5 * (6.0 + 5.93) / 2.0 + ancho * (5.93 + h) / 2.0 + 0.1 * h * h / 2.0;
    cerca(s.areas.relleno, 2.0 * lado, 1e-9);
    assert_eq!(s.cierra, [true, true]);
}

#[test]
fn un_muro_al_borde_de_la_trinchera() {
    // Desde el fondo de la cuneta, a 4,5 m, hay que subir 6,57 m y hay 3 m de ancho.
    let llano = [[-80.0, 10.0], [80.0, 10.0]];
    let s = armar(&con_muro(7.5), 4.0, None, &llano);
    let v = &s.lados[0];
    assert_eq!((v[3].cara, v[4].cara), (Cara::Muro, Cara::Corte));
    // 0,1 · h + 1 · (6,57 − h) = 3.
    let h = (6.57 - 3.0) / 0.9;
    cerca(v[3].cota - v[2].cota, h, 1e-8);
    cerca(v[4].distancia, 7.5, 1e-8);
    cerca(v[4].cota, 10.0, 1e-9);
}

#[test]
fn el_muro_va_solo_si_hace_falta() {
    let llano = [[-80.0, 10.0], [80.0, 10.0]];
    // Donde el talud entra, la sección es la de siempre.
    for z in [4.0, 16.0] {
        assert_eq!(armar(&con_muro(20.0), z, None, &llano), armar(&tipo(), z, None, &llano));
        // Sin lugar para nada de talud, el muro es entero.
        let s = armar(&con_muro(0.0), z, None, &llano);
        let n = s.lados[0].len();
        let (a, b) = (s.lados[0][n - 2], s.lados[0][n - 1]);
        assert_eq!((b.cara, s.cierra), (Cara::Muro, [true, true]));
        cerca(b.cota, 10.0, 1e-9);
        cerca(b.distancia - a.distancia, 0.1 * (b.cota - a.cota).abs(), 1e-9);
    }
}

#[test]
fn el_muro_del_terraplen_corta_en_la_banqueta() {
    let llano = [[-80.0, 10.0], [80.0, 10.0]];
    let mut t = con_muro(12.5);
    t.regla_relleno.banqueta = Some([5.0, 2.0]);
    let s = armar(&t, 22.0, None, &llano);
    let caras: Vec<Cara> = s.lados[1].iter().skip(2).map(|n| n.cara).collect();
    assert_eq!(caras, [Cara::RellenoAlto(0), Cara::Banqueta(0), Cara::Muro]);
    let pie = s.lados[1].last().unwrap();
    cerca(pie.distancia, 12.5, 1e-9);
    cerca(s.lados[1][3].cota, 16.93, 1e-9);
    // Sin terreno hasta el pie del talud, el muro igual cierra.
    let corto = [[-12.0, 10.0], [12.0, 10.0]];
    assert_eq!(armar(&tipo(), 22.0, None, &corto).cierra, [false; 2]);
    assert_eq!(armar(&con_muro(9.0), 22.0, None, &corto).cierra, [true; 2]);
}

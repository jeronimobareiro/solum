// SPDX-License-Identifier: GPL-3.0-or-later
//! Los tres formatos y el cálculo. Los archivos son inventados según la documentación pública;
//! ninguno salió de un equipo.
#![allow(clippy::unwrap_used)]

use anahi_crudos::{
    Ajustes, Calculo, Coordenadas, Distancia, Estacion, Formato, Levantamiento, Orientacion, Visual, calcular, leer,
    reconocer,
};

/// Sin curvatura, para comparar con cuentas a mano sobre un plano.
fn plano() -> Ajustes {
    Ajustes {
        refraccion: None,
        ..Ajustes::default()
    }
}

fn punto(c: &Calculo, nombre: &str) -> [f64; 3] {
    let v: Vec<_> = c.lectura.puntos.iter().filter(|p| p.nombre == nombre).collect();
    assert_eq!(v.len(), 1, "{nombre}: {c:#?}");
    [v[0].norte, v[0].este, v[0].cota]
}

fn cerca(a: [f64; 3], b: [f64; 3], tolerancia: f64) {
    for (x, y) in a.iter().zip(b) {
        assert!((x - y).abs() <= tolerancia, "{a:?} no es {b:?}");
    }
}

fn avisa(c: &Calculo, texto: &str) -> bool {
    c.avisos.iter().any(|(_, a)| a.contains(texto))
}

// ---------------------------------------------------------------- GSI

/// Palabra GSI de 8 o 16 caracteres, con su espacio final.
fn palabra(indice: &str, dato: &str, ancho: usize) -> String {
    let (signo, dato) = dato.strip_prefix('-').map_or(('+', dato), |d| ('-', d));
    format!("{indice:.<6}{signo}{dato:0>ancho$} ")
}

fn gsi(lineas: &[&[(&str, &str)]], ancho: usize) -> String {
    let mut s = String::new();
    for l in lineas {
        if ancho == 16 {
            s.push('*');
        }
        for (i, d) in *l {
            s.push_str(&palabra(i, d, ancho));
        }
        s.push_str("\r\n");
    }
    s
}

/// Estación en N 1000, E 2000, cota 100; instrumento 1,500 y prisma 1,300.
const ESTACION: &[(&str, &str)] = &[
    ("110001", "E1"),
    ("84..10", "2000000"),
    ("85..10", "1000000"),
    ("86..10", "100000"),
    ("87..10", "1300"),
    ("88..10", "1500"),
];

#[test]
fn gsi_a_mano() {
    for ancho in [8, 16] {
        let t = gsi(
            &[
                ESTACION,
                // Acimut 90°, horizontal: 50 m al este.
                &[
                    ("110002", "1"),
                    ("21.324", "9000000"),
                    ("22.324", "9000000"),
                    ("31..00", "50000"),
                    ("71....", "ARB"),
                ],
                // Acimut 180° en gon y cenital 60°: 100 m dan 86,603 en planta y 50 de desnivel.
                &[
                    ("110003", "2"),
                    ("21.322", "20000000"),
                    ("22.324", "6000000"),
                    ("31..06", "1000000"),
                    ("87..10", "2000"),
                ],
            ],
            ancho,
        );
        let l = leer(&t).unwrap();
        assert_eq!(l.formato, Formato::Gsi);
        let c = calcular(&l, &plano());
        assert!(c.lectura.errores.is_empty(), "{c:#?}");
        cerca(punto(&c, "E1"), [1000.0, 2000.0, 100.0], 0.0);
        cerca(punto(&c, "1"), [1000.0, 2050.0, 100.2], 1e-9);
        cerca(punto(&c, "2"), [1000.0 - 86.602_540_378, 2000.0, 149.5], 1e-8);
        assert_eq!(c.lectura.puntos[1].codigo, "ARB");
        assert_eq!(c.lectura.puntos[1].linea, 2);
        assert!(avisa(&c, "ángulo horizontal como acimut"));
    }
}

#[test]
fn gsi_unidades_de_angulo() {
    let grados = |indice: &str, dato: &str| {
        let t = gsi(
            &[
                ESTACION,
                &[
                    ("110002", "1"),
                    (indice, dato),
                    ("22.324", "9000000"),
                    ("31..00", "1000"),
                ],
            ],
            8,
        );
        leer(&t).unwrap().estaciones[0].visuales[0].circulo.unwrap()
    };
    // 123° 27' 43,2" = 123,462°
    assert!((grados("21.324", "12327432") - 123.462).abs() < 1e-12);
    assert!((grados("21.323", "12346200") - 123.462).abs() < 1e-12);
    assert!((grados("21.322", "13718000") - 123.462).abs() < 1e-12);
    assert!((grados("21.325", "21948800") - 123.462).abs() < 1e-12);
}

#[test]
fn gsi_informa_lo_que_no_puede_leer() {
    let mut t = gsi(&[ESTACION], 8);
    t.push_str("110002+00000001 21.324+0900\n");
    t.push_str(&gsi(
        &[
            &[
                ("110003", "2"),
                ("21.324", "9000000"),
                ("22.324", "9000000"),
                ("31..01", "50000"),
            ],
            &[("110004", "3"), ("21.324", "9000000"), ("22.324", "9000000")],
            &[
                ("110005", "4"),
                ("21.324", "9099000"),
                ("22.324", "9000000"),
                ("31..00", "50000"),
            ],
        ],
        8,
    ));
    let c = calcular(&leer(&t).unwrap(), &plano());
    let e = &c.lectura.errores;
    assert_eq!(e.iter().map(|e| e.0).collect::<Vec<_>>(), [2, 3, 4, 5], "{e:?}");
    assert!(e[0].1.contains("cortada") && e[1].1.contains("pies") && e[2].1.contains("no tiene distancia"));
    assert_eq!(c.lectura.puntos.len(), 1);
}

#[test]
fn gsi_codigos_antes_o_despues() {
    let medida = |n| {
        [
            ("110001", n),
            ("21.324", "0"),
            ("22.324", "9000000"),
            ("31..00", "50000"),
        ]
    };
    let (a, b) = (medida("1"), medida("2"));
    let (ca, cb): (&[_], &[_]) = (&[("410001", "ARB")], &[("410002", "CER")]);
    for orden in [[ca, &a, cb, &b], [&a, ca, &b, cb]] {
        let t = gsi(&[&[ESTACION], &orden[..]].concat(), 8);
        let l = leer(&t).unwrap();
        let codigos: Vec<_> = l.estaciones[0].visuales.iter().map(|v| v.codigo.as_str()).collect();
        assert_eq!(codigos, ["ARB", "CER"]);
    }
}

#[test]
fn gsi_estacion_repetida_en_cada_linea() {
    let linea = |n, este| {
        vec![
            ("110001", n),
            ("16....", "E1"),
            ("21.324", "0"),
            ("22.324", "9000000"),
            ("31..00", "10000"),
            ("84..10", este),
            ("85..10", "1000000"),
            ("86..10", "100000"),
            ("87..10", "1500"),
            ("88..10", "1500"),
        ]
    };
    let (a, b, c) = (linea("1", "2000000"), linea("2", "2000000"), linea("3", "3000000"));
    let l = leer(&gsi(&[&a, &b, &c], 16)).unwrap();
    assert_eq!(
        l.estaciones.iter().map(|e| e.visuales.len()).collect::<Vec<_>>(),
        [2, 1]
    );
    cerca(punto(&calcular(&l, &plano()), "3"), [1010.0, 3000.0, 100.0], 1e-9);
}

#[test]
fn corregir_una_altura_de_prisma() {
    let t = gsi(
        &[
            ESTACION,
            &[
                ("110002", "1"),
                ("21.324", "0"),
                ("22.324", "9000000"),
                ("31..00", "50000"),
            ],
        ],
        8,
    );
    let mut l = leer(&t).unwrap();
    cerca(punto(&calcular(&l, &plano()), "1"), [1050.0, 2000.0, 100.2], 1e-9);
    l.estaciones[0].visuales[0].altura_prisma = Some(1.8);
    cerca(punto(&calcular(&l, &plano()), "1"), [1050.0, 2000.0, 99.7], 1e-9);
}

// ---------------------------------------------------------------- SDR

/// Registro SDR: puntos y valores del ancho de cada versión.
fn sdr(tipo: &str, puntos: &[&str], valores: &[&str], codigo: &str, sdr33: bool) -> String {
    let (p, v) = if sdr33 { (16, 16) } else { (4, 10) };
    let mut s = tipo.to_owned();
    for x in puntos {
        s.push_str(&format!("{x:0>p$}"));
    }
    for x in valores {
        s.push_str(&format!("{x:<v$}"));
    }
    s + &format!("{codigo:<16}\n")
}

fn cabecera(sdr33: bool, unidades: &str) -> String {
    let version = if sdr33 { "SDR33 V04-04.02" } else { "SDR20V03-05" };
    format!("00NM{version:<16}0000{:<16}{unidades}\n", "23-Dic-26 10:00")
}

#[test]
fn sdr_a_mano() {
    for s33 in [true, false] {
        let t = [
            cabecera(s33, "111111"),
            "10NMOBRA            121111\n".to_owned(),
            sdr("02KI", &["1"], &["1000.000", "2000.000", "100.000", "1.500"], "", s33),
            sdr("03NM", &[], &["1.300"], "", s33),
            // Atrás: acimut 45° con el círculo en 10°, así que se suman 35°.
            sdr("07KI", &["1", "2"], &["45.0000", "10.0000"], "", s33),
            sdr("09F1", &["1", "3"], &["50.000", "90.0000", "55.0000"], "ARBOL", s33),
            // Reducida: de marca a marca y con acimut; no lleva alturas ni orientación.
            sdr("09MC", &["1", "4"], &["100.000", "60.0000", "180.0000"], "CERCO", s33),
        ]
        .concat();
        let l = leer(&t).unwrap();
        assert_eq!(l.formato, Formato::Sdr);
        let c = calcular(&l, &plano());
        assert!(c.lectura.errores.is_empty() && c.avisos.is_empty(), "{c:#?}");
        cerca(punto(&c, "3"), [1000.0, 2050.0, 100.2], 1e-9);
        cerca(punto(&c, "4"), [1000.0 - 86.602_540_378, 2000.0, 150.0], 1e-8);
        assert_eq!(c.lectura.puntos[1].codigo, "ARBOL");
    }
}

/// Líneas de un SDR33 publicado en la documentación de Total Open Station.
#[test]
fn sdr_publicado() {
    let t = "00NMSDR33 V04-04.02     00-000-00 00:00 211111\n\
             10NMJOB3            121111\n\
             06NM1.00000000      \n\
             01NM:SET5F V01-00    020078                      31                                0.00000000      \n\
             13PCP.C. mm Applied:-30.000                                     \n\
             02TP        00000031509.97000000    937.27400000    20.05300000     1.50500000      11              \n\
             03NM1.60000000      \n\
             08TP        00000009510.50400000    908.83800000    19.69900000     11              \n\
             08TP        00000010510.40000000    907.75700000    19.48700000     11              \n";
    let l = leer(t).unwrap();
    assert_eq!(l.estaciones[0].altura_instrumento, Some(1.505));
    let c = calcular(&l, &Ajustes::default());
    assert!(c.lectura.errores.is_empty() && c.avisos.is_empty(), "{c:#?}");
    cerca(punto(&c, "31"), [509.97, 937.274, 20.053], 0.0);
    cerca(punto(&c, "9"), [510.504, 908.838, 19.699], 0.0);
    cerca(punto(&c, "10"), [510.4, 907.757, 19.487], 0.0);
    assert_eq!(c.lectura.puntos[1].codigo, "11");
}

#[test]
fn sdr_directa_e_inversa_cancelan_errores() {
    // Error de índice de 0,01° y colimación de 0,02°: cada posición sola se equivoca, el promedio no.
    let t = [
        cabecera(true, "111111"),
        sdr("02KI", &["1"], &["1000", "2000", "100", "1.5"], "", true),
        sdr("03NM", &[], &["1.5"], "", true),
        sdr("07KI", &["1", "2"], &["0", "0"], "", true),
        sdr("09F1", &["1", "3"], &["100", "80.01", "90.02"], "", true),
        sdr("09F2", &["1", "3"], &["100", "280.01", "269.98"], "", true),
    ]
    .concat();
    let c = calcular(&leer(&t).unwrap(), &plano());
    // 100 · sen 80° y 100 · cos 80°
    cerca(punto(&c, "3"), [1000.0, 2_098.480_775_301, 117.364_817_767], 1e-8);
}

#[test]
fn sdr_horizonte_gones_y_factor() {
    let t = [
        cabecera(true, "211111"),
        format!("01KI:{:<16}{:<6}{:<16}{:<6}12\n", "SET", "1", "SET", "1"),
        sdr("06NM", &[], &["0.9996"], "", true),
        sdr("02KI", &["1"], &["1000", "2000", "100", "1.5"], "", true),
        sdr("03NM", &[], &["1.5"], "", true),
        sdr("07KI", &["1", "2"], &["0", "0"], "", true),
        // Vertical desde el horizonte: 100/3 gon son 30°. La inversa del mismo punto es 200 − 100/3.
        sdr("09F1", &["1", "3"], &["100", "33.33333333", "100"], "", true),
        sdr("09F2", &["1", "3"], &["100", "166.66666667", "300"], "", true),
    ]
    .concat();
    let c = calcular(&leer(&t).unwrap(), &plano());
    cerca(punto(&c, "3"), [1000.0, 2000.0 + 86.602_540_378 * 0.9996, 150.0], 1e-7);
}

#[test]
fn sdr_poligonal_con_estacion_medida_y_control() {
    // La 2 sale de la 1, y desde la 2 se controla el punto 9, que era dato.
    let t = [
        cabecera(true, "111111"),
        sdr("08KI", &["9"], &["1100", "2100", "100"], "", true),
        sdr("02KI", &["1"], &["1000", "2000", "100", "1.5"], "", true),
        sdr("03NM", &[], &["1.5"], "", true),
        sdr("07KI", &["1", "9"], &["", "200"], "", true),
        sdr("09F1", &["1", "9"], &["", "90", "200"], "", true),
        sdr("09F1", &["1", "2"], &["100", "90", "155"], "", true),
    ]
    .concat();
    let mut l = leer(&t).unwrap();
    let mut e2 = Estacion::nueva(20, "2");
    e2.altura_instrumento = Some(1.5);
    e2.orientacion = Orientacion::Referencia {
        punto: "1".to_owned(),
        acimut: None,
        circulo: Some(0.0),
    };
    let mut v = Visual::nueva(21, "9");
    // Desde 2 (1100, 2000): atrás al sur, así que el este es 270° de círculo.
    (v.circulo, v.cenital, v.altura_prisma) = (Some(270.0), Some(90.0), Some(1.5));
    v.distancia = Some(Distancia::Inclinada(100.2));
    e2.visuales.push(v);
    // Primero en la lista: el orden del archivo no importa.
    l.estaciones.insert(0, e2);
    let c = calcular(&l, &plano());
    assert!(c.lectura.errores.is_empty(), "{c:#?}");
    cerca(punto(&c, "2"), [1100.0, 2000.0, 100.0], 1e-9);
    cerca(punto(&c, "9"), [1100.0, 2100.0, 100.0], 0.0);
    assert!(avisa(&c, "difiere 0,200 m"), "{:?}", c.avisos);
}

#[test]
fn sdr_rechaza_lo_que_no_entiende() {
    assert!(leer(&cabecera(true, "121111")).unwrap_err().contains("pies"));
    assert!(leer("00NMSDR99 V01\n").unwrap_err().contains("SDR99"));
    let t = [
        cabecera(true, "111111"),
        sdr("09F1", &["1", "3"], &["100", "90", "0"], "", true),
        sdr("08KI", &["5"], &["1x0", "90", "0"], "", true),
        "12XX\n".to_owned(),
    ]
    .concat();
    let l = leer(&t).unwrap();
    assert_eq!(l.errores.iter().map(|e| e.0).collect::<Vec<_>>(), [2, 3], "{l:?}");
    assert!(l.avisos.iter().any(|a| a.0 == 4));
}

// ---------------------------------------------------------------- JobXML

fn jobxml(libreta: &str, reducciones: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?>\n<JOBFile jobName=\"OBRA\" version=\"5.2\">\n<FieldBook>\n\
         <StationRecord ID=\"S1\"><StationName>E1</StationName><TheodoliteHeight>1.5</TheodoliteHeight>\
         <ScaleFactor></ScaleFactor><AtmosphereID>A1</AtmosphereID></StationRecord>\n\
         <AtmosphereRecord ID=\"A1\"><PPM>20</PPM></AtmosphereRecord>\n\
         <TargetRecord ID=\"T1\"><PrismConstant>-0.03</PrismConstant><TargetHeight>1.3</TargetHeight></TargetRecord>\n\
         {libreta}</FieldBook>\n<Reductions>{reducciones}</Reductions>\n</JOBFile>\n"
    )
}

fn grilla(n: f64, e: f64, z: f64) -> String {
    format!("<Grid><North>{n}</North><East>{e}</East><Elevation>{z}</Elevation></Grid>")
}

fn tiro(nombre: &str, circulo: &str, extra: &str) -> String {
    format!(
        "<PointRecord ID=\"p{nombre}\"><Name>{nombre}</Name><Code>A&amp;B</Code><Deleted>false</Deleted>\
         <StationID>S1</StationID><BackBearingID>B1</BackBearingID><TargetID>T1</TargetID>{circulo}{extra}</PointRecord>\n"
    )
}

fn circulo(cara: &str, h: f64, v: f64, d: &str) -> String {
    format!(
        "<Circle><HorizontalCircle>{h}</HorizontalCircle><VerticalCircle>{v}</VerticalCircle>\
         <EDMDistance>{d}</EDMDistance><Face>{cara}</Face></Circle>"
    )
}

const ATRAS: &str = "<BackBearingRecord ID=\"B1\"><Station>E1</Station><BackSight>R</BackSight>\
    <Face1HorizontalCircle>10</Face1HorizontalCircle><Face2HorizontalCircle/><OrientationCorrection/></BackBearingRecord>\n";

fn ingresados() -> String {
    let p = |n: &str, g: String| {
        format!(
            "<PointRecord ID=\"k{n}\"><Name>{n}</Name><Code/><Method>Coordinates</Method>\
             <SurveyMethod>KeyedIn</SurveyMethod><Deleted>false</Deleted>{g}</PointRecord>\n"
        )
    };
    // La referencia está al nordeste: acimut 45°.
    p("E1", grilla(1000.0, 2000.0, 100.0)) + &p("R", grilla(1100.0, 2100.0, 100.0))
}

/// Distancia guardada para que, con 20 ppm y −30 mm de prisma, dé `d`.
fn cruda(d: f64) -> String {
    format!("{:.9}", (d + 0.03) / 1.000_02)
}

#[test]
fn jobxml_a_mano() {
    let libreta = ingresados()
        + ATRAS
        + &tiro("1", &circulo("Face1", 55.0, 90.0, &cruda(50.0)), "")
        + &tiro("2", &circulo("Face2", 325.0, 300.0, &cruda(100.0)), "")
        // Promedio de vueltas: ángulo desde la referencia. Repite el 1 y es el único dato del 3.
        + &tiro("1", "<MTA><HorizontalCircle>45</HorizontalCircle><VerticalCircle>90</VerticalCircle><EDMDistance>9</EDMDistance></MTA>", "")
        + &tiro("3", &format!("<MTA><HorizontalCircle>45</HorizontalCircle><VerticalCircle>90</VerticalCircle><EDMDistance>{}</EDMDistance></MTA>", cruda(10.0)), "")
        + &tiro("9", &circulo("Face1", 0.0, 90.0, "10"), "").replace("false", "true");
    let l = leer(&jobxml(&libreta, "")).unwrap();
    assert_eq!(l.formato, Formato::JobXml);
    let c = calcular(&l, &plano());
    assert!(c.lectura.errores.is_empty(), "{c:#?}");
    cerca(punto(&c, "1"), [1000.0, 2050.0, 100.2], 1e-7);
    // Inversa 325°/300° es directa 145°/60°: con +35° queda acimut 180°.
    cerca(punto(&c, "2"), [1000.0 - 86.602_540_378, 2000.0, 150.2], 1e-7);
    cerca(punto(&c, "3"), [1000.0, 2010.0, 100.2], 1e-7);
    let uno = c.lectura.puntos.iter().find(|p| p.nombre == "1").unwrap();
    assert_eq!((uno.codigo.as_str(), uno.linea), ("A&B", 10));
    assert_eq!(c.lectura.puntos.len(), 5);
    assert!(avisa(&c, "1 puntos borrados"));
}

#[test]
fn jobxml_orientacion_y_factor_del_equipo() {
    let atras = ATRAS.replace(
        "<OrientationCorrection/>",
        "<OrientationCorrection>35</OrientationCorrection>",
    );
    let atras_visual = tiro(
        "X",
        &circulo("Face1", 55.0, 90.0, &cruda(50.0)),
        "<Classification>BackSight</Classification>",
    );
    let libreta = ingresados() + &atras + &tiro("1", &circulo("Face1", 55.0, 90.0, &cruda(50.0)), "") + &atras_visual;
    let t = jobxml(&libreta, "").replace("<ScaleFactor>", "<ScaleFactor>1.001");
    let c = calcular(&leer(&t).unwrap(), &plano());
    cerca(punto(&c, "1"), [1000.0, 2050.05, 100.2], 1e-7);
    cerca(punto(&c, "X"), [1000.0, 2050.0, 100.2], 1e-7);
}

#[test]
fn jobxml_coordenadas_del_equipo() {
    let equipo = |e: f64| grilla(1000.0, e, 100.2).replace("Grid", "ComputedGrid");
    let c55 = circulo("Face1", 55.0, 90.0, &cruda(50.0));
    let libreta = ingresados()
        + ATRAS
        + &tiro("1", &c55, &equipo(2050.08))
        + &tiro(
            "2",
            &c55,
            &(equipo(2051.0) + "<DistanceOffset><Direction>Right</Direction><Distance>1</Distance></DistanceOffset>"),
        )
        + &tiro("3", &c55, "<DistanceOffset><Distance>1</Distance></DistanceOffset>")
        + "<PointRecord ID=\"g\"><Name>GPS</Name><Deleted>false</Deleted></PointRecord>\n\
           <PointRecord ID=\"h\"><Name>PERDIDO</Name><Deleted>false</Deleted></PointRecord>\n";
    let reducidos = format!("<Point><Name>GPS</Name><Code/>{}</Point>", grilla(1.0, 2.0, 3.0));
    let c = calcular(&leer(&jobxml(&libreta, &reducidos)).unwrap(), &plano());
    cerca(punto(&c, "1"), [1000.0, 2050.0, 100.2], 1e-7);
    cerca(punto(&c, "2"), [1000.0, 2051.0, 100.2], 0.0);
    cerca(punto(&c, "GPS"), [1.0, 2.0, 3.0], 0.0);
    assert!(
        avisa(&c, "0,080 m") && avisa(&c, "coordenadas del equipo"),
        "{:?}",
        c.avisos
    );
    let e = &c.lectura.errores;
    assert!(
        e.len() == 2 && e[0].1.contains("desplazamiento") && e[1].1.contains("PERDIDO"),
        "{e:?}"
    );
}

#[test]
fn jobxml_danado() {
    let t = jobxml(&ingresados(), "");
    assert!(
        leer(t.split_once("</Reductions>").unwrap().0)
            .unwrap_err()
            .contains("cortado")
    );
    assert!(leer(&t.replace("</North>", "</Nort>")).unwrap_err().contains("línea 7"));
}

// ---------------------------------------------------------------- Cálculo

/// Contra la geometría exacta en una Tierra esférica, sin refracción. Las fórmulas del cálculo son la
/// aproximación habitual; acá la distancia y el cenital salen de vectores.
#[test]
fn curvatura_contra_la_esfera() {
    let r = 6.378e6_f64;
    for (arco, desnivel) in [(100.0_f64, 5.0_f64), (500.0, 80.0), (1000.0, -150.0), (2000.0, 30.0)] {
        let (h0, h1) = (101.5, 101.5 + desnivel);
        let a = arco / r;
        // Eje vertical en la estación; el punto queda a un ángulo `a` desde el centro.
        let (x, z) = ((r + h1) * a.sin(), (r + h1) * a.cos() - (r + h0));
        let mut e = Estacion::nueva(1, "E");
        e.coordenadas = Some(Coordenadas {
            norte: 0.0,
            este: 0.0,
            cota: Some(100.0),
        });
        e.altura_instrumento = Some(1.5);
        let mut v = Visual::nueva(2, "P");
        (v.circulo, v.altura_prisma) = (Some(0.0), Some(0.0));
        v.cenital = Some(x.atan2(z).to_degrees());
        v.distancia = Some(Distancia::Inclinada(x.hypot(z)));
        e.visuales.push(v);
        let l = Levantamiento {
            formato: Formato::Gsi,
            estaciones: vec![e],
            conocidos: vec![],
            errores: vec![],
            avisos: vec![],
        };
        let sin_refraccion = Ajustes {
            refraccion: Some(0.0),
            ..Ajustes::default()
        };
        // La horizontal queda a la altura del instrumento, no al nivel cero de la esfera.
        let horizontal = arco * (r + h0) / r;
        cerca(punto(&calcular(&l, &sin_refraccion), "P"), [horizontal, 0.0, h1], 1e-3);
    }
}

#[test]
fn repetidos_que_no_coinciden_quedan_separados() {
    let m = |d| [("110001", "7"), ("21.324", "0"), ("22.324", "9000000"), ("31..00", d)];
    let (a, b, lejos) = (m("50000"), m("50010"), m("80000"));
    let juntos = calcular(&leer(&gsi(&[ESTACION, &a, &b], 8)).unwrap(), &plano());
    cerca(punto(&juntos, "7"), [1050.005, 2000.0, 100.2], 1e-9);
    let c = calcular(&leer(&gsi(&[ESTACION, &a, &lejos], 8)).unwrap(), &plano());
    assert_eq!(c.lectura.puntos.iter().filter(|p| p.nombre == "7").count(), 2);
    assert!(avisa(&c, "no coincide"));
}

#[test]
fn faltan_datos_de_la_estacion() {
    let t = gsi(
        &[&[
            ("110002", "1"),
            ("21.324", "0"),
            ("22.324", "9000000"),
            ("31..00", "50000"),
        ]],
        8,
    );
    let c = calcular(&leer(&t).unwrap(), &plano());
    assert!(
        c.lectura.puntos.is_empty() && c.lectura.errores[0].1.contains("estación antes"),
        "{c:?}"
    );
    // Sin altura de prisma no se inventa una cota.
    let sin_prisma: Vec<_> = ESTACION.iter().copied().filter(|p| !p.0.starts_with("87")).collect();
    let t = gsi(
        &[
            &sin_prisma,
            &[
                ("110002", "1"),
                ("21.324", "0"),
                ("22.324", "9000000"),
                ("31..00", "50000"),
            ],
        ],
        8,
    );
    let c = calcular(&leer(&t).unwrap(), &plano());
    assert!(c.lectura.errores[0].1.contains("no tiene cota"), "{c:?}");
}

#[test]
fn reconoce_el_formato() {
    assert_eq!(reconocer("1,7240112.250,435102.500,104.400\n"), None);
    assert_eq!(reconocer("<LandXML></LandXML>"), None);
    assert_eq!(reconocer(""), None);
    // Muestras publicadas en la ayuda de AutoCAD Map 3D.
    assert_eq!(
        reconocer("410001+00130027 42....+00001810 43....+00000010 \n"),
        Some(Formato::Gsi)
    );
    assert_eq!(
        reconocer("*410000+0000000000070403 42....+0000000000001400 \n"),
        Some(Formato::Gsi)
    );
    assert!(leer("hola").is_err());
}

/// Un archivo cortado o con basura en cualquier lugar da un resultado o un error, nunca un pánico.
#[test]
fn archivos_rotos() {
    let g = gsi(
        &[
            ESTACION,
            &[
                ("110002", "1"),
                ("21.324", "0"),
                ("22.324", "9000000"),
                ("31..00", "50000"),
            ],
        ],
        8,
    );
    let s = cabecera(true, "111111") + &sdr("02KI", &["1"], &["1000", "2000", "100", "1.5"], "ñandú", true);
    let x = jobxml(
        &(ingresados() + ATRAS + &tiro("1", &circulo("Face1", 5.0, 90.0, "5"), "")),
        "",
    );
    for t in [g, s, x] {
        let letras: Vec<char> = t.chars().collect();
        for i in 0..letras.len() {
            let mut roto = letras.clone();
            roto[i] = 'ñ';
            for t in [roto.iter().collect::<String>(), letras[..i].iter().collect()] {
                if let Ok(l) = leer(&t) {
                    calcular(&l, &Ajustes::default());
                }
            }
        }
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later
//! Archivos como los que entregan distintos equipos. Las coordenadas son inventadas.
#![allow(clippy::unwrap_used)]

use anahi_formato::texto::{
    Ajuste, Longitud, Rol, Separador, detectar, leer, numero, partir, perfil_a_linea, perfil_de_linea,
};
use anahi_formato::{Lectura, PuntoLeido, decodificar, landxml};

/// Detecta, lee y comprueba que los dos primeros puntos sean siempre los mismos.
fn comprobar(texto: &str, separador: Separador, decimal_coma: bool, orden_seguro: bool) -> Lectura {
    let d = detectar(texto);
    assert_eq!(
        (d.ajuste.separador, d.ajuste.decimal_coma),
        (separador, decimal_coma),
        "{texto}"
    );
    assert_eq!(d.orden_seguro, orden_seguro, "{texto}");
    let l = leer(texto, &d.ajuste).unwrap();
    let v: Vec<_> = l.puntos.iter().take(2).map(|p| (p.norte, p.este, p.cota)).collect();
    assert_eq!(
        v,
        [(7240112.25, 435102.5, 104.4), (7240120.0, 435110.125, 104.655)],
        "{texto}"
    );
    l
}

#[test]
fn separadores_y_decimales() {
    use Separador::*;
    comprobar(
        "1,7240112.250,435102.500,104.400,TN\n2,7240120.000,435110.125,104.655,TN\n",
        Coma,
        false,
        true,
    );
    comprobar(
        "1;7240112,250;435102,500;104,400;TN\n2;7240120,000;435110,125;104,655;TN\n",
        PuntoYComa,
        true,
        true,
    );
    comprobar(
        "1\t7240112.250\t435102.500\t104.400\tTN\r\n2\t7240120\t435110.125\t104.655\r\n",
        Tabulacion,
        false,
        true,
    );
    comprobar(
        "  1   7240112.250  435102.500   104.400  TN  \n  2   7240120.000  435110.125   104.655\n",
        Espacios,
        false,
        true,
    );
    comprobar(
        "1 7240112,250 435102,500 104,400\n2 7240120,000 435110,125 104,655\n",
        Espacios,
        true,
        true,
    );
    // Coma seguida de espacio: las dos particiones dan números, pero solo una deja las celdas limpias.
    comprobar(
        "1, 7240112.250, 435102.500, 104.400\n2, 7240120.0, 435110.125, 104.655\n",
        Coma,
        false,
        true,
    );
    // Miles con punto y decimales con coma, como sale de una planilla en español.
    comprobar(
        "1;7.240.112,250;435.102,500;104,400\n2;7.240.120,000;435.110,125;104,655\n",
        PuntoYComa,
        true,
        true,
    );
    comprobar(
        "1,\"7,240,112.250\",\"435,102.500\",104.400\n2,\"7,240,120.0\",\"435,110.125\",104.655\n",
        Coma,
        false,
        true,
    );
}

#[test]
fn orden_de_columnas() {
    use Separador::*;
    let l = comprobar(
        "A1,435102.5,7240112.25,104.4,ARBOL\nA2,435110.125,7240120,104.655,\n",
        Coma,
        false,
        true,
    );
    assert_eq!(
        (l.puntos[0].nombre.as_str(), l.puntos[0].codigo.as_str()),
        ("A1", "ARBOL")
    );
    // Sin número de punto: se numera en orden.
    let l = comprobar(
        "7240112.25 435102.5 104.4\n7240120 435110.125 104.655\n",
        Espacios,
        false,
        true,
    );
    assert_eq!(l.puntos[1].nombre, "2");
}

#[test]
fn encabezados() {
    use Separador::*;
    let cuerpo = "1;104,4;435102,5;7240112,25;TN\n2;104,655;435110,125;7240120;TN\n";
    for cabeza in [
        "Punto;Cota;Este;Norte;Descripción",
        "N;Z;X;Y;Código",
        "Obra: Ruta 1\n\nPt;Elevation;Easting;Northing;Code",
        "Nº;Cota (m);Este (X);Norte (Y);Obs.",
    ] {
        let l = comprobar(&format!("{cabeza}\n{cuerpo}"), PuntoYComa, true, true);
        assert_eq!(l.puntos.len(), 2, "{cabeza}");
        assert_eq!(
            (l.puntos[1].nombre.as_str(), l.puntos[1].codigo.as_str()),
            ("2", "TN"),
            "{cabeza}"
        );
    }
}

#[test]
fn coordenadas_locales_avisan_que_el_orden_no_es_seguro() {
    let d = detectar("1,1000.000,2000.000,100.000,E1\n2,1010.500,2003.250,100.350,E2\n");
    assert!(!d.orden_seguro);
    assert_eq!(
        d.ajuste.columnas,
        [Rol::Punto, Rol::Norte, Rol::Este, Rol::Cota, Rol::Codigo]
    );
}

#[test]
fn las_filas_malas_se_informan_con_su_linea() {
    let t =
        "P,N,E,Z,D\n1,7240112.25,435102.5,104.4,TN\n2,7240112.25,435102.5,,TN\n\n3,7240x,435102.5,104\n4,7240112.25\n";
    let l = leer(t, &detectar(t).ajuste).unwrap();
    assert_eq!(l.puntos.len(), 1);
    assert_eq!(
        l.errores,
        [
            (3, "Sin cota".to_owned()),
            (5, "Norte ilegible: «7240x»".to_owned()),
            (6, "Sin este".to_owned())
        ]
    );
}

#[test]
fn un_numero_dudoso_se_rechaza() {
    assert_eq!(numero("104,400", true), Some(104.4));
    assert_eq!(numero("435.102", true), None);
    assert_eq!(numero("7.240.112", true), Some(7_240_112.0));
    assert_eq!(numero("1.250,50", true), Some(1250.5));
    assert_eq!(numero("-3.5", false), Some(-3.5));
    assert_eq!(numero("+.5", false), Some(0.5));
    for malo in [
        "", "-", ".", "1e5", "NaN", "inf", "1.2.3", "12,34.5", "1 2", "--1", "0x10",
    ] {
        assert_eq!(numero(malo, false), None, "{malo}");
    }
}

#[test]
fn comillas() {
    assert_eq!(
        partir("1,\"casa, esquina\",\"5\"\" caño\"", Separador::Coma),
        ["1", "casa, esquina", "5\" caño"]
    );
}

#[test]
fn codificaciones() {
    let esperado = "1;caño";
    assert_eq!(decodificar("\u{feff}1;caño".as_bytes()), esperado);
    assert_eq!(decodificar(b"1;ca\xF1o"), esperado);
    let le: Vec<u8> = [0xFF, 0xFE]
        .into_iter()
        .chain(esperado.encode_utf16().flat_map(u16::to_le_bytes))
        .collect();
    assert_eq!(decodificar(&le), esperado);
}

#[test]
fn landxml_en_metros() {
    let t = r#"<?xml version="1.0"?><LandXML xmlns="http://www.landxml.org/schema/LandXML-1.2" version="1.2">
      <Units><Metric linearUnit="meter"/></Units><CgPoints>
      <CgPoint name="1" code="TN">7240112.25 435102.5 104.4</CgPoint>
      <CgPoint name="P&amp;2" desc="poste">7240120 435110.125 104.655</CgPoint>
      <CgPoint name="3">7240120 435110.125</CgPoint></CgPoints></LandXML>"#;
    assert!(landxml::es_landxml(t));
    let l = landxml::leer(t).unwrap();
    assert_eq!(l.puntos.len(), 2);
    assert_eq!(
        (l.puntos[1].nombre.as_str(), l.puntos[1].codigo.as_str()),
        ("P&2", "poste")
    );
    assert_eq!(
        (l.puntos[1].norte, l.puntos[1].este, l.puntos[1].cota),
        (7240120.0, 435110.125, 104.655)
    );
    assert_eq!(l.errores, [(3, "El punto 3 no tiene cota".to_owned())]);
    assert!(landxml::leer(&t.replace("Metric", "Imperial")).is_err());
    let pies = t.replace("Metric", "Imperial").replace("\"meter\"", "\"USSurveyFoot\"");
    let (m, p) = (landxml::leer(t).unwrap(), landxml::leer(&pies).unwrap());
    assert_eq!((m.pasado_de, p.pasado_de), (None, Some(Longitud::PiesUs)));
    assert!((p.puntos[0].norte - m.puntos[0].norte * 1200.0 / 3937.0).abs() < 1e-6);
    assert!(landxml::leer("<LandXML></LandXML>").is_err());
    assert!(landxml::leer("<LandXML><CgPoint>1 2 3</X></LandXML>").is_err());
}

#[test]
fn el_perfil_vuelve_igual() {
    let a = Ajuste {
        separador: Separador::Tabulacion,
        decimal_coma: true,
        encabezado: 3,
        columnas: vec![Rol::Punto, Rol::Ignorar, Rol::Este, Rol::Norte, Rol::Cota, Rol::Codigo],
        unidad: Longitud::PiesUs,
    };
    assert_eq!(
        perfil_de_linea(&perfil_a_linea("Estación\tobra", &a)),
        Some(("Estación obra".to_owned(), a))
    );
    assert_eq!(perfil_de_linea("roto"), None);
}

#[test]
fn basura_no_cierra_el_programa() {
    // Bytes deterministas: ninguna entrada puede hacer que el lector falle con un pánico.
    let mut n: u64 = 1;
    for _ in 0..3000 {
        let datos: Vec<u8> = (0..60)
            .map(|_| {
                n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                b"0123456789.,;\t \"-+\nNEZ<>/\xF1"[(n >> 40) as usize % 26]
            })
            .collect();
        let t = decodificar(&datos);
        let _ = leer(&t, &detectar(&t).ajuste);
        let _ = landxml::leer(&t);
    }
}

#[test]
fn landxml_con_superficie_ida_y_vuelta() {
    let p = |nombre: &str, norte: f64, este: f64, cota: f64, codigo: &str| PuntoLeido {
        linea: 0,
        nombre: nombre.to_owned(),
        norte,
        este,
        cota,
        codigo: codigo.to_owned(),
    };
    // El 9 no está en la superficie; hay dos «1» y un código con signos de XML.
    let puntos = [
        p("1", 7_240_000.1, 435_000.123_456_789, 100.0, "<TN & \"B\">"),
        p("1", 7_240_010.0, 435_000.3, 101.5, ""),
        p("3", 7_240_010.0, 435_020.7, 99.25, "TN"),
        p("9", 7_240_050.0, 435_050.0, 98.0, "BM"),
    ];
    let vertices: Vec<[f64; 3]> = puntos[..3].iter().map(|p| [p.norte, p.este, p.cota]).collect();
    let sup = |nombre| landxml::Superficie {
        nombre,
        vertices: vertices.clone(),
        caras: vec![[0, 2, 1]],
    };
    let t = landxml::escribir(
        "Obra «A&B»",
        "UTM 21S",
        puntos.iter(),
        &[sup("Terreno"), sup("Final")],
        &[],
        &[],
        (&[], &[]),
        ["2026-12-23", "19:00:00"],
    );
    let l = landxml::leer(&t).unwrap();
    let s = l.superficie.unwrap();
    assert_eq!(
        (s.nombre.as_str(), &s.caras[..], s.otras),
        ("Terreno", &[[0, 2, 1]][..], 1)
    );
    assert!(l.errores.is_empty());
    for (a, b) in l.puntos.iter().zip(&puntos) {
        assert_eq!(
            (a.norte, a.este, a.cota, &a.codigo),
            (b.norte, b.este, b.cota, &b.codigo)
        );
    }
    assert_eq!(
        l.puntos.iter().map(|p| p.nombre.as_str()).collect::<Vec<_>>(),
        ["1", "1_2", "3", "9"]
    );
    // Una cara invisible no es terreno y una con un vértice que falta es un error.
    let sin = landxml::leer(&t.replace("<F>", "<F i=\"1\">")).unwrap();
    assert!(sin.superficie.is_none() && sin.puntos.len() == 4);
    assert!(
        landxml::leer(&t.replace("<F>1 3 2", "<F>1 3 8"))
            .unwrap_err()
            .contains("«8»")
    );
}

// SPDX-License-Identifier: GPL-3.0-or-later
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::PI;

use anahi_dxf::Coordenada;
use anahi_dxf::escribir::Dibujo;
use anahi_dxf::leer::{self, Unidad};
use anahi_dxf::obra::{self, Curva, Obra, Punto};
use anahi_dxf::terreno::{self, Uso};
use dxf::entities::EntityType;

fn c(norte: f64, este: f64, cota: f64) -> Coordenada {
    Coordenada::nueva(norte, este, cota)
}

/// Obra en UTM 21S, con decimales que no son exactos en binario.
fn ejemplo() -> Obra {
    let base = |n: f64, e: f64, z: f64| c(7_184_350.123 + n, 435_102.457 + e, 102.3 + z);
    let cuadrado = |r: f64, z: f64| vec![base(-r, -r, z), base(-r, r, z), base(r, r, z), base(r, -r, z)];
    let mut anillo = cuadrado(20.0, 0.2);
    anillo.push(anillo[0]);
    Obra {
        banquetas: Vec::new(),
        redes: Vec::new(),
        tablas: obra::Tablas::default(),
        ejes: Vec::new(),
        lotes: Vec::new(),
        bordes: Vec::new(),
        progresivas: Vec::new(),
        curvas: vec![
            Curva {
                maestra: true,
                tramos: vec![anillo],
            },
            Curva {
                maestra: false,
                tramos: vec![vec![base(0.1, 0.2, 1.2), base(0.3, 9.7, 1.2)]],
            },
        ],
        triangulos: vec![[base(0.0, 0.0, 0.1), base(0.0, 7.7, 0.7), base(3.3, 0.0, -0.9)]],
        plataformas: vec![cuadrado(5.0, 1.0)],
        pie_corte: vec![vec![base(8.0, 0.0, 3.0), base(8.0, 4.0, 3.1)]],
        pie_relleno: vec![vec![base(-8.0, 0.0, -3.0), base(-8.0, 4.0, -3.1)]],
        breaklines: vec![vec![base(1.0, 1.0, 1.0), base(2.0, 2.0, 2.0), base(3.0, 1.0, 2.5)]],
        contornos: vec![cuadrado(30.0, 0.0)],
        huecos: vec![cuadrado(1.0, 0.0)],
        puntos: vec![Punto {
            lugar: base(4.4, 5.5, 6.6),
            nombre: "P-1".to_owned(),
            codigo: "Árbol ñandú ≥ 30 ^ cm".to_owned(),
        }],
        altura_texto: 0.5,
    }
}

/// Cierre de la 1.19: otra biblioteca lee las mismas coordenadas, bit a bit, en las mismas capas.
#[test]
fn otra_biblioteca_lee_lo_mismo() {
    let o = ejemplo();
    let bytes = o.dibujo().unwrap().a_dxf().unwrap();
    let ajeno = dxf::Drawing::load(&mut bytes.as_slice()).unwrap();
    let de = |p: &dxf::Point| c(p.y, p.x, p.z);

    let mut lineas = Vec::new();
    let (mut caras, mut puntos, mut textos) = (Vec::new(), Vec::new(), Vec::new());
    for e in ajeno.entities() {
        let capa = e.common.layer.clone();
        match &e.specific {
            EntityType::Polyline(p) => {
                assert!(p.is_3d_polyline());
                let v: Vec<_> = p.vertices().map(|v| de(&v.location)).collect();
                lineas.push((capa, v, p.is_closed()));
            }
            EntityType::Face3D(f) => {
                assert_eq!(f.third_corner, f.fourth_corner);
                caras.push((capa, [&f.first_corner, &f.second_corner, &f.third_corner].map(de)));
            }
            EntityType::ModelPoint(p) => puntos.push((capa, de(&p.location))),
            EntityType::Text(t) => textos.push((capa, t.value.clone(), t.text_height)),
            otro => panic!("entidad inesperada: {otro:?}"),
        }
    }
    let linea = |capa: &str, v: &[Coordenada], cerrada| (capa.to_owned(), v.to_vec(), cerrada);
    assert_eq!(
        lineas,
        [
            linea(obra::CURVAS_MAESTRAS, &o.curvas[0].tramos[0][..4], true),
            linea(obra::CURVAS, &o.curvas[1].tramos[0], false),
            linea(obra::PLATAFORMAS, &o.plataformas[0], true),
            linea(obra::PIE_CORTE, &o.pie_corte[0], false),
            linea(obra::PIE_RELLENO, &o.pie_relleno[0], false),
            linea(obra::BREAKLINES, &o.breaklines[0], false),
            linea(obra::CONTORNOS, &o.contornos[0], true),
            linea(obra::HUECOS, &o.huecos[0], true),
        ]
    );
    assert_eq!(caras, [(obra::TRIANGULOS.to_owned(), o.triangulos[0])]);
    assert_eq!(puntos, [(obra::PUNTOS.to_owned(), o.puntos[0].lugar)]);
    let texto = |capa: &str, t: &str| (capa.to_owned(), t.to_owned(), 0.5);
    assert_eq!(
        textos[..3],
        [
            texto(obra::CURVAS_COTA, "102,5"),
            texto(obra::PUNTOS_NOMBRE, "P-1"),
            texto(obra::PUNTOS_COTA, "108,9"),
        ]
    );
    assert_eq!(textos[3].0, obra::PUNTOS_CODIGO);

    assert_eq!(ajeno.header.default_drawing_units, dxf::enums::Units::Meters);
    let capa = ajeno.layers().find(|l| l.name == obra::PIE_CORTE).unwrap();
    assert_eq!(capa.color.index(), Some(1));
}

/// Al abrirlo se ven las curvas y lo proyectado; triángulos y puntos van completos pero apagados.
#[test]
fn abre_sin_que_los_puntos_tapen_el_plano() {
    let mut o = ejemplo();
    let ajeno = |o: &Obra| dxf::Drawing::load(&mut o.dibujo().unwrap().a_dxf().unwrap().as_slice()).unwrap();
    let apagadas = |d: &dxf::Drawing| -> Vec<String> {
        let mut v: Vec<_> = (d.layers().filter(|l| !l.is_layer_on))
            .map(|l| l.name.clone())
            .collect();
        v.sort();
        v
    };
    let d = ajeno(&o);
    assert_eq!(d.header.point_display_size, o.altura_texto);
    assert_eq!(
        apagadas(&d),
        [
            obra::PUNTOS,
            obra::PUNTOS_CODIGO,
            obra::PUNTOS_COTA,
            obra::PUNTOS_NOMBRE,
            obra::TRIANGULOS
        ]
    );
    // Solum las vuelve a leer igual.
    let vuelto = leer::leer(&o.dibujo().unwrap().a_dxf().unwrap()).unwrap();
    assert_eq!((vuelto.puntos.len(), vuelto.caras.len()), (1, 1));

    // Sin curvas, los puntos son lo que hay para ver.
    o.curvas.clear();
    assert!(apagadas(&ajeno(&o)).is_empty());
}

/// Los números de una tabla terminan donde se pidió, para otra biblioteca también.
#[test]
fn las_tablas_se_encolumnan() {
    let celda = |termina: bool| obra::Celda {
        lugar: c(100.0, 50.0, 0.0),
        altura: 0.5,
        texto: "1.234,5".to_owned(),
        termina,
    };
    let o = Obra {
        tablas: obra::Tablas {
            lineas: vec![[c(0.0, 0.0, 0.0), c(0.0, 9.0, 0.0)]],
            textos: vec![celda(false), celda(true)],
        },
        ..Obra::default()
    };
    let bytes = o.dibujo().unwrap().a_dxf().unwrap();
    let ajeno = dxf::Drawing::load(&mut bytes.as_slice()).unwrap();
    let v: Vec<_> = (ajeno.entities())
        .filter_map(|e| match &e.specific {
            EntityType::Text(t) => Some((e.common.layer.clone(), t.clone())),
            _ => None,
        })
        .collect();
    assert!(v.iter().all(|t| t.0 == obra::TABLAS_TEXTO && t.1.value == "1.234,5"));
    assert_eq!((v[0].1.location.x, v[0].1.location.y), (50.0, 100.0));
    let derecha = &v[1].1;
    assert_eq!(
        derecha.horizontal_text_justification,
        dxf::enums::HorizontalTextJustification::Right
    );
    assert_eq!(
        (derecha.second_alignment_point.x, derecha.second_alignment_point.y),
        (50.0, 100.0)
    );
}

#[test]
fn leer_devuelve_lo_escrito() {
    let o = ejemplo();
    let l = leer::leer(&o.dibujo().unwrap().a_dxf().unwrap()).unwrap();
    assert_eq!(l.avisos, []);
    assert_eq!(l.unidad, Unidad::Metros);
    assert_eq!(l.lineas.len(), 8);
    assert_eq!(l.lineas[2].puntos, o.plataformas[0]);
    assert_eq!(l.caras[0].vertices, o.triangulos[0]);
    assert_eq!(l.puntos[0].lugar, o.puntos[0].lugar);
    assert_eq!(l.textos[3].texto, o.puntos[0].codigo);
    let capas = l.capas();
    let pie = capas.iter().find(|r| r.capa == obra::PIE_CORTE).unwrap();
    assert_eq!((pie.lineas, pie.cotas), (1, Some([102.3 + 3.0, 102.3 + 3.1])));
}

#[test]
fn lo_que_no_se_puede_escribir_es_un_error() {
    let mut d = Dibujo::default();
    assert!(d.capa("a/b", [0; 3]).unwrap_err().contains('/'));
    assert!(d.capa(" ", [0; 3]).is_err());
    let capa = d.capa("Cañería", [0; 3]).unwrap();
    assert_eq!(d.capa("CAÑERÍA", [9; 3]).unwrap(), capa);
    d.punto(capa, c(1.0, f64::NAN, 0.0));
    assert!(d.a_dxf().unwrap_err().contains("Cañería"));

    let mut d = Dibujo::default();
    let capa = d.capa("A", [0; 3]).unwrap();
    d.polilinea(capa, vec![c(0.0, 0.0, 0.0)], false);
    assert!(d.a_dxf().is_err());

    // Vacío también es un dibujo válido.
    let vacio = Dibujo::default().a_dxf().unwrap();
    assert_eq!(leer::leer(&vacio).unwrap().lineas, []);
    assert!(dxf::Drawing::load(&mut vacio.as_slice()).is_ok());
}

/// Dibujo mínimo de R12 con las entidades dadas, un renglón por dato.
fn r12(entidades: &str) -> Vec<u8> {
    let e: String = entidades.split_whitespace().map(|s| format!("{s}\n")).collect();
    format!("0\nSECTION\n2\nENTITIES\n{e}0\nENDSEC\n0\nEOF\n").into_bytes()
}

#[test]
fn polilinea_plana_con_cota_arco_y_reflejo() {
    // Semicírculo de radio 10 en sentido antihorario, a cota 105,5.
    let l = leer::leer(&r12(
        "0 LWPOLYLINE 8 Muro 90 2 70 0 38 105.5 10 10 20 0 42 1 10 -10 20 0",
    ))
    .unwrap();
    let p = &l.lineas[0].puntos;
    assert_eq!((p[0], p[p.len() - 1]), (c(0.0, 10.0, 105.5), c(0.0, -10.0, 105.5)));
    assert!(
        p.iter()
            .all(|p| (p.norte.hypot(p.este) - 10.0).abs() < 1e-9 && p.norte >= 0.0)
    );
    // El área con cuerdas se acerca a π·r²/2 en menos que la flecha por el largo del arco.
    let area: f64 = p
        .windows(2)
        .map(|w| (w[0].este * w[1].norte - w[1].este * w[0].norte) / 2.0)
        .sum();
    let falta = 50.0 * PI - area;
    assert!(falta > 0.0 && falta < leer::FLECHA * 10.0 * PI, "{falta}");
    assert!(l.avisos[0].1.contains("cuerdas"));

    // Con curvatura negativa va por el otro lado, y al reflejar cambia el signo del este y la cota.
    let l = leer::leer(&r12(
        "0 LWPOLYLINE 8 M 90 2 38 2 10 10 20 0 42 -1 10 -10 20 0 210 0 220 0 230 -1",
    ))
    .unwrap();
    let p = &l.lineas[0].puntos;
    assert!((p[0].este + 10.0).abs() < 1e-12 && (p[0].cota + 2.0).abs() < 1e-12);
    assert!(p.iter().all(|p| p.norte < 1e-9));

    // Arco de un cuarto de vuelta: el centro está en el origen.
    let b = (PI / 8.0).tan();
    let l = leer::leer(&r12(&format!("0 LWPOLYLINE 8 M 90 2 10 5 20 0 42 {b} 10 0 20 5"))).unwrap();
    assert!(
        l.lineas[0]
            .puntos
            .iter()
            .all(|p| (p.norte.hypot(p.este) - 5.0).abs() < 1e-9)
    );
}

#[test]
fn polilinea_vieja_usa_la_cota_de_la_entidad() {
    let v = "0 VERTEX 8 C 10 1 20 2 30 0 0 VERTEX 8 C 10 3 20 4 30 0 0 SEQEND";
    let l = leer::leer(&r12(&format!("0 POLYLINE 8 C 66 1 70 1 10 0 20 0 30 98.25 {v}"))).unwrap();
    assert_eq!(l.lineas[0].puntos, [c(2.0, 1.0, 98.25), c(4.0, 3.0, 98.25)]);
    assert!(l.lineas[0].cerrada);
}

#[test]
fn avisa_lo_que_no_lee() {
    let l = leer::leer(&r12(
        "0 INSERT 8 A 2 B 10 0 20 0 0 INSERT 8 A 2 B 10 0 20 0 0 SPLINE 8 A \
         0 POINT 8 A 10 abc 20 1 0 POINT 8 A 20 1 0 LINE 8 A 10 0 20 0 11 1 21 1 \
         0 POINT 8 A 67 1 10 0 20 0 0 3DFACE 8 A 10 0 20 0 11 1 21 0 12 1 22 1 13 0 23 1",
    ))
    .unwrap();
    assert_eq!((l.lineas.len(), l.puntos.len(), l.caras.len()), (1, 0, 2));
    let avisos: Vec<&str> = l.avisos.iter().map(|(_, a)| a.as_str()).collect();
    assert_eq!(avisos.len(), 6, "{avisos:#?}");
    for parte in [
        "2 bloques",
        "1 entidades SPLINE",
        "«abc» no es un número (línea",
        "coordenada X",
        "láminas",
        "cuatro lados",
    ] {
        assert!(
            avisos.iter().any(|a| a.contains(parte)),
            "falta «{parte}» en {avisos:#?}"
        );
    }
}

#[test]
fn un_archivo_danado_no_se_abre() {
    let error = |b: &[u8]| leer::leer(b).unwrap_err();
    assert!(error(b"AutoCAD Binary DXF\r\n\x1a\0").contains("binario"));
    assert!(error(b"AC1032\0\0").contains("DWG"));
    assert!(error(b"P1,100,200,3\nP2,1,2,3\n").contains("Línea 1"));
    assert!(error(b"").contains("EOF"));
    assert!(error(&r12("0 POLYLINE 8 A 70 8 0 VERTEX 10 0 20 0 30 0")).contains("SEQEND"));

    // Cortado en cualquier renglón, siempre da error y nunca un dibujo incompleto.
    let bytes = ejemplo().dibujo().unwrap().a_dxf().unwrap();
    let cortes: Vec<usize> = (0..bytes.len()).filter(|i| bytes[*i] == b'\n').collect();
    for i in &cortes[..cortes.len() - 1] {
        assert!(leer::leer(&bytes[..=*i]).is_err(), "cortado en el byte {i}");
    }
}

#[test]
fn windows_1252_y_utf8() {
    let con = |capa: &[u8]| {
        [
            b"0\nSECTION\n2\nENTITIES\n0\nPOINT\n8\n",
            capa,
            b"\n10\n1\n20\n2\n30\n3\n0\nENDSEC\n0\nEOF\n",
        ]
        .concat()
    };
    for capa in [&b"Ca\xF1o \x80"[..], "Caño €".as_bytes(), b"Ca\\U+00F1o \\U+20AC"] {
        assert_eq!(leer::leer(&con(capa)).unwrap().puntos[0].capa, "Caño €");
    }
}

/// Cierre de la 2.8: pirámide de base 40 × 40 m y 10 m de alto, desde sus curvas y la cima.
#[test]
fn una_piramide_se_recupera_desde_sus_curvas() {
    let (norte, este) = (7_184_000.0, 435_000.0);
    let mut d = Dibujo::default();
    let capa = d.capa("Curvas de nivel", [200, 100, 50]).unwrap();
    for k in 0..10 {
        let (r, z) = (20.0 - 2.0 * f64::from(k), 100.0 + f64::from(k));
        let anillo = [(-r, -r), (-r, r), (r, r), (r, -r)].map(|(n, e)| c(norte + n, este + e, z));
        d.polilinea(capa, anillo.to_vec(), true);
    }
    d.punto(capa, c(norte, este, 110.0));
    let l = leer::leer(&d.a_dxf().unwrap()).unwrap();
    let t = terreno::reunir(&l, terreno::proponer);
    assert_eq!((t.breaklines.len(), t.puntos.len(), t.avisos.len()), (10, 1, 0));

    let local = |p: &Coordenada| anahi_geom::Punto {
        x: p.este - este,
        y: p.norte - norte,
        z: p.cota,
    };
    let puntos: Vec<_> = t.puntos.iter().map(local).collect();
    let breaklines: Vec<Vec<_>> = t.breaklines.iter().map(|b| b.iter().map(local).collect()).collect();
    let (tin, cruces) = anahi_geom::Tin::nuevo(&puntos, &breaklines).unwrap();
    assert!(cruces.is_empty());
    // La cota de una pirámide baja con la mayor de las dos distancias al centro.
    for i in -19..20 {
        for j in -19..20 {
            let (x, y) = (f64::from(i) + 0.25, f64::from(j) + 0.4);
            let z = 110.0 - x.abs().max(y.abs()) / 2.0;
            assert!((tin.cota(x, y).unwrap() - z).abs() < 1e-9, "({x}, {y})");
        }
    }
    // Volumen sobre la base: 40 · 40 · 10 / 3.
    let volumen: f64 = tin
        .caras
        .iter()
        .map(|f| {
            let [a, b, c] = f.map(|i| tin.vertices[i]);
            let area = ((b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y)) / 2.0;
            area.abs() * ((a.z + b.z + c.z) / 3.0 - 100.0)
        })
        .sum();
    assert!((volumen - 16_000.0 / 3.0).abs() < 1e-6, "{volumen}");
}

#[test]
fn cada_capa_a_su_uso() {
    for (capa, uso) in [
        ("SOLUM-CURVAS-MAESTRAS", Uso::Curvas),
        ("SOLUM-CURVAS-COTA", Uso::Ignorar),
        ("SOLUM-PIE-CORTE", Uso::Ignorar),
        ("SOLUM-CONTORNOS", Uso::Contorno),
        ("SOLUM-HUECOS", Uso::Hueco),
        ("SOLUM-BREAKLINES", Uso::Breaklines),
        ("SOLUM-PUNTOS", Uso::Puntos),
        ("SOLUM-AGUA-NUDOS", Uso::Ignorar),
        ("SOLUM-CLOACAL-CAMARAS", Uso::Ignorar),
        ("SOLUM-PLUVIAL", Uso::Ignorar),
        ("C-TOPO-CONTOUR", Uso::Curvas),
        ("Muebles", Uso::Ignorar),
    ] {
        assert_eq!(terreno::proponer(capa), uso, "{capa}");
    }
    let l = leer::leer(&ejemplo().dibujo().unwrap().a_dxf().unwrap()).unwrap();
    let t = terreno::reunir(&l, terreno::proponer);
    assert_eq!(
        (t.breaklines.len(), t.contornos.len(), t.huecos.len(), t.puntos.len()),
        (3, 1, 1, 1)
    );
    // El anillo cerrado vuelve a su primer punto.
    assert_eq!(t.breaklines[0].len(), 5);
    assert_eq!(t.breaklines[0][0], t.breaklines[0][4]);
}

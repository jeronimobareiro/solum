// SPDX-License-Identifier: GPL-3.0-or-later
//! El `.slm` vuelve igual, y un archivo dañado o ajeno se rechaza con un mensaje.
#![allow(clippy::unwrap_used)]

use std::io::{Cursor, Read, Write};

use anahi_formato::slm::{
    Ajeno, Caratula, Clase, Comparado, Documento, Edicion, Factores, Fuente, Geoide, Linea, Origen, Plataforma,
    Superficie, Tipo, Vertice, abrir, escribir, guardar, leer,
};
use anahi_formato::{PuntoLeido, texto};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

fn linea(clase: Clase, v: &[([f64; 3], Option<usize>)]) -> Linea {
    Linea {
        clase,
        tipo: Tipo::Normal,
        vertices: v
            .iter()
            .map(|([norte, este, cota], punto)| Vertice {
                norte: *norte,
                este: *este,
                cota: *cota,
                punto: *punto,
            })
            .collect(),
    }
}

fn documento() -> Documento {
    let t = "P,N,E,Z,D\n1,7240112.1,435102.3,104.7,ÁRBOL\n2,7240120.001,435110.125,104.655,TN\n3,7240130,435100,105,\n";
    let ajuste = texto::detectar(t).ajuste;
    Documento {
        sistema: "UTM 21S".to_owned(),
        caratula: Caratula {
            obra: "Loteo «Ñandutí»".to_owned(),
            con_puntos: true,
            ..Caratula::default()
        },
        fuente: Fuente {
            archivo: "obra ñ.csv".to_owned(),
            original: t.as_bytes().to_vec(),
            caras: Vec::new(),
            puntos: texto::leer(t, &ajuste).unwrap().puntos.into(),
            origen: Origen::Texto(ajuste),
            sistema_original: None,
        },
        edicion: Default::default(),
        excluidos: vec![1],
        lineas: vec![
            linea(
                Clase::Breakline,
                &[
                    ([7240112.1, 435102.3, 104.7], Some(0)),
                    ([0.1 + 0.2, 1.0 / 3.0, -0.0], None),
                ],
            ),
            linea(
                Clase::Contorno,
                &[
                    ([1.0, 2.0, 0.0], None),
                    ([3.0, 4.0, 0.0], None),
                    ([5.0, 1.0, 0.0], None),
                ],
            ),
            linea(Clase::Hueco, &[]),
        ],
        superficie: Superficie {
            nombre: "Terreno natural".to_owned(),
            duplicados: "promedio".to_owned(),
            lado_maximo: Some(35.0),
            equidistancia: 0.5,
        },
        plataformas: vec![Plataforma {
            nombre: "P1".to_owned(),
            vertices: vec![
                [7240112.123456789, 435102.1],
                [7240112.1, 435142.1],
                [7240138.1, 435120.0],
            ],
            cota: 109.35,
            talud_corte: 1.0,
            talud_relleno: 1.5,
            caida: None,
            desniveles: Vec::new(),
            franjas: Vec::new(),
            banqueta_corte: None,
            banqueta_relleno: None,
        }],
        factores: Factores {
            esponjamiento: 1.25,
            compactacion: 1.1,
        },
        ejes: Vec::new(),
        lotes: Default::default(),
        redes: Default::default(),
        comparado: None,
        ajeno: Ajeno::default(),
    }
}

/// Rearma el ZIP cambiando el contenido de cada miembro; `None` lo quita.
fn cambiar(b: &[u8], f: impl Fn(&str, Vec<u8>) -> Option<Vec<u8>>, extra: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = ZipArchive::new(Cursor::new(b)).unwrap();
    let mut s = ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..z.len() {
        let mut m = z.by_index(i).unwrap();
        let (nombre, mut d) = (m.name().unwrap().into_owned(), Vec::new());
        m.read_to_end(&mut d).unwrap();
        if let Some(d) = f(&nombre, d) {
            s.start_file(nombre, SimpleFileOptions::default()).unwrap();
            s.write_all(&d).unwrap();
        }
    }
    for (n, d) in extra {
        s.start_file(*n, SimpleFileOptions::default()).unwrap();
        s.write_all(d).unwrap();
    }
    s.finish().unwrap().into_inner()
}

fn editar(b: &[u8], miembro: &str, de: &str, a: &str) -> Vec<u8> {
    cambiar(
        b,
        |n, d| {
            Some(if n == miembro {
                let t = String::from_utf8(d).unwrap();
                assert!(t.contains(de), "{t}");
                t.replacen(de, a, 1).into_bytes()
            } else {
                d
            })
        },
        &[],
    )
}

#[test]
fn vuelve_igual_bit_a_bit() {
    let d = documento();
    let b = escribir(&d).unwrap();
    assert_eq!(leer(&b).unwrap(), d);
    // El mismo proyecto da el mismo archivo, y su tipo se lee en los primeros bytes.
    assert_eq!(escribir(&d).unwrap(), b);
    assert_eq!(&b[30..38], b"mimetype");
    assert_eq!(&b[38..66], b"application/x-solum-proyecto");
}

#[test]
fn guardar_reemplaza_y_no_deja_temporales() {
    let c = std::env::temp_dir().join(format!("solum-slm-{}", std::process::id()));
    std::fs::create_dir_all(&c).unwrap();
    let ruta = c.join("obra.slm");
    std::fs::write(&ruta, "viejo").unwrap();
    let d = documento();
    guardar(&ruta, &d).unwrap();
    assert_eq!(abrir(&ruta).unwrap(), d);
    assert_eq!(std::fs::read_dir(&c).unwrap().count(), 1);
    assert!(guardar(&c.join("no existe/obra.slm"), &d).is_err());
    std::fs::remove_dir_all(&c).unwrap();
}

#[test]
fn no_pisa_un_archivo_de_solo_lectura() {
    let ruta = std::env::temp_dir().join(format!("solum-lectura-{}.slm", std::process::id()));
    std::fs::write(&ruta, b"ejemplo").unwrap();
    let mut permisos = std::fs::metadata(&ruta).unwrap().permissions();
    permisos.set_readonly(true);
    std::fs::set_permissions(&ruta, permisos).unwrap();
    let e = anahi_formato::slm::guardar(&ruta, &documento()).unwrap_err();
    assert!(e.contains("otro nombre"), "{e}");
    assert_eq!(std::fs::read(&ruta).unwrap(), b"ejemplo");
    std::fs::remove_file(&ruta).unwrap();
}

#[test]
fn conserva_los_modulos_que_no_conoce() {
    let b = escribir(&documento()).unwrap();
    let con = |requerido: &str| {
        let m = format!(
            "\"modulos\": {{ \"riego\": {{\"version\": 3, \"miembros\": [\"riego.json\"], \"requerido\": {requerido}}},"
        );
        let b = editar(&b, "solum.json", "\"modulos\": {", &m);
        cambiar(&b, |_, d| Some(d), &[("riego.json", b"{\"a\": 1}")])
    };
    let d = leer(&con("false")).unwrap();
    let otra_vez = leer(&escribir(&d).unwrap()).unwrap();
    assert_eq!(otra_vez, d);
    assert_ne!(d.ajeno, Ajeno::default());
    assert!(leer(&con("true")).unwrap_err().contains("riego"));
}

#[test]
fn rechaza_versiones_nuevas_y_datos_falsos() {
    let b = escribir(&documento()).unwrap();
    for (miembro, de, a, mensaje) in [
        (
            "solum.json",
            "\"schema_version\": 1",
            "\"schema_version\": 2",
            "más nueva",
        ),
        ("solum.json", "\"version\": 1", "\"version\": 9", "más nueva"),
        ("solum.json", "solum.proyecto", "otra.cosa", "no es un proyecto"),
        ("proyecto.json", "\"m\"", "\"pie\"", "metros"),
        (
            "fuentes.json",
            "\"cantidad\": 3",
            "\"cantidad\": 768614336404564651",
            "dañados",
        ),
        ("terreno.json", "1\n", "7\n", "no existen"),
        ("terreno.json", "0.5", "0.0", "válida"),
        ("explanacion.json", "1.25", "-1.25", "válida"),
        ("explanacion.json", "109.35", "1e999", "dañado"),
        ("explanacion.json", "109.35", "NaN", "dañado"),
    ] {
        let e = leer(&editar(&b, miembro, de, a)).unwrap_err();
        assert!(e.contains(mensaje), "{miembro} {a}: {e}");
    }
}

#[test]
fn rechaza_archivos_danados_u_hostiles() {
    let b = escribir(&documento()).unwrap();
    assert!(leer(b"").is_err());
    assert!(leer(b"1,2,3").is_err());
    // Cortado en cualquier punto, o con un byte cambiado: error o el mismo documento, nunca otro.
    for n in (0..b.len()).step_by(7) {
        assert!(leer(&b[..n]).is_err());
    }
    for i in 0..b.len() {
        let mut c = b.clone();
        c[i] ^= 0x55;
        if let Ok(d) = leer(&c) {
            assert_eq!(d, documento(), "byte {i}");
        }
    }
    for falta in [
        "solum.json",
        "proyecto.json",
        "fuentes.json",
        "terreno.json",
        "explanacion.json",
    ] {
        assert!(
            leer(&cambiar(&b, |n, d| (n != falta).then_some(d), &[])).is_err(),
            "{falta}"
        );
    }
    for ruta in ["../afuera", "a/../../b", "/raiz", "c:\\x"] {
        assert!(leer(&cambiar(&b, |_, d| Some(d), &[(ruta, b"x")])).is_err(), "{ruta}");
    }
    // Los puntos cambiados no coinciden con su huella.
    let nan = |n: &str, mut d: Vec<u8>| {
        if n.ends_with("puntos.bin") {
            d[..8].copy_from_slice(&f64::NAN.to_le_bytes());
        }
        Some(d)
    };
    assert!(leer(&cambiar(&b, nan, &[])).is_err());
}

/// Proyectos guardados antes de las plataformas poligonales.
#[test]
fn abre_un_rectangulo_de_la_version_1() {
    let viejo = br#"{"plataformas": [{"nombre": "P1", "norte": 7240100.0, "este": 435100.0, "largo": 40.0,
        "ancho": 26.0, "cota": 109.35, "talud_corte": 1.0, "talud_relleno": 1.5}]}"#;
    let b = editar(
        &escribir(&documento()).unwrap(),
        "solum.json",
        "\"explanacion\": {\n      \"miembros\": [\n        \"explanacion.json\"\n      ],\n      \"requerido\": true,\n      \"version\": 2",
        "\"explanacion\": {\n      \"miembros\": [\n        \"explanacion.json\"\n      ],\n      \"requerido\": true,\n      \"version\": 1",
    );
    let con = |v: &[u8]| {
        cambiar(
            &b,
            |n, d| Some(if n == "explanacion.json" { v.to_vec() } else { d }),
            &[],
        )
    };
    let d = leer(&con(viejo)).unwrap();
    assert_eq!(
        d.plataformas[0].vertices,
        [
            [7_240_087.0, 435_080.0],
            [7_240_087.0, 435_120.0],
            [7_240_113.0, 435_120.0],
            [7_240_113.0, 435_080.0],
        ]
    );
    assert_eq!(
        (d.plataformas[0].cota, d.plataformas[0].talud_relleno, d.factores),
        (109.35, 1.5, Factores::default())
    );
    let malo = String::from_utf8(viejo.to_vec()).unwrap().replace("26.0", "-26.0");
    assert!(leer(&con(malo.as_bytes())).is_err());
}

#[test]
fn guarda_el_levantamiento_con_que_se_compara() {
    let mut d = documento();
    // El mismo archivo en los dos lugares no se pisa.
    d.comparado = Some(Comparado {
        fuente: Fuente {
            caras: vec![[0, 1, 2]],
            origen: Origen::Dxf,
            sistema_original: Some("SIRGAS 2000 / UTM 20S".to_owned()),
            ..d.fuente.clone()
        },
        excluidos: vec![1],
        duplicados: "ultimo".to_owned(),
    });
    let b = escribir(&d).unwrap();
    assert_eq!(leer(&b).unwrap(), d);
    let malo = editar(
        &b,
        "comparacion.json",
        "\"excluidos\": [\n    1",
        "\"excluidos\": [\n    9",
    );
    assert!(leer(&malo).unwrap_err().contains("no existen"));
    let caras = cambiar(
        &b,
        |n, v| {
            Some(if n.ends_with("caras.json") {
                b"[[0,1,3]]".to_vec()
            } else {
                v
            })
        },
        &[],
    );
    assert!(leer(&caras).unwrap_err().contains("dañados"));
}

#[test]
fn los_cambios_a_mano_vuelven_iguales() {
    let mut d = documento();
    let nuevo = PuntoLeido {
        linea: 0,
        nombre: "4 bis".to_owned(),
        norte: 7_240_115.123_456_789,
        este: 435_106.1,
        cota: 0.1 + 0.2,
        codigo: "ÁRBOL".to_owned(),
    };
    d.edicion = Edicion {
        geoide: Some(Geoide {
            modelo: "EGM2008".to_owned(),
            sha256: "ab".repeat(32),
            ondulaciones: vec![16.1137; d.fuente.puntos.len()],
        }),
        agregados: vec![nuevo],
        cotas: vec![(0, 104.9), (3, 105.1)],
        desplazamiento: -0.35,
        lados: vec![[[7_240_112.1, 435_102.3], [7_240_130.0, 435_100.0]]],
        simplificados: vec![2],
        error_simplificado: Some(0.05),
    }
    .into();
    d.excluidos = vec![1, 3];
    let b = escribir(&d).unwrap();
    assert_eq!(leer(&b).unwrap(), d);
    // Los lugares se controlan contra los puntos que hay.
    for (de, a) in [
        ("\"simplificados\": [\n      2", "\"simplificados\": [\n      7"),
        ("0,\n        104.9", "4,\n        104.9"),
    ] {
        let malo = editar(&b, "terreno.json", de, a);
        assert!(leer(&malo).unwrap_err().contains("a mano"), "{a}");
    }
}

#[test]
fn una_grilla_vuelve_igual() {
    let mut d = documento();
    d.fuente.origen = Origen::Grilla;
    let b = escribir(&d).unwrap();
    assert_eq!(leer(&b).unwrap(), d);
}

#[test]
fn los_ejes_van_en_un_modulo_que_otra_version_puede_ignorar() {
    use anahi_formato::slm::{Eje, Guias, Secciones, VerticeDeEje};
    let mut d = documento();
    let vertice = |norte, este, radio| VerticeDeEje {
        norte,
        este,
        radio,
        clotoides: [radio / 4.0, 0.0],
        peralte: Some(0.05),
        sobreancho: Some(1.2),
    };
    d.ejes = vec![Eje {
        guias: Guias {
            izquierda: vec![[7_184_000.0, 435_000.0], [7_184_010.0, 435_020.0]],
            derecha: Vec::new(),
        },
        acarreo: Some(anahi_formato::slm::Acarreo {
            linea: Some(-12.5),
            libre: 300.0,
        }),
        nombre: "Acceso".to_owned(),
        vertices: vec![
            vertice(7_240_100.123, 435_000.5, 0.0),
            vertice(7_240_200.0, 435_100.0, 80.0),
        ],
        inicio: 1200.0,
        ecuaciones: Vec::new(),
        rasante: Vec::new(),
        bordes: Vec::new(),
        secciones: Secciones {
            cada: 20.0,
            izquierda: 10.0,
            derecha: 12.5,
        },
        peralte: Some(anahi_formato::slm::Peralte {
            red: anahi_formato::slm::Red::Caminos,
            borde: 0.006,
            en_recta: 0.7,
        }),
        sobreancho: Some(anahi_formato::slm::Sobreancho {
            velocidad: 60.0,
            largo: 40.0,
        }),
        tipo: None,
        diseno: Some(anahi_formato::slm::Diseno {
            velocidad: 60.0,
            radio: Some(120.0),
            ..anahi_formato::slm::Diseno::default()
        }),
    }];
    let b = escribir(&d).unwrap();
    assert_eq!(leer(&b).unwrap(), d);
    let mut texto = String::new();
    let mut z = ZipArchive::new(Cursor::new(&b[..])).unwrap();
    z.by_name("solum.json").unwrap().read_to_string(&mut texto).unwrap();
    let m: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(m["modulos"]["ejes"]["requerido"], false);
    // Con el archivo incompleto no se abre a medias.
    let roto = cambiar(&b, |n, v| (n != "ejes.json").then_some(v), &[]);
    assert!(leer(&roto).is_err());
}

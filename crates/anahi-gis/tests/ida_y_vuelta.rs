// SPDX-License-Identifier: GPL-3.0-or-later
#![allow(clippy::unwrap_used)]
use anahi_coord::{Datum, Hemisferio, Utm};
use anahi_gis::{Capa, Geometria, Poligono, Rasgo, Sistema, Valor, geojson, prj, shp};
use std::io::Cursor;

fn utm() -> Utm {
    Utm::nuevo(Datum::Sirgas2000, 21, Hemisferio::Sur).unwrap()
}

fn capa(nombre: &str, g: Vec<(Geometria, &str, f64)>) -> Capa {
    Capa {
        nombre: nombre.to_owned(),
        sistema: Sistema::Utm(utm()),
        con_cota: true,
        campos: vec!["nombre".to_owned(), "cota".to_owned()],
        rasgos: (g.into_iter())
            .map(|(geometria, n, z)| Rasgo {
                geometria,
                valores: vec![Valor::Texto(n.to_owned()), Valor::Numero(z)],
            })
            .collect(),
    }
}

/// Con los bordes a favor del reloj, que es como los da un SHP.
fn capas() -> Vec<Capa> {
    let [e, n] = [435_100.125, 7_240_100.25];
    let caja = |x: f64, y: f64, l: f64| {
        vec![
            [e + x, n + y, 1.0],
            [e + x, n + y + l, 2.0],
            [e + x + l, n + y + l, 3.0],
            [e + x + l, n + y, 4.0],
        ]
    };
    let mut hueco = caja(10.0, 10.0, 5.0);
    hueco.reverse();
    let doble = vec![
        Poligono {
            borde: caja(0.0, 0.0, 50.0),
            huecos: vec![hueco],
        },
        Poligono {
            borde: caja(80.0, 0.0, 20.0),
            huecos: Vec::new(),
        },
    ];
    vec![
        capa(
            "Puntos",
            vec![
                (Geometria::Puntos(vec![[e, n, 105.25]]), "Mojón ñ", 105.25),
                (Geometria::Puntos(vec![[e + 1.0, n, -2.5]]), "2", -2.5),
            ],
        ),
        capa(
            "Curvas",
            vec![(
                Geometria::Lineas(vec![caja(0.0, 0.0, 9.0), caja(20.0, 0.0, 3.0)]),
                "c",
                100.0,
            )],
        ),
        capa("Lotes", vec![(Geometria::Poligonos(doble), "Lote 1", 0.5)]),
    ]
}

#[test]
fn shp_vuelve_identico() {
    let c = capas();
    let z = shp::escribir_zip(&c).unwrap();
    let mut v = shp::leer_zip(Cursor::new(z)).unwrap();
    v.sort_by_key(|c| c.nombre != "Puntos");
    let en = |n: &str| v.iter().find(|c| c.nombre == n).unwrap();
    for c in &c {
        assert_eq!(en(&c.nombre), c);
    }
}

#[test]
fn geojson_vuelve_en_su_lugar() {
    let c = capas();
    let mut g = c.clone();
    g.iter_mut().for_each(|c| c.a_geograficas().unwrap());
    let texto = String::from_utf8(geojson::escribir(&g).unwrap()).unwrap();
    assert!(geojson::es_geojson(&texto));
    let mut v = geojson::leer("x", &texto).unwrap();
    assert_eq!(
        v.iter().map(|c| c.nombre.as_str()).collect::<Vec<_>>(),
        ["Puntos", "Curvas", "Lotes"]
    );
    assert_eq!(v[2].sistema, Sistema::Geografico(Datum::Wgs84));
    let zona = v[0].zona().unwrap().unwrap();
    assert_eq!(zona.nombre(), "WGS 84 / UTM 21S");
    let mut lejos = 0.0_f64;
    for (a, b) in v.iter_mut().zip(&c) {
        a.a_utm(utm()).unwrap();
        assert_eq!(a.campos.len(), 2);
        for (a, b) in a.rasgos.iter().zip(&b.rasgos) {
            let (a, b) = (todos(&a.geometria), todos(&b.geometria));
            assert_eq!(a.len(), b.len());
            for q in &b {
                // Los bordes cambian de sentido: vale el más cercano.
                let d = a
                    .iter()
                    .map(|p| (0..3).map(|k| (p[k] - q[k]).abs()).fold(0.0, f64::max));
                lejos = lejos.max(d.fold(f64::MAX, f64::min));
            }
        }
    }
    assert!(lejos < 2e-4, "{lejos}");
}

fn todos(g: &Geometria) -> Vec<[f64; 3]> {
    match g {
        Geometria::Nada => Vec::new(),
        Geometria::Puntos(v) => v.clone(),
        Geometria::Lineas(v) => v.concat(),
        Geometria::Poligonos(v) => (v.iter())
            .flat_map(|p| p.borde.iter().chain(p.huecos.iter().flatten()).copied())
            .collect(),
    }
}

#[test]
fn reconoce_el_sistema_por_sus_numeros() {
    for u in [utm(), Utm::nuevo(Datum::Wgs84, 18, Hemisferio::Norte).unwrap()] {
        assert_eq!(prj::leer(&prj::escribir(&Sistema::Utm(u)).unwrap()), Sistema::Utm(u));
    }
    // Como lo escribe la versión 1 del formato, con otro orden y con los nombres completos.
    let ogc = r#"PROJCS["SIRGAS 2000 / UTM zone 21S",GEOGCS["SIRGAS 2000",
        DATUM["Sistema_de_Referencia_Geocentrico_para_las_AmericaS_2000",
        SPHEROID["GRS 1980",6378137,298.257222101]],PRIMEM["Greenwich",0],UNIT["degree",0.0174532925199433]],
        PROJECTION["Transverse_Mercator"],PARAMETER["latitude_of_origin",0],PARAMETER["central_meridian",-57],
        PARAMETER["scale_factor",0.9996],PARAMETER["false_easting",500000],PARAMETER["false_northing",10000000],
        UNIT["metre",1],AXIS["Easting",EAST],AUTHORITY["EPSG","31981"]]"#;
    assert_eq!(prj::leer(ogc), Sistema::Utm(utm()));
    let otro = |de: &str, a: &str| matches!(prj::leer(&ogc.replace(de, a)), Sistema::Otro(_));
    // En pies, con otra escala, otro meridiano u otro datum, ya no es ese.
    assert!(otro("[\"metre\",1]", "[\"foot\",0.3048]") && otro("0.9996", "1") && otro("-57", "-57.5"));
    assert!(otro("Sistema_de_Referencia_Geocentrico_para_las_AmericaS_2000", "Chua"));
    assert_eq!(prj::leer(" "), Sistema::SinDefinir);
    assert!(matches!(prj::leer("[[["), Sistema::Otro(_)) && matches!(prj::leer("]"), Sistema::Otro(_)));
}

#[test]
fn un_archivo_cortado_no_rompe_nada() {
    let f = shp::escribir(&capas()[2]).unwrap();
    let datos = |e: &str| f.iter().find(|(x, _)| *x == e).unwrap().1.clone();
    for n in (0..datos("shp").len()).step_by(7) {
        for m in [0, 40, 98, 200] {
            let mut a = shp::Archivos {
                shp: datos("shp")[..n].to_vec(),
                dbf: Some(datos("dbf").into_iter().take(m).collect()),
                ..Default::default()
            };
            let _ = shp::leer("x", &a);
            a.shp = datos("shp");
            // También con un byte cambiado.
            a.shp[n] = 0xFF;
            let _ = shp::leer("x", &a);
        }
    }
    for t in [
        "{",
        "{}",
        r#"{"type":"Point"}"#,
        r#"{"type":"Polygon","coordinates":[]}"#,
    ] {
        assert!(geojson::leer("x", t).is_err(), "{t}");
    }
}

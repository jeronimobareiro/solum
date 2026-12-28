// SPDX-License-Identifier: GPL-3.0-or-later
#![allow(clippy::unwrap_used)]
use anahi_coord::{Datum, Hemisferio, Utm};
use anahi_gis::{Capa, Geometria, Poligono, Rasgo, Sistema, Valor, geojson, kml, prj, shp};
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

const GOOGLE: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<kml xmlns="http://www.opengis.net/kml/2.2" xmlns:gx="http://www.google.com/kml/ext/2.2">
<Document><name>Obra.kml</name>
<Schema name="s" id="s"><SimpleField type="string" name="finca"/></Schema>
<Placemark><name>Suelto</name><Point><coordinates>-57.6,-25.3</coordinates></Point></Placemark>
<Folder><name>Campo &amp; r&#237;o</name>
  <Placemark><name>P1</name><description>poste</description>
    <Point><altitudeMode>absolute</altitudeMode><coordinates> -57.61,-25.31,102.5 </coordinates></Point></Placemark>
  <Placemark><name><![CDATA[L <1>]]></name><description><![CDATA[<b>x</b>]]></description>
    <LineString><coordinates>
      -57.61,-25.31,1
      -57.62, -25.32, 2
    </coordinates></LineString></Placemark>
  <Placemark><name>Lote</name>
    <ExtendedData><SchemaData schemaUrl="#s"><SimpleData name="finca">123</SimpleData></SchemaData></ExtendedData>
    <Polygon><outerBoundaryIs><LinearRing><coordinates>
      0,0,0 9,0,0 9,9,0 0,9,0 0,0,0</coordinates></LinearRing></outerBoundaryIs>
      <innerBoundaryIs><LinearRing><coordinates>1,1 2,1 2,2 1,1</coordinates></LinearRing></innerBoundaryIs>
      <innerBoundaryIs><LinearRing><coordinates>3,3 4,3 4,4 3,3</coordinates></LinearRing></innerBoundaryIs>
    </Polygon></Placemark>
  <Placemark><name>GPS</name><gx:Track><when>2026-01-01</when><when>2026-01-02</when><when>2026-01-03</when>
    <gx:coord>-57.1 -25.1 90</gx:coord><gx:coord></gx:coord><gx:coord>-57.2 -25.2 91</gx:coord></gx:Track></Placemark>
  <Placemark><name>Torre</name><Point><altitudeMode>relativeToGround</altitudeMode>
    <coordinates>-57,-25,30</coordinates></Point></Placemark>
  <Placemark><name>Vacío</name><LineString><coordinates>-57,-25</coordinates></LineString></Placemark>
</Folder>
<NetworkLink><name>n</name></NetworkLink>
</Document></kml>"##;

#[test]
fn kml_de_google_earth() {
    let l = kml::leer("archivo", GOOGLE).unwrap();
    let nombres: Vec<_> = l.capas.iter().map(|c| c.nombre.as_str()).collect();
    assert_eq!(
        nombres,
        [
            "archivo",
            "Campo & río (puntos)",
            "Campo & río (líneas)",
            "Campo & río (polígonos)"
        ]
    );
    let dato = |c: usize, r: usize, campo: &str| {
        let c = &l.capas[c];
        c.rasgos[r].valores[c.campo(&[campo]).unwrap()].texto()
    };
    assert_eq!(l.capas[0].sistema, Sistema::Geografico(Datum::Wgs84));
    assert!(!l.capas[0].con_cota);
    let p = &l.capas[1].rasgos;
    assert_eq!(p[0].geometria, Geometria::Puntos(vec![[-57.61, -25.31, 102.5]]));
    assert_eq!(
        (dato(1, 0, "nombre"), dato(1, 0, "descripcion")),
        ("P1".into(), "poste".into())
    );
    // Treinta metros sobre el suelo no es la cota 30.
    assert_eq!(p[1].geometria, Geometria::Puntos(vec![[-57.0, -25.0, 0.0]]));
    let r = &l.capas[2].rasgos;
    assert_eq!(
        r[0].geometria,
        Geometria::Lineas(vec![vec![[-57.61, -25.31, 1.0], [-57.62, -25.32, 2.0]]])
    );
    assert_eq!(
        (dato(2, 0, "nombre"), dato(2, 0, "descripcion")),
        ("L <1>".into(), String::new())
    );
    assert_eq!(
        r[1].geometria,
        Geometria::Lineas(vec![vec![[-57.1, -25.1, 90.0], [-57.2, -25.2, 91.0]]])
    );
    let Geometria::Poligonos(v) = &l.capas[3].rasgos[0].geometria else {
        unreachable!()
    };
    assert_eq!((v[0].borde.len(), v[0].huecos.len(), v[0].huecos[1].len()), (4, 2, 3));
    assert_eq!(dato(3, 0, "finca"), "123");
    // El enlace, la torre y la línea de un solo punto.
    assert_eq!(l.avisos.len(), 3, "{:?}", l.avisos);
    assert!(l.avisos[2].contains("línea 25"), "{:?}", l.avisos);
}

#[test]
fn kml_vuelve_en_su_lugar() {
    let mut g = capas();
    g[2].rasgos[0].valores[0] = Valor::Texto("Lote <1> & \u{1}ñ".to_owned());
    g.iter_mut().for_each(|c| c.a_geograficas().unwrap());
    let estilo = kml::Estilo {
        color: [0xC2, 0x59, 0x34],
        ancho: 2.0,
        relleno: 0x66,
    };
    let carpetas: Vec<_> = (g.iter())
        .map(|c| kml::Carpeta {
            capa: c,
            visible: true,
            rotulos: true,
            dibujos: c.rasgos.iter().map(|r| (r.valores[0].texto(), estilo)).collect(),
        })
        .collect();
    let datos = kml::escribir("Obra", &carpetas).unwrap();
    let texto = String::from_utf8(datos.clone()).unwrap();
    // Los colores van en azul, verde y rojo.
    assert!(texto.contains("<PolyStyle><color>663459c2</color>"));
    let l = kml::leer("x", &texto).unwrap();
    assert!(l.avisos.is_empty());
    assert_eq!(l.capas.len(), 3);
    for (a, b) in l.capas.iter().zip(&g) {
        assert_eq!(
            (&a.nombre, a.rasgos.len(), a.con_cota),
            (&b.nombre, b.rasgos.len(), true)
        );
        for (a, b) in a.rasgos.iter().zip(&b.rasgos) {
            assert_eq!(a.valores[1].numero(), b.valores[1].numero());
            let (a, b) = (todos(&a.geometria), todos(&b.geometria));
            assert_eq!(a.len(), b.len());
            for q in &b {
                assert!(a.iter().any(|p| (0..3).all(|k| (p[k] - q[k]).abs() < 1e-9)), "{q:?}");
            }
        }
    }
    assert_eq!(l.capas[2].rasgos[0].valores[0].texto(), "Lote <1> & ñ");
    // El mismo archivo dentro de un KMZ, con otro que no se usa.
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (n, d) in [("files/a.png", &b"x"[..]), ("doc.kml", &datos), ("otro.KML", b"<kml/>")] {
        z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut z, d).unwrap();
    }
    let z = z.finish().unwrap().into_inner();
    assert!(kml::es_kmz(&z) && !kml::es_kmz(&datos));
    assert_eq!(kml::sacar(&z).unwrap(), (datos, 1));
    for n in (0..z.len()).step_by(37) {
        let _ = kml::sacar(&z[..n]);
    }
}

#[test]
fn un_kml_danado_dice_donde() {
    let error = |de: &str, a: &str| kml::leer("x", &GOOGLE.replace(de, a)).unwrap_err();
    assert!(error("-57.6,-25.3<", "-57.6,abc<").contains("línea 5"));
    assert!(error("-57.6,-25.3<", "-257.6,-25.3<").contains("no es un lugar"));
    assert!(error("-57.6,-25.3<", "-57,6,-25,3<").contains("no se entiende"));
    assert!(error("</Document></kml>", "").contains("cortado"));
    assert!(error("</Folder>", "</Carpeta>").contains("dañado"));
    assert!(kml::leer("x", "<html></html>").is_err() && kml::leer("x", "").is_err());
    let hondo = "<Folder>".repeat(100_000);
    assert!(kml::leer("x", &hondo).unwrap_err().contains("demasiadas"));
    for (n, _) in GOOGLE.char_indices().step_by(11) {
        let _ = kml::leer("x", &GOOGLE[..n]);
    }
}

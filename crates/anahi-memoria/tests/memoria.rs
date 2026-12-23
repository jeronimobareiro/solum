// SPDX-License-Identifier: GPL-3.0-or-later
//! Se lee el PDF con otra librería y se compara con lo que entró.
#![allow(clippy::unwrap_used, clippy::panic)]

#[allow(dead_code)]
#[path = "../examples/memoria.rs"]
mod ejemplo;

use std::sync::LazyLock;

use anahi_memoria::{
    Bloque, Capitulo, Celda, Clase, Dato, Fecha, Imagen, Letras, Mapa, Memoria, Planta, Tabla, Trazo, escribir, numero,
};
use pdf_extract::{ColorSpace, MediaBox, OutputDev, OutputError, Path, PathOp, Transform};

static LETRAS: LazyLock<Letras> = LazyLock::new(|| {
    let letra = |n: &str| {
        std::fs::read(format!(
            "{}/../solum-app/recursos/Inter-{n}.otf",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    };
    Letras::nuevas(letra("Regular"), letra("SemiBold")).unwrap()
});

/// Lee las palabras de cada página y las líneas dibujadas, en puntos.
#[derive(Default)]
struct Lector {
    paginas: Vec<Vec<String>>,
    /// Dónde tiene que empezar la próxima letra si sigue la misma palabra.
    sigue: Option<[f64; 2]>,
    lineas: Vec<Vec<[f64; 2]>>,
}

impl OutputDev for Lector {
    fn begin_page(&mut self, _: u32, _: &MediaBox, _: Option<(f64, f64, f64, f64)>) -> Result<(), OutputError> {
        self.paginas.push(Vec::new());
        self.sigue = None;
        Ok(())
    }
    fn output_character(&mut self, t: &Transform, ancho: f64, _: f64, tam: f64, c: &str) -> Result<(), OutputError> {
        let salto = self
            .sigue
            .is_none_or(|[x, y]| (t.m31 - x).hypot(t.m32 - y) > 0.15 * tam);
        self.sigue = Some([t.m31 + t.m11 * ancho * tam, t.m32 + t.m12 * ancho * tam]);
        let pagina = self.paginas.last_mut().unwrap();
        if c.trim().is_empty() {
            self.sigue = None;
        } else if salto {
            pagina.push(c.to_owned());
        } else {
            pagina.last_mut().unwrap().push_str(c);
        }
        Ok(())
    }
    fn end_page(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn begin_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_line(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn stroke(&mut self, t: &Transform, _: &ColorSpace, _: &[f64], p: &Path) -> Result<(), OutputError> {
        let puntos = p.ops.iter().filter_map(|o| match *o {
            PathOp::MoveTo(x, y) | PathOp::LineTo(x, y) => {
                Some([x * t.m11 + y * t.m21 + t.m31, x * t.m12 + y * t.m22 + t.m32])
            }
            _ => None,
        });
        self.lineas.push(puntos.collect());
        Ok(())
    }
}

fn lector(m: &Memoria) -> Lector {
    let pdf = pdf_extract::Document::load_mem(&escribir(m, &LETRAS).unwrap()).unwrap();
    let mut l = Lector::default();
    pdf_extract::output_doc(&pdf, &mut l).unwrap();
    l
}

fn paginas(m: &Memoria) -> Vec<Vec<String>> {
    lector(m).paginas
}

fn palabras(m: &Memoria) -> Vec<String> {
    paginas(m).concat()
}

fn minima() -> Memoria {
    Memoria {
        titulo: "Memoria".into(),
        proyecto: "Prueba".into(),
        fecha: Fecha {
            anio: 2028,
            mes: 2,
            dia: 29,
            desfase: 330,
            ..Fecha::default()
        },
        sistema: "UTM 21S".into(),
        generador: "Solum".into(),
        parametros: vec![dato("Celda", Celda::Numero(0.25, 2))],
        ..Memoria::default()
    }
}

fn dato(nombre: &str, valor: Celda) -> Dato {
    Dato {
        nombre: nombre.into(),
        valor,
        unidad: "m".into(),
    }
}

fn con(bloque: Bloque) -> Memoria {
    Memoria {
        capitulos: vec![Capitulo {
            titulo: "Resultados".into(),
            bloques: vec![bloque],
        }],
        ..minima()
    }
}

fn tabla(columnas: usize, filas: Vec<Vec<Celda>>) -> Bloque {
    Bloque::Tabla(Tabla {
        titulo: "T".into(),
        columnas: (1..=columnas).map(|i| format!("C{i}")).collect(),
        filas,
        ..Tabla::default()
    })
}

/// Lee `−1.234,50` sin usar el código que lo escribió: valor y decimales.
fn leer(s: &str) -> Option<(f64, usize)> {
    let decimales = s.split_once(',').map_or(0, |(_, f)| f.len());
    let v = s.replace('.', "").replace(',', ".").replace('−', "-").parse().ok()?;
    Some((v, decimales))
}

/// Busca las celdas seguidas y en orden desde `desde`. Devuelve dónde terminan.
fn buscar(palabras: &[String], desde: usize, celdas: &[Celda]) -> usize {
    let calza = |mut i: usize| {
        for c in celdas {
            match c {
                Celda::Texto(t) => {
                    for p in t.split_whitespace() {
                        if palabras.get(i)? != p {
                            return None;
                        }
                        i += 1;
                    }
                }
                Celda::Numero(v, d) => {
                    let (leido, decimales) = leer(palabras.get(i)?)?;
                    if decimales != *d || (leido - v).abs() > 0.5 * 10_f64.powi(-(*d as i32)) + 1e-9 {
                        return None;
                    }
                    i += 1;
                }
            }
        }
        Some(i)
    };
    (desde..palabras.len())
        .find_map(calza)
        .unwrap_or_else(|| panic!("no está en el PDF, o está fuera de orden: {celdas:?}"))
}

/// La prueba de cierre del plan: todo número de la memoria coincide con el del proyecto.
#[test]
fn cada_numero_del_pdf_es_el_que_entro() {
    let m = ejemplo::ejemplo();
    let p = palabras(&m);
    let datos = |desde: usize, ds: &[Dato]| {
        ds.iter().fold(desde, |i, d| {
            buscar(
                &p,
                i,
                &[d.nombre.clone().into(), d.valor.clone(), d.unidad.clone().into()],
            )
        })
    };

    let mut i = m.avisos.iter().fold(0, |i, a| buscar(&p, i, &[a.clone().into()]));
    for t in ["Fecha y hora 23/12/2026 18:47 (UTC−03:00)", "Sistema de coordenadas"] {
        i = buscar(&p, i, &[t.into()]);
    }
    i = buscar(&p, i, &[m.sistema.clone().into()]);
    i = datos(i, &m.parametros);
    for f in &m.factores {
        let factor = |f: Option<f64>| f.map_or("sin aplicar".into(), |v| Celda::Numero(v, 3));
        i = buscar(
            &p,
            i,
            &[
                f.material.clone().into(),
                factor(f.esponjamiento),
                factor(f.compactacion),
            ],
        );
    }
    for e in &m.excluidas {
        let cantidad = Celda::Numero(e.cantidad as f64, 0);
        i = buscar(
            &p,
            i,
            &[
                e.entrada.clone().into(),
                cantidad,
                e.motivo.clone().into(),
                e.detalle.clone().into(),
            ],
        );
    }
    let mut filas = 0;
    for b in m.capitulos.iter().flat_map(|c| &c.bloques) {
        match b {
            Bloque::Datos(d) => i = datos(i, d),
            Bloque::Tabla(t) => {
                for f in t.filas.iter().chain(&t.total) {
                    i = buscar(&p, i, f);
                    filas += 1;
                }
                i = buscar(&p, i, &[t.nota.clone().into()]);
            }
            Bloque::Planta(d) => {
                for r in &d.rotulos {
                    i = buscar(&p, i, std::slice::from_ref(&r.texto));
                }
            }
            Bloque::Subtitulo(t) | Bloque::Parrafo(t) | Bloque::Aviso(t) => i = buscar(&p, i, &[t.clone().into()]),
            Bloque::Imagen(_) => {}
        }
    }
    assert_eq!(filas, 66);
}

#[test]
fn numeros_como_en_la_ventana() {
    for (v, d, s) in [
        (-1234.5, 2, "−1.234,50"),
        (7_240_138.47, 2, "7.240.138,47"),
        (999.996, 2, "1.000,00"),
        (-0.004, 2, "0,00"),
        (0.0, 0, "0"),
        (1e6, 0, "1.000.000"),
    ] {
        assert_eq!(numero(v, d), s);
    }
}

/// El índice dice la página donde cada título está de verdad.
#[test]
fn el_indice_lleva_a_la_pagina_correcta() {
    let pp = paginas(&ejemplo::ejemplo());
    let titulos = [
        "1. Avisos",
        "2. Bases del cálculo",
        "2.1 Parámetros de cálculo",
        "2.2 Factores de esponjamiento y compactación",
        "2.3 Entradas excluidas",
        "3. Terreno",
        "3.1 Puntos de control",
        "4. Volúmenes",
    ];
    // Los números del índice se escriben al final de su página, en el orden de los títulos.
    let pie = pp[1].iter().position(|p| p == "Página").unwrap();
    let inicio = pp[1][..pie].len()
        - "Terreno de ejemplo · Memoria de movimiento de tierras"
            .split(' ')
            .count();
    let numeros = &pp[1][inicio - titulos.len()..inicio];
    for (t, n) in titulos.iter().zip(numeros) {
        let pagina = &pp[n.parse::<usize>().unwrap() - 1];
        let esperado: Vec<&str> = t.split(' ').collect();
        let veces = pagina.windows(esperado.len()).filter(|v| *v == esperado).count();
        assert_eq!(veces, if n == "2" { 2 } else { 1 }, "{t} en la página {n}");
    }
    for (i, p) in pp.iter().enumerate().skip(1) {
        assert_eq!(
            p[p.len() - 4..],
            ["Página", &(i + 1).to_string(), "de", &pp.len().to_string()]
        );
    }
}

#[test]
fn sin_factores_ni_excluidas_lo_dice() {
    let p = palabras(&minima());
    let i = buscar(&p, 0, &["29/02/2028 00:00 (UTC+05:30)".into()]);
    let i = buscar(
        &p,
        i,
        &["No se aplicaron factores de esponjamiento ni de compactación.".into()],
    );
    buscar(&p, i, &["No se excluyó ninguna entrada.".into()]);
}

#[test]
fn una_tabla_larga_no_pierde_filas() {
    let filas: Vec<Vec<Celda>> = (0..1500)
        .map(|i| vec![Celda::Numero(f64::from(i), 0), Celda::Numero(f64::from(i) * 1.5, 2)])
        .collect();
    let m = con(tabla(2, filas.clone()));
    let pp = paginas(&m);
    let p = pp.concat();
    filas.iter().fold(0, |i, f| buscar(&p, i, f));
    // El encabezado se repite en cada página de la tabla: todas menos la carátula.
    let con_encabezado = pp.iter().filter(|p| p.windows(2).any(|v| v == ["C1", "C2"])).count();
    assert!(pp.len() > 25);
    assert_eq!(con_encabezado, pp.len() - 1);
}

/// Una celda más alta que la página, una palabra más ancha que la columna y un signo que la letra no tiene.
#[test]
fn lo_que_no_entra_se_parte_y_no_se_pierde() {
    let largo: String = (0..1200).map(|i| format!("p{i} ")).collect();
    let archivo = "levantamiento_".repeat(20);
    let m = con(tabla(
        2,
        vec![
            vec![largo.clone().into(), archivo.clone().into()],
            vec!["中".into(), "fin".into()],
        ],
    ));
    let p = palabras(&m);
    let vistas: Vec<&str> = p
        .iter()
        .filter(|s| s.len() > 1 && s.starts_with('p') && s[1..].bytes().all(|b| b.is_ascii_digit()))
        .map(String::as_str)
        .collect();
    assert_eq!(vistas, largo.split_whitespace().collect::<Vec<_>>());
    assert!(p.concat().contains(&archivo));
    buscar(&p, 0, &["[U+4E2D] fin".into()]);
}

/// Medido en el papel, el dibujo tiene la escala que dice, con el norte hacia arriba y sin deformarse.
#[test]
fn la_planta_esta_a_escala() {
    // Un triángulo de 120 × 80 m: con 15 cm de papel útil a lo ancho entra a 1:1.000.
    let (e, n) = (435_100.0, 7_240_100.0);
    let m = con(Bloque::Planta(Planta {
        titulo: "Planta".into(),
        trazos: vec![Trazo {
            clase: Clase::Plataforma,
            puntos: vec![[e, n], [e + 120.0, n], [e, n + 80.0]],
            cerrado: true,
        }],
        ..Planta::default()
    }));
    buscar(&palabras(&m), 0, &["Escala 1:1.000".into()]);
    let lineas = lector(&m).lineas;
    let t = lineas
        .iter()
        .find(|l| l.len() == 3)
        .expect("el triángulo está dibujado");
    let metros = |a: usize, b: usize, i: usize| (t[b][i] - t[a][i]) / 72.0 * 0.0254 * 1000.0;
    for (medido, real) in [
        (metros(0, 1, 0), 120.0),
        (metros(0, 1, 1), 0.0),
        (metros(0, 2, 0), 0.0),
        (metros(0, 2, 1), 80.0),
    ] {
        assert!((medido - real).abs() < 0.01, "{medido} en lugar de {real}");
    }
}

#[test]
fn lo_que_falta_se_dice() {
    let mapa = |dz: Vec<Option<f64>>| {
        con(Bloque::Planta(Planta {
            mapa: Some(Mapa {
                esquina: [0.0, 0.0],
                paso: 1.0,
                columnas: 2,
                dz,
                tope: 1.0,
            }),
            ..Planta::default()
        }))
    };
    let imagen = |ancho, bytes| {
        con(Bloque::Imagen(Imagen {
            titulo: "3D".into(),
            ancho,
            alto: 2,
            rgba: vec![0; bytes],
        }))
    };
    let casos: Vec<(Memoria, &str)> = vec![
        (
            Memoria {
                sistema: " ".into(),
                ..minima()
            },
            "falta el sistema de coordenadas",
        ),
        (
            Memoria {
                parametros: vec![],
                ..minima()
            },
            "faltan los parámetros",
        ),
        (
            Memoria {
                fecha: Fecha {
                    anio: 2027,
                    ..minima().fecha
                },
                ..minima()
            },
            "calendario",
        ),
        (
            con(tabla(2, vec![vec!["a".into(), Celda::Numero(f64::NAN, 2)]])),
            "la fila 1 no tiene un número válido en «C2»",
        ),
        (
            con(tabla(2, vec![vec!["a".into()]])),
            "la fila 1 tiene 1 celdas y van 2",
        ),
        (
            con(tabla(30, vec![vec![Celda::Numero(7_240_138.47, 3); 30]])),
            "no entran a lo ancho",
        ),
        (
            con(Bloque::Datos(vec![dato("Área", Celda::Numero(f64::INFINITY, 1))])),
            "«Área»",
        ),
        (con(Bloque::Planta(Planta::default())), "no hay nada para dibujar"),
        (mapa(vec![Some(1.0); 3]), "filas completas"),
        (imagen(2, 15), "trae 15 bytes"),
        (imagen(0, 0), "trae 0 bytes"),
        (
            Memoria {
                responsabilidad: "palabra ".repeat(900),
                ..minima()
            },
            "no entra en la carátula",
        ),
    ];
    for (m, esperado) in casos {
        let e = escribir(&m, &LETRAS).expect_err(esperado);
        assert!(e.contains(esperado), "«{e}» no dice «{esperado}»");
    }
    assert!(escribir(&mapa(vec![Some(-1.0), None, Some(0.5), Some(2.0)]), &LETRAS).is_ok());
    assert!(escribir(&imagen(2, 16), &LETRAS).is_ok());
    assert!(Letras::nuevas(vec![1, 2, 3], vec![]).is_err());
}

/// La misma memoria da el mismo archivo, byte por byte.
#[test]
fn es_repetible() {
    let m = ejemplo::ejemplo();
    assert_eq!(escribir(&m, &LETRAS).unwrap(), escribir(&m, &LETRAS).unwrap());
}

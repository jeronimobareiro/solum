// SPDX-License-Identifier: GPL-3.0-or-later
//! Escribe una memoria de ejemplo: `cargo run -p anahi-memoria --example memoria -- memoria.pdf`.
//!
//! El terreno es una fórmula y no un levantamiento; los volúmenes se suman acá, celda por celda.

use anahi_memoria::{
    Bloque, Capitulo, Celda, Clase, Dato, Excluida, Factor, Fecha, Letras, Mapa, Memoria, Planta, Rotulo, Tabla, Trazo,
    escribir, numero,
};

const ESQUINA: [f64; 2] = [435_102.0, 7_240_112.0];
const LADO: [f64; 2] = [150.0, 83.0];
const CENTRO: [f64; 2] = [435_180.0, 7_240_153.0];
const PLATAFORMA: [f64; 2] = [40.0, 26.0];
const COTA: f64 = 109.5;
const PASO: f64 = 0.5;

fn onda(norte: f64) -> f64 {
    104.0 + 1.2 * ((norte - ESQUINA[1]) / 18.0).sin()
}

fn terreno([este, norte]: [f64; 2]) -> f64 {
    onda(norte) + 0.06 * (este - ESQUINA[0])
}

/// Superficie final menos terreno: talud 1:1 en corte y 1,5:1 en relleno.
fn diferencia(q: [f64; 2]) -> f64 {
    let d = (0..2)
        .map(|i| (q[i] - CENTRO[i]).abs() - PLATAFORMA[i] / 2.0)
        .fold(0.0, f64::max);
    let z = terreno(q);
    z.clamp(COTA - d / 1.5, COTA + d) - z
}

/// La fórmula da el este de cada curva para cada norte.
fn curvas() -> (Vec<Trazo>, Vec<Rotulo>) {
    let (mut trazos, mut rotulos) = (Vec::new(), Vec::new());
    for i in 205..230 {
        let cota = f64::from(i) * 0.5;
        let clase = if i % 5 == 0 { Clase::CurvaMaestra } else { Clase::Curva };
        let mut puntos = Vec::new();
        for j in 0..=166 {
            let norte = ESQUINA[1] + f64::from(j) * 0.5;
            let este = ESQUINA[0] + (cota - onda(norte)) / 0.06;
            if (ESQUINA[0]..=ESQUINA[0] + LADO[0]).contains(&este) {
                puntos.push([este, norte]);
            } else if !puntos.is_empty() {
                trazos.push(trazo(clase, std::mem::take(&mut puntos)));
            }
        }
        let i = puntos.len() / 8;
        if let (Clase::CurvaMaestra, Some([a, en, b])) = (clase, puntos.get(i..i + 3)) {
            let giro = ((b[1] - a[1]) / (b[0] - a[0])).atan().to_degrees();
            let en = *en;
            rotulos.push(Rotulo {
                clase,
                en,
                texto: Celda::Numero(cota, 1),
                giro,
            });
        }
        trazos.push(trazo(clase, puntos));
    }
    (trazos, rotulos)
}

fn trazo(clase: Clase, puntos: Vec<[f64; 2]>) -> Trazo {
    Trazo {
        clase,
        puntos,
        cerrado: false,
    }
}

fn dato(nombre: &str, valor: impl Into<Celda>, unidad: &str) -> Dato {
    Dato {
        nombre: nombre.into(),
        valor: valor.into(),
        unidad: unidad.into(),
    }
}

pub fn ejemplo() -> Memoria {
    let columnas = (LADO[0] / PASO) as usize;
    let filas = (LADO[1] / PASO) as usize;
    let nodo = |i: usize| {
        [
            ESQUINA[0] + ((i % columnas) as f64 + 0.5) * PASO,
            ESQUINA[1] + ((i / columnas) as f64 + 0.5) * PASO,
        ]
    };
    let dz: Vec<f64> = (0..columnas * filas).map(|i| diferencia(nodo(i))).collect();
    let celda = PASO * PASO;
    let relleno: f64 = dz.iter().filter(|v| **v > 0.0).sum::<f64>() * celda;
    let corte: f64 = -dz.iter().filter(|v| **v < 0.0).sum::<f64>() * celda;

    let (mut trazos, mut rotulos) = curvas();
    let (a, b) = (PLATAFORMA[0] / 2.0, PLATAFORMA[1] / 2.0);
    let rectangulo =
        |a: f64, b: f64| [[-a, -b], [a, -b], [a, b], [-a, b]].map(|d| [CENTRO[0] + d[0], CENTRO[1] + d[1]]);
    trazos.push(Trazo {
        clase: Clase::Plataforma,
        puntos: rectangulo(a, b).to_vec(),
        cerrado: true,
    });
    trazos.push(Trazo {
        clase: Clase::Contorno,
        puntos: vec![
            ESQUINA,
            [ESQUINA[0] + LADO[0], ESQUINA[1]],
            [ESQUINA[0] + LADO[0], ESQUINA[1] + LADO[1]],
            [ESQUINA[0], ESQUINA[1] + LADO[1]],
        ],
        cerrado: true,
    });
    trazos.push(trazo(
        Clase::PuntoExcluido,
        vec![
            [435_121.4, 7_240_130.2],
            [435_214.9, 7_240_181.7],
            [435_233.1, 7_240_122.8],
        ],
    ));
    for i in 0..4 {
        for j in 0..2 {
            let en = [
                CENTRO[0] - 15.0 + f64::from(i) * 10.0,
                CENTRO[1] - 6.0 + f64::from(j) * 12.0,
            ];
            rotulos.push(Rotulo {
                clase: Clase::Seccion,
                en,
                texto: Celda::Numero(diferencia(en), 2),
                giro: 0.0,
            });
        }
    }

    let puntos: Vec<Vec<Celda>> = (0..64)
        .map(|i| {
            let en = [
                ESQUINA[0] + 5.0 + f64::from(i % 8) * 18.37,
                ESQUINA[1] + 4.0 + f64::from(i / 8) * 9.73,
            ];
            vec![
                Celda::Numero(f64::from(i + 1), 0),
                Celda::Numero(en[1], 3),
                Celda::Numero(en[0], 3),
                Celda::Numero(terreno(en), 3),
                ["TN", "BORDE CAMINO", "ÑANDUTÍ"][i as usize % 3].into(),
            ]
        })
        .collect();

    Memoria {
        titulo: "Memoria de movimiento de tierras".into(),
        proyecto: "Terreno de ejemplo".into(),
        datos: [
            ("Ubicación", "Itauguá, Paraguay"),
            ("Comitente", "Sin comitente: es un ejemplo"),
            ("Revisión", "A"),
        ]
        .map(|(k, v)| (k.into(), v.into()))
        .into(),
        fecha: Fecha {
            anio: 2026,
            mes: 12,
            dia: 23,
            hora: 18,
            minuto: 47,
            desfase: -180,
        },
        sistema: "WGS 84 / UTM zona 21S (EPSG:32721)".into(),
        generador: format!("Solum {}", env!("CARGO_PKG_VERSION")),
        responsabilidad:
            "Esta memoria fue generada con Solum, software libre en desarrollo. Los resultados tienen que \
                          ser revisados por un profesional habilitado, que es quien firma y responde por el cálculo."
                .into(),
        parametros: vec![
            dato("Método de volumen", "Grilla, altura en el centro de cada celda", ""),
            dato("Lado de celda", Celda::Numero(PASO, 2), "m"),
            dato("Tolerancia de puntos repetidos", Celda::Numero(0.001, 3), "m"),
            dato("Talud de corte", "1:1 (horizontal:vertical)", ""),
            dato("Talud de relleno", "1,5:1 (horizontal:vertical)", ""),
        ],
        factores: vec![
            Factor {
                material: "Suelo común".into(),
                esponjamiento: Some(1.25),
                compactacion: Some(0.9),
            },
            Factor {
                material: "Roca".into(),
                esponjamiento: Some(1.5),
                compactacion: None,
            },
        ],
        excluidas: vec![
            Excluida {
                entrada: "Puntos".into(),
                cantidad: 3,
                motivo: "Sacados a mano: cota muy distinta de la de sus vecinos".into(),
                detalle: "118, 742, 1.203".into(),
            },
            Excluida {
                entrada: "Líneas del archivo".into(),
                cantidad: 1,
                motivo: "La cota no es un número".into(),
                detalle: "Línea 57 de levantamiento.csv".into(),
            },
        ],
        avisos: vec![
            "El terreno de este ejemplo es una fórmula. No sirve para ninguna obra.".into(),
            "Dos breaklines se cruzan con cotas distintas en E 435.166,20 N 7.240.149,75. Se usó el promedio.".into(),
        ],
        capitulos: vec![
            Capitulo {
                titulo: "Terreno".into(),
                bloques: vec![
                    Bloque::Datos(vec![
                        dato("Puntos usados", Celda::Numero(1420.0, 0), ""),
                        dato("Área en planta", Celda::Numero(LADO[0] * LADO[1], 1), "m²"),
                    ]),
                    Bloque::Subtitulo("Puntos de control".into()),
                    Bloque::Tabla(Tabla {
                        titulo: "Coordenadas de los puntos".into(),
                        columnas: ["N.º", "Norte (m)", "Este (m)", "Cota (m)", "Código"]
                            .map(String::from)
                            .into(),
                        filas: puntos,
                        ..Tabla::default()
                    }),
                ],
            },
            Capitulo {
                titulo: "Volúmenes".into(),
                bloques: vec![
                    Bloque::Parrafo(
                        "Volúmenes en banco, medidos entre el terreno natural y la superficie final. El balance es \
                         corte menos relleno: positivo si sobra material."
                            .into(),
                    ),
                    Bloque::Tabla(Tabla {
                        titulo: "Corte y relleno".into(),
                        columnas: [
                            "Plataforma",
                            "Cota (m)",
                            "Área (m²)",
                            "Corte (m³)",
                            "Relleno (m³)",
                            "Balance (m³)",
                        ]
                        .map(String::from)
                        .into(),
                        filas: vec![vec![
                            "P1".into(),
                            Celda::Numero(COTA, 2),
                            Celda::Numero(PLATAFORMA[0] * PLATAFORMA[1], 1),
                            Celda::Numero(corte, 1),
                            Celda::Numero(relleno, 1),
                            Celda::Numero(corte - relleno, 1),
                        ]],
                        total: Some(vec![
                            "Total".into(),
                            "".into(),
                            Celda::Numero(PLATAFORMA[0] * PLATAFORMA[1], 1),
                            Celda::Numero(corte, 1),
                            Celda::Numero(relleno, 1),
                            Celda::Numero(corte - relleno, 1),
                        ]),
                        nota: format!(
                            "Suma de {} celdas de {} m.",
                            numero(dz.len() as f64, 0),
                            numero(PASO, 2)
                        ),
                    }),
                    Bloque::Planta(Planta {
                        titulo: "Planta de corte y relleno".into(),
                        mapa: Some(Mapa {
                            esquina: nodo(0),
                            paso: PASO,
                            columnas,
                            dz: dz.iter().map(|v| (v.abs() > 1e-9).then_some(*v)).collect(),
                            tope: 1.5,
                        }),
                        trazos,
                        rotulos,
                    }),
                ],
            },
        ],
    }
}

fn main() -> Result<(), String> {
    let ruta = std::env::args().nth(1).unwrap_or_else(|| "memoria.pdf".into());
    let recursos = concat!(env!("CARGO_MANIFEST_DIR"), "/../solum-app/recursos");
    let letra = |n: &str| std::fs::read(format!("{recursos}/{n}")).map_err(|e| format!("{n}: {e}"));
    let letras = Letras::nuevas(letra("Inter-Regular.otf")?, letra("Inter-SemiBold.otf")?)?;
    std::fs::write(&ruta, escribir(&ejemplo(), &letras)?).map_err(|e| format!("{ruta}: {e}"))
}

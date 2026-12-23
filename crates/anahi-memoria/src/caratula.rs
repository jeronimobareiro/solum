// SPDX-License-Identifier: GPL-3.0-or-later
//! Carátula: el proyecto, sus datos y cuántos avisos hay. Sigue la de Nervi, con los colores de Solum.
//!
//! Lo que no entra se corta con `…`; está completo en «Bases del cálculo».

use crate::Memoria;
use crate::letra::{Letras, negrita, normal};
use crate::lienzo::{
    ACENTO, ACENTO_OSCURO, Color, Dibujo, FONDO, HOJA, LINEA, Linea, TENUE, TEXTO, TINTA, aclarar, caja, raya, texto,
};

const MARGEN: f32 = 62.4;
const DERECHA: f32 = HOJA[0] - MARGEN;
const ANCHO: f32 = HOJA[0] - 2.0 * MARGEN;
/// Datos que entran en el recuadro, en dos columnas.
const DATOS: usize = 8;
const FILA: f32 = 41.0;

/// Medidas del dibujo de [`ISOTIPO`].
const LADO: [f32; 2] = [708.0, 900.0];
/// Las caras del isotipo de Solum, las mismas del ícono de la ventana.
const ISOTIPO: &[(Color, &[[f32; 2]])] = &[
    (
        ACENTO,
        &[
            [352.0, 30.0],
            [674.0, 213.0],
            [558.0, 277.0],
            [352.0, 163.0],
            [147.0, 277.0],
            [31.0, 213.0],
        ],
    ),
    (
        ACENTO,
        &[
            [352.0, 279.0],
            [674.0, 464.0],
            [558.0, 527.0],
            [410.0, 448.0],
            [328.0, 492.0],
            [147.0, 391.0],
        ],
    ),
    (
        ACENTO,
        &[
            [138.0, 500.0],
            [352.0, 614.0],
            [440.0, 565.0],
            [558.0, 628.0],
            [352.0, 745.0],
            [31.0, 566.0],
        ],
    ),
    (
        ACENTO_OSCURO,
        &[
            [31.0, 213.0],
            [147.0, 277.0],
            [147.0, 391.0],
            [330.0, 492.0],
            [352.0, 614.0],
            [31.0, 438.0],
        ],
    ),
    (
        ACENTO_OSCURO,
        &[[352.0, 163.0], [558.0, 277.0], [558.0, 393.0], [352.0, 279.0]],
    ),
    (
        ACENTO_OSCURO,
        &[[410.0, 448.0], [558.0, 527.0], [558.0, 628.0], [440.0, 565.0]],
    ),
    (
        ACENTO_OSCURO,
        &[[31.0, 566.0], [352.0, 745.0], [352.0, 867.0], [31.0, 687.0]],
    ),
    (TINTA, &[[147.0, 277.0], [352.0, 163.0], [352.0, 279.0], [147.0, 391.0]]),
    (TINTA, &[[558.0, 277.0], [674.0, 213.0], [674.0, 332.0], [558.0, 393.0]]),
    (TINTA, &[[328.0, 492.0], [410.0, 448.0], [440.0, 565.0], [352.0, 614.0]]),
    (
        TINTA,
        &[
            [558.0, 527.0],
            [674.0, 464.0],
            [674.0, 687.0],
            [352.0, 867.0],
            [352.0, 745.0],
            [558.0, 628.0],
        ],
    ),
];

fn isotipo(en: [f32; 2], alto: f32, fuerza: f32) -> impl Iterator<Item = Dibujo> {
    let e = alto / LADO[1];
    ISOTIPO.iter().map(move |(color, puntos)| Dibujo::Camino {
        partes: vec![puntos.iter().map(|p| [en[0] + p[0] * e, en[1] + p[1] * e]).collect()],
        cerrado: true,
        relleno: Some(aclarar(*color, fuerza)),
        linea: None,
    })
}

/// Isotipos que se desvanecen desde la esquina de arriba. Muy claros, para no gastar tinta al imprimir.
fn patron(d: &mut Vec<Dibujo>) {
    const PASO: f32 = 57.0;
    let alto = HOJA[1] * 0.55;
    let diagonal = HOJA[0].hypot(alto);
    for fila in 0..8_u8 {
        for columna in 0..12_u8 {
            let corrida = if fila % 2 == 0 { 1.0 } else { 0.5 };
            let (x, y) = ((f32::from(columna) - corrida) * PASO, f32::from(fila) * PASO * 1.175);
            let fuerza = 0.2 * (1.0 - 1.5 * x.hypot(y) / diagonal).max(0.0).powf(1.5);
            if fuerza > 0.01 {
                d.extend(isotipo([x, y], PASO * 0.725, fuerza));
            }
        }
    }
}

/// `pagina_avisos` es la página donde empiezan, contada desde 1.
pub fn caratula(m: &Memoria, letras: &Letras, pagina_avisos: usize) -> Result<Vec<Dibujo>, String> {
    let mut d = Vec::new();
    patron(&mut d);
    let derecha = |d: &mut Vec<Dibujo>, y: f32, r: crate::letra::Renglon, c: Color| {
        d.push(texto([DERECHA - r.ancho, y], r, c));
    };

    // El proyecto es lo primero que se lee: se achica hasta que entra en cuatro renglones.
    let mut tam = 30.0;
    let mut titulo = letras.partir(&m.proyecto, negrita(tam), ANCHO)?;
    while titulo.len() > 4 && tam > 16.0 {
        tam -= 2.0;
        titulo = letras.partir(&m.proyecto, negrita(tam), ANCHO)?;
    }
    if titulo.len() > 4 {
        titulo.truncate(3);
        titulo.push(letras.renglon("…", negrita(tam))?);
    }
    let mut y = 205.0;
    derecha(
        &mut d,
        y,
        letras.recortar(&m.titulo.to_uppercase(), negrita(9.0), ANCHO)?,
        ACENTO,
    );
    y += 14.0 + tam;
    for r in titulo {
        derecha(&mut d, y, r, TINTA);
        y += tam * 1.15;
    }
    d.push(caja([DERECHA - 62.0, y - tam * 0.6, 62.0, 3.0], Some(ACENTO), None));
    y += 22.0 - tam * 0.6;
    derecha(&mut d, y, letras.renglon(&m.fecha.texto(), normal(9.5))?, TENUE);

    // Recuadro de datos.
    let datos: Vec<(&str, &str)> = std::iter::once(("Sistema de coordenadas", m.sistema.as_str()))
        .chain(m.datos.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .take(DATOS)
        .collect();
    let arriba = 478.0;
    let alto = datos.len().div_ceil(2) as f32 * FILA + 18.0;
    let borde = Linea {
        color: LINEA,
        grosor: 0.6,
        guion: None,
    };
    d.push(caja([MARGEN, arriba, ANCHO, alto], Some(FONDO), Some(borde)));
    for (i, (nombre, valor)) in datos.into_iter().enumerate() {
        let x = MARGEN + 20.0 + (i % 2) as f32 * ANCHO / 2.0;
        let y = arriba + 24.0 + (i / 2) as f32 * FILA;
        let ancho = ANCHO / 2.0 - 32.0;
        d.push(texto([x, y], letras.recortar(nombre, negrita(7.5), ancho)?, TENUE));
        d.push(texto(
            [x, y + 15.0],
            letras.recortar(valor, normal(11.0), ancho)?,
            TEXTO,
        ));
    }

    // Avisos y responsabilidad, debajo del recuadro.
    let mut y = arriba + alto + 28.0;
    if !m.avisos.is_empty() {
        let cuantos = match m.avisos.len() {
            1 => "Esta memoria tiene 1 aviso".to_owned(),
            n => format!("Esta memoria tiene {n} avisos"),
        };
        let r = letras.renglon(&format!("{cuantos}. Ver la página {pagina_avisos}."), negrita(9.5))?;
        d.push(texto([MARGEN + 12.0, y], r, ACENTO_OSCURO));
        d.push(caja([MARGEN, y - 10.0, 2.0, 14.0], Some(ACENTO), None));
        y += 22.0;
    }
    if !m.responsabilidad.trim().is_empty() {
        let renglones = letras.partir(&m.responsabilidad, normal(8.0), ANCHO - 12.0)?;
        // Hasta el logotipo entran estos; más largo no es un texto de carátula.
        let entran = ((HOJA[1] - 105.0 - y) / 11.5).max(0.0) as usize;
        if renglones.len() > entran {
            return Err(format!(
                "El texto de responsabilidad no entra en la carátula: ocupa {} renglones y entran {entran}.",
                renglones.len()
            ));
        }
        d.push(caja(
            [MARGEN, y - 9.0, 2.0, renglones.len() as f32 * 11.5 + 1.0],
            Some(LINEA),
            None,
        ));
        for r in renglones {
            d.push(texto([MARGEN + 12.0, y], r, TENUE));
            y += 11.5;
        }
    }

    let base = HOJA[1] - 66.0;
    d.extend(isotipo([MARGEN, base - 21.0], 28.0, 1.0));
    let nombre = letras.renglon("Solum", negrita(19.0))?;
    let x = MARGEN + 29.0 + nombre.ancho + 12.0;
    d.push(texto([MARGEN + 29.0, base], nombre, TINTA));
    d.push(raya([x, base - 17.0], [x, base + 4.0], LINEA, 0.6));
    let ancho = DERECHA - x - 10.0;
    let hecha = letras.recortar(&format!("Generada con {}", m.generador), normal(7.5), ancho)?;
    d.push(texto([x + 10.0, base - 8.0], hecha, TENUE));
    let libre = "Software libre de topografía y movimiento de tierras (GPL-3.0)";
    d.push(texto(
        [x + 10.0, base + 2.0],
        letras.renglon(libre, normal(7.5))?,
        TENUE,
    ));
    Ok(d)
}

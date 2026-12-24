// SPDX-License-Identifier: GPL-3.0-or-later
//! Láminas a escala: el marco, el rótulo y lo que quien llama dibuja adentro, en milímetros de papel.

use crate::letra::{Estilo, Letras, normal};
use crate::lienzo::{
    ACENTO, BLANCO, Color, Dibujo, Ficha, LINEA, Lienzo, Linea, Marca, TENUE, TEXTO, TINTA, caja, color, raya, texto,
};
use crate::planta::aligerar;
use crate::{Clase, Fecha};

/// Puntos tipográficos de un milímetro.
const MM: f64 = 72.0 / 25.4;
/// Margen de la hoja: más ancho a la izquierda, para encarpetar.
const MARGEN: [f64; 2] = [20.0, 10.0];
/// Alto del rótulo, al pie de la hoja.
const ROTULO: f64 = 22.0;

/// Un juego de láminas del mismo tamaño. [`escribir`] lo pasa a PDF, una por página.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laminas {
    /// Ancho y alto del papel, en milímetros.
    pub papel: [f64; 2],
    pub proyecto: String,
    /// Ubicación, comitente, profesional: lo que se sepa.
    pub datos: Vec<(String, String)>,
    pub fecha: Fecha,
    pub sistema: String,
    pub generador: String,
    /// Advertencia que va en el rótulo de todas.
    pub nota: String,
    pub laminas: Vec<Lamina>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lamina {
    pub titulo: String,
    /// Como se escribe en el rótulo: `1:500`.
    pub escala: String,
    /// Se dibuja en este orden. Lo que sale del área de dibujo se corta.
    pub trazos: Vec<EnPapel>,
}

/// Dibujo en milímetros, desde la esquina de arriba a la izquierda del área de dibujo.
#[derive(Clone, Debug, PartialEq)]
pub enum EnPapel {
    Linea {
        pluma: Pluma,
        puntos: Vec<[f64; 2]>,
        cerrada: bool,
    },
    Relleno {
        tono: Tono,
        puntos: Vec<[f64; 2]>,
    },
    Texto(Letrero),
    /// Hasta el próximo `Fin`, nada sale de la caja: izquierda, arriba, ancho y alto.
    Recorte([f64; 4]),
    Fin,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Letrero {
    /// Mitad de la altura del texto; a lo largo, según `ancla`.
    pub en: [f64; 2],
    pub texto: String,
    /// Tamaño de la letra.
    pub tam: f64,
    pub negrita: bool,
    /// 0 empieza en `en`, 0,5 queda centrado, 1 termina ahí.
    pub ancla: f64,
    /// Grados en sentido antihorario.
    pub giro: f64,
    pub pluma: Pluma,
    /// Borde blanco, para que se lea sobre otras líneas.
    pub halo: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pluma {
    /// Como en las plantas de la memoria.
    De(Clase),
    /// Marcos, ejes de un gráfico, texto común.
    Marco,
    Fina,
    Rejilla,
    /// El terreno en un perfil o una sección.
    Terreno,
    /// La superficie final en un perfil o una sección.
    Final,
    /// Superficie de las plataformas en el perfil de un camino.
    Obra,
    /// Prolongaciones y límites entre láminas.
    Cortada,
    Texto,
    Tenue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tono {
    Corte,
    Relleno,
    Calzada,
    Tinta,
}

impl Pluma {
    fn linea(self) -> Linea {
        let (color, grosor, guion) = match self {
            Self::De(c) => return c.linea(),
            Self::Marco => (TINTA, 0.7, None),
            Self::Fina => (TINTA, 0.35, None),
            Self::Rejilla => (LINEA, 0.35, None),
            Self::Terreno => (color(0x57_4A42), 0.9, None),
            Self::Final => (ACENTO, 1.3, None),
            Self::Obra => (color(0x26_799E), 0.8, Some([5.0, 2.5])),
            Self::Cortada => (TINTA, 0.6, Some([7.0, 3.0])),
            Self::Texto => (TEXTO, 0.5, None),
            Self::Tenue => (TENUE, 0.5, None),
        };
        Linea { color, grosor, guion }
    }
}

impl Tono {
    fn color(self) -> Color {
        color(match self {
            Self::Corte => 0xF3_D5D1,
            Self::Relleno => 0xD0_E2EB,
            Self::Calzada => 0xE6_E3E1,
            Self::Tinta => 0x3B_2820,
        })
    }
}

/// Ancho y alto del área de dibujo de un papel, en milímetros.
pub fn area_de_dibujo(papel: [f64; 2]) -> [f64; 2] {
    [papel[0] - MARGEN[0] - MARGEN[1], papel[1] - 2.0 * MARGEN[1] - ROTULO]
}

fn revisar(l: &Laminas) -> Result<(), String> {
    let [w, h] = area_de_dibujo(l.papel);
    if !(w.is_finite() && h.is_finite() && w >= 100.0 && h >= 60.0 && l.papel.iter().all(|v| *v <= 5000.0)) {
        return Err("El papel de las láminas es demasiado chico o demasiado grande.".to_owned());
    }
    if l.laminas.is_empty() {
        return Err("No hay nada para poner en una lámina.".to_owned());
    }
    for (i, a) in l.laminas.iter().enumerate() {
        let vale = |v: &[[f64; 2]]| v.iter().flatten().all(|n| n.is_finite());
        let mut abiertos = 0i32;
        let bien = a.trazos.iter().all(|t| match t {
            EnPapel::Linea { puntos, .. } | EnPapel::Relleno { puntos, .. } => vale(puntos),
            EnPapel::Texto(t) => vale(&[t.en, [t.tam, t.giro]]) && t.ancla.is_finite() && t.tam > 0.0,
            EnPapel::Recorte([x, y, w, h]) => {
                abiertos += 1;
                vale(&[[*x, *y]]) && *w > 0.0 && *h > 0.0
            }
            EnPapel::Fin => {
                abiertos -= 1;
                abiertos >= 0
            }
        });
        if !bien || abiertos != 0 {
            return Err(format!(
                "La lámina {} «{}» tiene un dibujo que no es válido.",
                i + 1,
                a.titulo
            ));
        }
    }
    Ok(())
}

/// Dibuja en milímetros desde `o`, que está en puntos.
fn pasar(t: &EnPapel, o: [f64; 2], letras: &Letras) -> Result<Option<Dibujo>, String> {
    let p = |q: &[f64; 2]| [(o[0] + q[0] * MM) as f32, (o[1] + q[1] * MM) as f32];
    Ok(Some(match t {
        EnPapel::Linea { puntos, .. } | EnPapel::Relleno { puntos, .. } if puntos.len() < 2 => return Ok(None),
        EnPapel::Linea { pluma, puntos, cerrada } => Dibujo::Camino {
            partes: vec![aligerar(puntos.iter().map(p))],
            cerrado: *cerrada,
            relleno: None,
            linea: Some(pluma.linea()),
        },
        EnPapel::Relleno { tono, puntos } => Dibujo::Camino {
            partes: vec![puntos.iter().map(p).collect()],
            cerrado: true,
            relleno: Some(tono.color()),
            linea: None,
        },
        EnPapel::Texto(t) => {
            let estilo = Estilo {
                negrita: t.negrita,
                ..normal((t.tam * MM) as f32)
            };
            let r = letras.renglon(&t.texto, estilo)?;
            let en = p(&t.en);
            // La línea de base queda por debajo de la mitad de la altura.
            let (s, c) = (t.giro as f32).to_radians().sin_cos();
            let (a, b) = (r.ancho * t.ancla as f32, estilo.tam * 0.36);
            Dibujo::Texto {
                en: [en[0] - a * c + b * s, en[1] + a * s + b * c],
                renglon: r,
                color: t.pluma.linea().color,
                giro: t.giro as f32,
                halo: t.halo,
            }
        }
        EnPapel::Recorte([x, y, w, h]) => {
            let [x, y] = p(&[*x, *y]);
            Dibujo::Recorte([x, y, (w * MM) as f32, (h * MM) as f32])
        }
        EnPapel::Fin => Dibujo::FinRecorte,
    }))
}

/// Casilla del rótulo: el nombre chico arriba y el valor abajo.
fn casilla(
    v: &mut Vec<Dibujo>,
    c: [f32; 4],
    nombre: &str,
    valor: &str,
    tam: f32,
    letras: &Letras,
) -> Result<(), String> {
    const AIRE: f32 = 5.0;
    let [x, y, w, h] = c;
    v.push(raya([x, y], [x, y + h], TINTA, 0.35));
    v.push(texto([x + AIRE, y + 9.0], letras.renglon(nombre, normal(5.5))?, TENUE));
    let mut estilo = Estilo {
        negrita: true,
        ..normal(tam)
    };
    // En dos renglones si no entra, y más chico si tampoco.
    let mut r = letras.partir(valor, estilo, w - 2.0 * AIRE)?;
    while r.len() > 2 && estilo.tam > 5.0 {
        estilo.tam -= 0.5;
        r = letras.partir(valor, estilo, w - 2.0 * AIRE)?;
    }
    if r.len() > 2 {
        let resto: Vec<String> = r.drain(1..).map(|q| q.texto).collect();
        r.push(letras.recortar(&resto.join(" "), estilo, w - 2.0 * AIRE)?);
    }
    let alto = estilo.tam * 1.2;
    let mut base = y + 12.0 + (h - 14.0 - alto * r.len() as f32) / 2.0 + estilo.tam * 0.95;
    for q in r {
        v.push(texto([x + AIRE, base], q, TEXTO));
        base += alto;
    }
    Ok(())
}

fn rotulo(l: &Laminas, i: usize, letras: &Letras) -> Result<Vec<Dibujo>, String> {
    let [w, h] = l.papel.map(|v| v * MM);
    let (izquierda, margen) = ((MARGEN[0] * MM) as f32, (MARGEN[1] * MM) as f32);
    let ancho = w as f32 - izquierda - margen;
    let alto = (ROTULO * MM) as f32;
    let y = h as f32 - margen - alto;
    let a = &l.laminas[i];
    let f = l.fecha;
    let mut v = vec![raya([izquierda, y], [izquierda + ancho, y], TINTA, 1.0)];
    // Partes del ancho: la obra y el título se llevan casi todo.
    let mut casillas = vec![("OBRA", l.proyecto.clone(), 24.0), ("LÁMINA", a.titulo.clone(), 22.0)];
    let datos: Vec<String> = l.datos.iter().map(|(n, d)| format!("{n}: {d}")).collect();
    if !datos.is_empty() {
        casillas.push(("DATOS", datos.join("\n"), 20.0));
    }
    casillas.push(("ESCALA", a.escala.clone(), 13.0));
    casillas.push(("COORDENADAS", l.sistema.clone(), 14.0));
    casillas.push(("FECHA", format!("{:02}/{:02}/{}", f.dia, f.mes, f.anio), 9.0));
    casillas.push(("N.º", format!("{} de {}", i + 1, l.laminas.len()), 8.0));
    let total: f32 = casillas.iter().map(|c| c.2).sum();
    let pie = 11.0;
    let mut x = izquierda;
    for (nombre, valor, parte) in casillas {
        let w = ancho * parte / total;
        if nombre == "DATOS" {
            v.push(raya([x, y], [x, y + alto - pie], TINTA, 0.35));
            let paso = ((alto - pie - 6.0) / valor.lines().count() as f32).min(14.0);
            for (k, renglon) in valor.lines().enumerate() {
                let r = letras.recortar(renglon, normal(6.5), w - 10.0)?;
                v.push(texto([x + 5.0, y + 10.0 + paso * k as f32], r, TEXTO));
            }
        } else {
            let tam = if matches!(nombre, "OBRA" | "LÁMINA") { 9.5 } else { 8.0 };
            casilla(&mut v, [x, y, w, alto - pie], nombre, &valor, tam, letras)?;
        }
        x += w;
    }
    v.push(raya(
        [izquierda, y + alto - pie],
        [izquierda + ancho, y + alto - pie],
        TINTA,
        0.35,
    ));
    let nota = format!("Hecha con {}. {}", l.generador, l.nota);
    let r = letras.recortar(&nota, normal(5.5), ancho - 10.0)?;
    v.push(texto([izquierda + 5.0, y + alto - 3.6], r, TENUE));
    let marco = [izquierda, margen, ancho, h as f32 - 2.0 * margen];
    v.push(caja(
        marco,
        None,
        Some(Linea {
            color: TINTA,
            grosor: 1.2,
            guion: None,
        }),
    ));
    Ok(v)
}

/// El PDF con una lámina por página, al tamaño del papel: impreso al 100 % queda a escala.
pub fn escribir(l: &Laminas, letras: &Letras) -> Result<Vec<u8>, String> {
    revisar(l)?;
    let o = MARGEN.map(|m| m * MM);
    let area = area_de_dibujo(l.papel);
    let mut lienzo = Lienzo {
        hoja: l.papel.map(|v| (v * MM) as f32),
        ..Lienzo::default()
    };
    for (i, a) in l.laminas.iter().enumerate() {
        let hoja = [0.0, 0.0, lienzo.hoja[0], lienzo.hoja[1]];
        let mut v = vec![caja(hoja, Some(BLANCO), None)];
        let todo = EnPapel::Recorte([0.0, 0.0, area[0], area[1]]);
        v.extend(pasar(&todo, o, letras)?);
        for t in &a.trazos {
            v.extend(pasar(t, o, letras)?);
        }
        v.push(Dibujo::FinRecorte);
        v.extend(rotulo(l, i, letras)?);
        lienzo.paginas.push(v);
        lienzo.marcas.push(Marca {
            texto: format!("{}. {}", i + 1, a.titulo),
            nivel: 0,
            pagina: i,
            y: 0.0,
        });
    }
    let ficha = Ficha {
        titulo: format!("{} · Láminas", l.proyecto),
        generador: l.generador.clone(),
        fecha: l.fecha,
    };
    lienzo.pdf(&ficha, letras)
}

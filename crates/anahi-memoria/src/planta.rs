// SPDX-License-Identifier: GPL-3.0-or-later
//! La planta: grilla de coordenadas, mapa de corte y relleno, trazos, rótulos, escala y referencias.

use crate::letra::{Estilo, Renglon, negrita, normal};
use crate::lienzo::{BLANCO, Color, Dibujo, LINEA, Linea, TENUE, TEXTO, TINTA, aclarar, caja, color, raya, texto};
use crate::pagina::{ANCHO, Hoja, IZQUIERDA};
use crate::{Clase, Mapa, Planta, numero};

/// Puntos tipográficos de un metro de papel.
const PUNTOS_POR_METRO: f64 = 72.0 / 0.0254;
/// Lugar para los nortes a la izquierda del marco.
const MARGEN: f32 = 46.0;
const ALTO_MAXIMO: f32 = 430.0;
const ALTO_MINIMO: f32 = 120.0;
/// Aire entre lo dibujado y el marco.
const AIRE: f32 = 4.0;
/// Separación mínima de la grilla.
const GRILLA: f64 = 45.0;
const CORTE: Color = color(0xC0392B);
const RELLENO: Color = color(0x26799E);
const LETRA: Estilo = normal(7.5);
const FILA: f32 = 15.0;

impl Clase {
    pub fn nombre(self) -> &'static str {
        match self {
            Self::Triangulo => "Triángulos",
            Self::Curva => "Curva de nivel",
            Self::CurvaMaestra => "Curva maestra",
            Self::Breakline => "Breakline",
            Self::Contorno => "Contorno",
            Self::Hueco => "Hueco",
            Self::Plataforma => "Plataforma",
            Self::PieCorte => "Pie de talud en corte",
            Self::PieRelleno => "Pie de talud en relleno",
            Self::Banqueta => "Banqueta o franja",
            Self::Eje => "Eje",
            Self::BordeDeCamino => "Borde del camino",
            Self::Muro => "Muro",
            Self::Lote => "Lindero",
            Self::RedCloacal => "Red cloacal",
            Self::RedPluvial => "Red pluvial",
            Self::RedDeAgua => "Agua potable",
            Self::RedDeIncendio => "Incendio",
            Self::Seccion => "Sección",
            Self::Punto => "Punto",
            Self::PuntoExcluido => "Punto excluido",
        }
    }

    /// Los colores son los de la ventana, en su tema claro.
    pub(crate) fn linea(self) -> Linea {
        let (c, grosor, guion) = match self {
            Self::Triangulo => (0xCDC4BC, 0.25, None),
            Self::Curva => (0xD99A80, 0.4, None),
            Self::CurvaMaestra => (0xB4532F, 0.8, None),
            Self::Breakline => (0x574A42, 0.8, None),
            Self::Contorno => (0x1F1713, 0.8, Some([5.0, 2.5])),
            Self::Hueco => (0x776A61, 0.8, Some([2.0, 2.0])),
            Self::Plataforma => (0xC25934, 1.4, None),
            Self::PieCorte => (0xC0392B, 1.0, None),
            Self::PieRelleno => (0x26799E, 1.0, None),
            Self::Banqueta => (0xC25934, 0.5, None),
            Self::Eje => (0xC25934, 1.0, None),
            Self::BordeDeCamino => (0x55504D, 0.5, None),
            Self::Muro => (0x1F1713, 2.0, None),
            Self::Lote => (0x6A4C93, 1.0, None),
            // Con rayas distintas, para que se reconozcan también en blanco y negro.
            Self::RedCloacal => (0x6F4B9B, 1.4, None),
            Self::RedPluvial => (0x26799E, 1.4, Some([9.0, 2.5])),
            Self::RedDeAgua => (0x2F7D4F, 1.4, Some([5.0, 2.0])),
            Self::RedDeIncendio => (0xB0307A, 1.4, Some([2.5, 1.8])),
            Self::Seccion => (0x1F1713, 0.9, Some([8.0, 3.0])),
            Self::Punto => (0x574A42, 0.5, None),
            Self::PuntoExcluido => (0xC25934, 0.8, None),
        };
        Linea {
            color: color(c),
            grosor,
            guion,
        }
    }

    fn es_punto(self) -> bool {
        matches!(self, Self::Punto | Self::PuntoExcluido)
    }
}

/// Una cruz por punto; los excluidos, girada, para distinguirlos también en blanco y negro.
fn cruces(clase: Clase, puntos: impl Iterator<Item = [f32; 2]>) -> Dibujo {
    let [a, b] = if clase == Clase::Punto {
        [[1.6, 0.0], [0.0, 1.6]]
    } else {
        [[1.8, 1.8], [1.8, -1.8]]
    };
    Dibujo::Camino {
        partes: puntos
            .flat_map(|[x, y]| [a, b].map(|d| vec![[x - d[0], y - d[1]], [x + d[0], y + d[1]]]))
            .collect(),
        cerrado: false,
        relleno: None,
        linea: Some(clase.linea()),
    }
}

/// Primer valor de `serie` por una potencia de diez que cumple `sirve`, desde `10^desde`.
fn redondo(serie: &[f64], desde: i32, sirve: impl Fn(f64) -> bool) -> Option<f64> {
    (desde..15)
        .flat_map(|k| serie.iter().map(move |s| s * 10_f64.powi(k)))
        .find(|v| sirve(*v))
}

fn limites(p: &Planta) -> [[f64; 2]; 2] {
    let mut l = [[f64::INFINITY; 2], [f64::NEG_INFINITY; 2]];
    let mut sumar = |q: [f64; 2]| {
        for i in 0..2 {
            l[0][i] = l[0][i].min(q[i]);
            l[1][i] = l[1][i].max(q[i]);
        }
    };
    p.trazos.iter().flat_map(|t| &t.puntos).for_each(|q| sumar(*q));
    p.rotulos.iter().for_each(|r| sumar(r.en));
    if let Some(m) = &p.mapa {
        let [a, b] = caja_mapa(m);
        sumar(a);
        sumar(b);
    }
    l
}

/// Cada nodo ocupa un cuadrado centrado en él.
fn caja_mapa(m: &Mapa) -> [[f64; 2]; 2] {
    let medio = m.paso / 2.0;
    let lado = [m.columnas, m.dz.len() / m.columnas].map(|n| n as f64 * m.paso);
    let a = [m.esquina[0] - medio, m.esquina[1] - medio];
    [a, [a[0] + lado[0], a[1] + lado[1]]]
}

fn color_mapa(dz: f64, tope: f64) -> Color {
    let fuerza = (dz.abs() / tope).min(1.0) as f32 * 0.8;
    aclarar(if dz < 0.0 { CORTE } else { RELLENO }, fuerza)
}

fn centrado(en: [f32; 2], r: Renglon, c: Color) -> Dibujo {
    texto([en[0] - r.ancho / 2.0, en[1]], r, c)
}

pub fn dibujar(h: &mut Hoja<'_>, p: &Planta) -> Result<(), String> {
    let error = || format!("La planta «{}» es demasiado grande para una hoja.", p.titulo);
    let [min, max] = limites(p);
    let centro = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0];
    let lado = [(max[0] - min[0]).max(1e-3), (max[1] - min[1]).max(1e-3)];
    let util = [ANCHO - MARGEN - 2.0 * AIRE, ALTO_MAXIMO - 2.0 * AIRE].map(f64::from);
    let escala = redondo(&[1.0, 1.25, 1.5, 2.0, 2.5, 5.0, 7.5], 1, |e| {
        (0..2).all(|i| lado[i] * PUNTOS_POR_METRO / e <= util[i])
    })
    .ok_or_else(error)?;
    let k = PUNTOS_POR_METRO / escala;
    let alto = ((lado[1] * k) as f32 + 2.0 * AIRE).max(ALTO_MINIMO);

    let mut clases: Vec<Clase> = Vec::new();
    for t in p.trazos.iter().filter(|t| !t.puntos.is_empty()) {
        if !clases.contains(&t.clase) {
            clases.push(t.clase);
        }
    }
    let referencias = referencias(h, &clases)?;

    let filas = 1 + referencias.len() + usize::from(p.mapa.is_some());
    h.epigrafe(&p.titulo)?;
    h.reservar(alto + 16.0 + filas as f32 * FILA + 8.0);
    let marco = [IZQUIERDA + MARGEN, h.y, ANCHO - MARGEN, alto];
    let medio = [marco[0] + marco[2] / 2.0, marco[1] + alto / 2.0];
    // La resta va en f64: un norte de siete cifras no entra en f32 con milímetros.
    let papel = |q: [f64; 2]| {
        [
            medio[0] + ((q[0] - centro[0]) * k) as f32,
            medio[1] - ((q[1] - centro[1]) * k) as f32,
        ]
    };

    h.poner(caja(marco, Some(BLANCO), None));
    let paso = redondo(&[1.0, 2.0, 5.0], -4, |v| v * k >= GRILLA).ok_or_else(error)?;
    grilla(h, marco, centro, k, paso)?;
    h.poner(Dibujo::Recorte(marco));
    if let Some(m) = &p.mapa {
        h.poner(imagen_mapa(m, papel));
    }
    for t in p.trazos.iter().filter(|t| !t.puntos.is_empty()) {
        let puntos = t.puntos.iter().map(|q| papel(*q));
        h.poner(if t.clase.es_punto() {
            cruces(t.clase, puntos)
        } else {
            Dibujo::Camino {
                partes: vec![aligerar(puntos)],
                cerrado: t.cerrado,
                relleno: None,
                linea: Some(t.clase.linea()),
            }
        });
    }
    for r in &p.rotulos {
        let renglon = h.letras.renglon(&r.texto.texto(), normal(6.5))?;
        let en = papel(r.en);
        // Centrado también con giro: se corre medio ancho a lo largo del texto y media altura hacia abajo.
        let (s, c) = (r.giro as f32).to_radians().sin_cos();
        let (a, b) = (renglon.ancho / 2.0, 2.3);
        h.poner(Dibujo::Texto {
            en: [en[0] - a * c + b * s, en[1] + a * s + b * c],
            renglon,
            color: r.clase.linea().color,
            giro: r.giro as f32,
            halo: true,
        });
    }
    h.poner(Dibujo::FinRecorte);
    h.poner(caja(
        marco,
        None,
        Some(Linea {
            color: TINTA,
            grosor: 0.7,
            guion: None,
        }),
    ));

    h.y += alto + 16.0;
    pie(h, marco, escala, paso, k)?;
    h.y += FILA;
    if let Some(m) = &p.mapa {
        rampa(h, marco[0], m.tope)?;
        h.y += FILA;
    }
    for fila in referencias {
        let mut x = marco[0];
        for (clase, r) in fila {
            let y = h.y + FILA / 2.0;
            h.poner(if clase.es_punto() {
                cruces(clase, std::iter::once([x + 8.0, y]))
            } else {
                Dibujo::Camino {
                    partes: vec![vec![[x, y], [x + 16.0, y]]],
                    cerrado: false,
                    relleno: None,
                    linea: Some(clase.linea()),
                }
            });
            let ancho = r.ancho;
            h.poner(texto([x + 21.0, y + 2.7], r, TEXTO));
            x += ancho + 37.0;
        }
        h.y += FILA;
    }
    h.y += 8.0;
    Ok(())
}

/// Saca los vértices que en el papel caen encima del anterior. Una curva de un levantamiento denso trae miles.
pub fn aligerar(puntos: impl Iterator<Item = [f32; 2]>) -> Vec<[f32; 2]> {
    let mut salida: Vec<[f32; 2]> = Vec::new();
    let mut salteado = None;
    for q in puntos {
        match salida.last() {
            Some(u) if (q[0] - u[0]).hypot(q[1] - u[1]) < 0.05 => salteado = Some(q),
            _ => {
                salida.push(q);
                salteado = None;
            }
        }
    }
    salida.extend(salteado);
    salida
}

/// Las referencias repartidas en filas.
fn referencias(h: &Hoja<'_>, clases: &[Clase]) -> Result<Vec<Vec<(Clase, Renglon)>>, String> {
    let mut filas: Vec<Vec<(Clase, Renglon)>> = Vec::new();
    let mut x = f32::INFINITY;
    for c in clases {
        let r = h.letras.renglon(c.nombre(), LETRA)?;
        let ancho = r.ancho + 37.0;
        if x + ancho > ANCHO - MARGEN {
            filas.push(Vec::new());
            x = 0.0;
        }
        x += ancho;
        if let Some(f) = filas.last_mut() {
            f.push((*c, r));
        }
    }
    Ok(filas)
}

fn grilla(h: &mut Hoja<'_>, marco: [f32; 4], centro: [f64; 2], k: f64, paso: f64) -> Result<(), String> {
    let [x0, y0, w, alto] = marco;
    let decimales = (-paso.log10().floor()).max(0.0) as usize;
    let estilo = normal(6.0);
    let multiplos = |c: f64, largo: f32| {
        let medio = f64::from(largo) / 2.0 / k;
        ((c - medio) / paso).ceil() as i64..=((c + medio) / paso).floor() as i64
    };
    for i in multiplos(centro[0], w) {
        let este = i as f64 * paso;
        let x = x0 + w / 2.0 + ((este - centro[0]) * k) as f32;
        h.poner(raya([x, y0], [x, y0 + alto], LINEA, 0.35));
        let r = h.letras.renglon(&numero(este, decimales), estilo)?;
        h.poner(centrado([x, y0 + alto + 9.0], r, TENUE));
    }
    for i in multiplos(centro[1], alto) {
        let norte = i as f64 * paso;
        let y = y0 + alto / 2.0 - ((norte - centro[1]) * k) as f32;
        h.poner(raya([x0, y], [x0 + w, y], LINEA, 0.35));
        let r = h.letras.renglon(&numero(norte, decimales), estilo)?;
        h.poner(texto([x0 - 4.0 - r.ancho, y + 2.1], r, TENUE));
    }
    Ok(())
}

fn imagen_mapa(m: &Mapa, papel: impl Fn([f64; 2]) -> [f32; 2]) -> Dibujo {
    let mut rgba = Vec::with_capacity(m.dz.len() * 4);
    // La imagen va desde arriba y el mapa desde el sur.
    for fila in m.dz.chunks(m.columnas).rev() {
        for dz in fila {
            match dz {
                Some(v) => {
                    rgba.extend(color_mapa(*v, m.tope));
                    rgba.push(255);
                }
                None => rgba.extend([255, 255, 255, 0]),
            }
        }
    }
    let [a, b] = caja_mapa(m).map(papel);
    Dibujo::Imagen {
        caja: [a[0], b[1], b[0] - a[0], a[1] - b[1]],
        pixeles: [m.columnas as u32, (m.dz.len() / m.columnas) as u32],
        rgba,
    }
}

/// Escala, barra y norte.
fn pie(h: &mut Hoja<'_>, marco: [f32; 4], escala: f64, paso: f64, k: f64) -> Result<(), String> {
    let base = h.y + 10.0;
    let r = h
        .letras
        .renglon(&format!("Escala 1:{}", numero(escala, 0)), negrita(8.0))?;
    let x = marco[0] + r.ancho + 18.0;
    h.poner(texto([marco[0], base], r, TEXTO));
    let largo = (paso * k) as f32;
    let y = base - 2.5;
    for (a, b) in [([x, y], [x + largo, y])]
        .into_iter()
        .chain([x, x + largo].map(|x| ([x, y - 2.5], [x, y + 2.5])))
    {
        h.poner(raya(a, b, TINTA, 0.9));
    }
    let decimales = (-paso.log10().floor()).max(0.0) as usize;
    let r = h.letras.renglon(&format!("{} m", numero(paso, decimales)), LETRA)?;
    h.poner(texto([x + largo + 6.0, base], r, TEXTO));

    let r = h.letras.renglon("N", negrita(8.0))?;
    let derecha = marco[0] + marco[2];
    let x = derecha - r.ancho;
    h.poner(texto([x, base], r, TINTA));
    h.poner(Dibujo::Camino {
        partes: vec![vec![
            [x - 8.0, base - 9.0],
            [x - 4.5, base + 1.0],
            [x - 11.5, base + 1.0],
        ]],
        cerrado: true,
        relleno: Some(TINTA),
        linea: None,
    });
    Ok(())
}

/// Referencia de colores del mapa.
fn rampa(h: &mut Hoja<'_>, x: f32, tope: f64) -> Result<(), String> {
    const PASOS: i16 = 40;
    const ANCHO_RAMPA: f32 = 120.0;
    let base = h.y + 10.0;
    // Los decimales justos para que el extremo no se redondee: 1,5 y no 2.
    let decimales = (0..3)
        .find(|d| (tope * 10_f64.powi(*d)).fract().abs() < 1e-9)
        .unwrap_or(3) as usize;
    let izquierda = h
        .letras
        .renglon(&format!("Corte {} m", numero(-tope, decimales)), LETRA)?;
    let derecha = h
        .letras
        .renglon(&format!("+{} m Relleno", numero(tope, decimales)), LETRA)?;
    let inicio = x + izquierda.ancho + 6.0;
    h.poner(texto([x, base], izquierda, CORTE));
    let ancho = ANCHO_RAMPA / f32::from(PASOS);
    for i in 0..PASOS {
        let dz = (f64::from(i) + 0.5) / f64::from(PASOS) * 2.0 - 1.0;
        let caja_paso = [inicio + f32::from(i) * ancho, base - 7.0, ancho + 0.1, 8.0];
        h.poner(caja(caja_paso, Some(color_mapa(dz, 1.0)), None));
    }
    h.poner(texto([inicio + ANCHO_RAMPA + 6.0, base], derecha, RELLENO));
    Ok(())
}

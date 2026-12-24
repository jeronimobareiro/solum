// SPDX-License-Identifier: GPL-3.0-or-later
//! Lo dibujado en cada página, y su paso a PDF. Medidas en puntos, desde la esquina de arriba a la izquierda.

use krilla::annotation::{LinkAnnotation, Target};
use krilla::color::rgb;
use krilla::destination::{Destination, XyzDestination};
use krilla::geom::{PathBuilder, Point, Rect, Size, Transform};
use krilla::metadata::{DateTime, Metadata};
use krilla::num::NormalizedF32;
use krilla::outline::{Outline, OutlineNode};
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, LineCap, LineJoin, Stroke, StrokeDash};
use krilla::surface::Surface;

use crate::Fecha;
use crate::letra::{Letras, Renglon};

pub const HOJA: [f32; 2] = [595.276, 841.89];

pub type Color = [u8; 3];

pub const fn color(rgb: u32) -> Color {
    let [_, r, g, b] = rgb.to_be_bytes();
    [r, g, b]
}

/// `c` mezclado con blanco: 1 es el color, 0 es blanco.
pub fn aclarar(c: Color, fuerza: f32) -> Color {
    c.map(|v| (255.0 - fuerza.clamp(0.0, 1.0) * (255.0 - f32::from(v))).round() as u8)
}

pub const TINTA: Color = color(0x3B2820);
pub const ACENTO: Color = color(0xC25934);
pub const ACENTO_OSCURO: Color = color(0x8E4029);
pub const TEXTO: Color = color(0x1F1713);
pub const TENUE: Color = color(0x6B5E55);
pub const LINEA: Color = color(0xDDD4CD);
pub const FONDO: Color = color(0xF6F1ED);
pub const FONDO_AVISO: Color = color(0xFBEEE8);
pub const BLANCO: Color = color(0xFFFFFF);

#[derive(Clone, Copy, Debug)]
pub struct Linea {
    pub color: Color,
    pub grosor: f32,
    /// Largo de cada guion y de cada hueco.
    pub guion: Option<[f32; 2]>,
}

pub enum Dibujo {
    Texto {
        en: [f32; 2],
        renglon: Renglon,
        color: Color,
        /// Grados en sentido antihorario alrededor de `en`.
        giro: f32,
        /// Borde blanco, para que se lea sobre otras líneas.
        halo: bool,
    },
    Camino {
        partes: Vec<Vec<[f32; 2]>>,
        cerrado: bool,
        relleno: Option<Color>,
        linea: Option<Linea>,
    },
    Imagen {
        /// Izquierda, arriba, ancho y alto.
        caja: [f32; 4],
        pixeles: [u32; 2],
        rgba: Vec<u8>,
    },
    /// Hasta el próximo `FinRecorte`, nada sale de la caja.
    Recorte([f32; 4]),
    FinRecorte,
}

pub fn caja(c: [f32; 4], relleno: Option<Color>, linea: Option<Linea>) -> Dibujo {
    let [x, y, w, h] = c;
    Dibujo::Camino {
        partes: vec![vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]],
        cerrado: true,
        relleno,
        linea,
    }
}

pub fn raya(a: [f32; 2], b: [f32; 2], color: Color, grosor: f32) -> Dibujo {
    Dibujo::Camino {
        partes: vec![vec![a, b]],
        cerrado: false,
        relleno: None,
        linea: Some(Linea {
            color,
            grosor,
            guion: None,
        }),
    }
}

pub fn texto(en: [f32; 2], renglon: Renglon, color: Color) -> Dibujo {
    Dibujo::Texto {
        en,
        renglon,
        color,
        giro: 0.0,
        halo: false,
    }
}

/// Lugar de un título, para el índice y los marcadores.
#[derive(Clone, Debug)]
pub struct Marca {
    pub texto: String,
    pub nivel: usize,
    pub pagina: usize,
    pub y: f32,
}

/// Zona que lleva a otra parte del documento.
pub struct Enlace {
    pub pagina: usize,
    pub caja: [f32; 4],
    /// Página y altura.
    pub destino: (usize, f32),
}

/// Lo que el PDF dice de sí mismo.
pub struct Ficha {
    pub titulo: String,
    pub generador: String,
    pub fecha: Fecha,
}

pub struct Lienzo {
    pub hoja: [f32; 2],
    pub paginas: Vec<Vec<Dibujo>>,
    pub marcas: Vec<Marca>,
    pub enlaces: Vec<Enlace>,
}

impl Default for Lienzo {
    fn default() -> Self {
        Self {
            hoja: HOJA,
            paginas: Vec::new(),
            marcas: Vec::new(),
            enlaces: Vec::new(),
        }
    }
}

fn relleno(c: Color) -> Fill {
    Fill {
        paint: rgb::Color::new(c[0], c[1], c[2]).into(),
        opacity: NormalizedF32::ONE,
        rule: FillRule::NonZero,
    }
}

fn trazo(l: Linea) -> Stroke {
    Stroke {
        paint: rgb::Color::new(l.color[0], l.color[1], l.color[2]).into(),
        width: l.grosor,
        miter_limit: 4.0,
        line_cap: if l.guion.is_some() {
            LineCap::Butt
        } else {
            LineCap::Round
        },
        line_join: LineJoin::Round,
        opacity: NormalizedF32::ONE,
        dash: l.guion.map(|g| StrokeDash {
            array: g.to_vec(),
            offset: 0.0,
        }),
    }
}

fn dibujar(s: &mut Surface<'_>, d: Dibujo, letras: &Letras) {
    match d {
        Dibujo::Texto {
            en,
            renglon: r,
            color,
            giro,
            halo,
        } => {
            if r.glifos.is_empty() {
                return;
            }
            s.push_transform(&Transform::from_rotate_at(-giro, en[0], en[1]));
            let en = Point::from_xy(en[0], en[1]);
            let letra = letras.pdf(r.estilo.negrita);
            if halo {
                // Como contorno y no como texto: si no, el rótulo saldría dos veces al copiarlo.
                s.set_fill(None);
                s.set_stroke(Some(trazo(Linea {
                    color: BLANCO,
                    grosor: 2.2,
                    guion: None,
                })));
                s.draw_glyphs(en, &r.glifos, letra.clone(), &r.texto, r.estilo.tam, true);
            }
            s.set_stroke(None);
            s.set_fill(Some(relleno(color)));
            s.draw_glyphs(en, &r.glifos, letra, &r.texto, r.estilo.tam, false);
            s.pop();
        }
        Dibujo::Camino {
            partes,
            cerrado,
            relleno: color,
            linea,
        } => {
            let mut b = PathBuilder::new();
            for p in partes.iter().filter(|p| p.len() > 1) {
                b.move_to(p[0][0], p[0][1]);
                for q in &p[1..] {
                    b.line_to(q[0], q[1]);
                }
                if cerrado {
                    b.close();
                }
            }
            if let Some(camino) = b.finish() {
                s.set_fill(color.map(relleno));
                s.set_stroke(linea.map(trazo));
                s.draw_path(&camino);
            }
        }
        Dibujo::Imagen {
            caja: [x, y, w, h],
            pixeles,
            rgba,
        } => {
            if let Some(lado) = Size::from_wh(w, h) {
                s.push_transform(&Transform::from_translate(x, y));
                s.draw_image(krilla::image::Image::from_rgba8(rgba, pixeles[0], pixeles[1]), lado);
                s.pop();
            }
        }
        Dibujo::Recorte([x, y, w, h]) => {
            let mut b = PathBuilder::new();
            b.move_to(x, y);
            b.line_to(x + w, y);
            b.line_to(x + w, y + h);
            b.line_to(x, y + h);
            b.close();
            // Las cajas de recorte son las de los dibujos, siempre con área: el camino existe.
            if let Some(camino) = b.finish() {
                s.push_clip_path(&camino, &FillRule::NonZero);
            }
        }
        Dibujo::FinRecorte => s.pop(),
    }
}

fn momento(f: Fecha) -> DateTime {
    let d = f.desfase.unsigned_abs();
    let horas = (d / 60) as i8;
    DateTime::new(f.anio)
        .month(f.mes)
        .day(f.dia)
        .hour(f.hora)
        .minute(f.minuto)
        .second(0)
        .utc_offset_hour(if f.desfase < 0 { -horas } else { horas })
        .utc_offset_minute((d % 60) as u8)
}

impl Lienzo {
    pub fn pdf(self, f: &Ficha, letras: &Letras) -> Result<Vec<u8>, String> {
        let error = || "No se pudo escribir el PDF.".to_owned();
        let mut doc = krilla::Document::new();
        for (i, pagina) in self.paginas.into_iter().enumerate() {
            let hoja = PageSettings::from_wh(self.hoja[0], self.hoja[1]).ok_or_else(error)?;
            let mut p = doc.start_page_with(hoja);
            let mut s = p.surface();
            for d in pagina {
                dibujar(&mut s, d, letras);
            }
            s.finish();
            for e in self.enlaces.iter().filter(|e| e.pagina == i) {
                let [x, y, w, h] = e.caja;
                let zona = Rect::from_xywh(x, y, w, h).ok_or_else(error)?;
                let destino = XyzDestination::new(e.destino.0, Point::from_xy(0.0, e.destino.1));
                p.add_annotation(LinkAnnotation::new(zona, Target::Destination(Destination::Xyz(destino))).into());
            }
            p.finish();
        }

        let mut indice = Outline::new();
        let mut capitulo: Option<OutlineNode> = None;
        for t in self.marcas {
            let nodo = OutlineNode::new(t.texto, XyzDestination::new(t.pagina, Point::from_xy(0.0, t.y)));
            match &mut capitulo {
                Some(c) if t.nivel > 0 => c.push_child(nodo),
                _ => {
                    if let Some(c) = capitulo.replace(nodo) {
                        indice.push_child(c);
                    }
                }
            }
        }
        if let Some(c) = capitulo {
            indice.push_child(c);
        }
        doc.set_outline(indice);
        doc.set_metadata(
            Metadata::new()
                .title(f.titulo.clone())
                .language("es".to_owned())
                .creator(f.generador.clone())
                .creation_date(momento(f.fecha)),
        );
        doc.finish().map_err(|e| format!("{} {e}", error()))
    }
}

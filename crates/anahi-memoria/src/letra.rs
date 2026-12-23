// SPDX-License-Identifier: GPL-3.0-or-later
//! Letras: medir un texto, partirlo en renglones y dejarlo listo para el PDF.
//!
//! El mismo armado de glifos sirve para medir y para dibujar; por eso lo que entra en una columna entra de verdad.

use std::borrow::Cow;

use harfrust::{Buffer, Direction, Feature, Font, ShapeOptions, ShaperFont, Tag, shape};
use krilla::text::{GlyphId, KrillaGlyph};

/// Las dos letras de la memoria, en OpenType o TrueType. Quedan incrustadas solo con los signos que se usan.
pub struct Letras {
    normal: Cara,
    negrita: Cara,
}

struct Cara {
    medida: Font,
    pdf: krilla::text::Font,
}

impl Letras {
    /// Recibe los archivos y no los trae el crate, así la ventana usa los que ya tiene incluidos.
    pub fn nuevas(
        normal: impl Into<Cow<'static, [u8]>>,
        negrita: impl Into<Cow<'static, [u8]>>,
    ) -> Result<Self, String> {
        Ok(Self {
            normal: Cara::nueva(normal.into()).ok_or("La letra normal de la memoria no se puede leer.")?,
            negrita: Cara::nueva(negrita.into()).ok_or("La letra negrita de la memoria no se puede leer.")?,
        })
    }

    fn cara(&self, negrita: bool) -> &Cara {
        if negrita { &self.negrita } else { &self.normal }
    }

    pub(crate) fn pdf(&self, negrita: bool) -> krilla::text::Font {
        self.cara(negrita).pdf.clone()
    }
}

impl Cara {
    fn nueva(datos: Cow<'static, [u8]>) -> Option<Self> {
        let pdf = match &datos {
            Cow::Borrowed(d) => krilla::Data::from(*d),
            Cow::Owned(d) => krilla::Data::from(d.clone()),
        };
        Some(Self {
            medida: Font::new(datos.into_owned(), 0)?,
            pdf: krilla::text::Font::new(pdf, 0)?,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Estilo {
    pub negrita: bool,
    pub tam: f32,
    /// Cifras de igual ancho, para que las columnas de números queden alineadas.
    pub cifras: bool,
}

pub const fn normal(tam: f32) -> Estilo {
    Estilo {
        negrita: false,
        tam,
        cifras: false,
    }
}

pub const fn negrita(tam: f32) -> Estilo {
    Estilo {
        negrita: true,
        tam,
        cifras: false,
    }
}

/// Un renglón armado.
#[derive(Clone, Debug)]
pub struct Renglon {
    pub texto: String,
    pub glifos: Vec<KrillaGlyph>,
    pub ancho: f32,
    pub estilo: Estilo,
}

impl Letras {
    /// Cambia lo que la letra no puede escribir por su código, `[U+4E2D]`, para que no desaparezca del documento.
    fn escribible(&self, texto: &str, negrita: bool) -> String {
        let mapa = self.cara(negrita).medida.charmap();
        let mut s = String::with_capacity(texto.len());
        for c in texto.chars() {
            if c == '\t' {
                s.push(' ');
            } else if !c.is_control() && mapa.map_unicode(c).is_some_and(|g| g.to_u32() != 0) {
                s.push(c);
            } else {
                s.push_str(&format!("[U+{:04X}]", u32::from(c)));
            }
        }
        s
    }

    pub(crate) fn renglon(&self, texto: &str, estilo: Estilo) -> Result<Renglon, String> {
        self.armar(self.escribible(texto, estilo.negrita), estilo)
    }

    fn armar(&self, texto: String, estilo: Estilo) -> Result<Renglon, String> {
        let letra = &self.cara(estilo.negrita).medida;
        let mut b = Buffer::new();
        b.push_str(&texto);
        b.guess_segment_properties();
        b.set_direction(Direction::LeftToRight);
        // Sin alternativas por contexto: Inter cambia «10x20» y «->» por otros signos, y acá se escribe lo que vino.
        let rasgos = [
            Feature::new(Tag::new(b"calt"), 0, ..),
            Feature::new(Tag::new(b"tnum"), u32::from(estilo.cifras), ..),
        ];
        shape(&ShaperFont::new(letra), &mut b, ShapeOptions::new().features(&rasgos))
            .map_err(|_| format!("No se pudo armar el texto «{texto}»."))?;
        let em = f32::from(letra.units_per_em());
        let infos = b.glyph_infos();
        let mut glifos = Vec::with_capacity(infos.len());
        let mut fin = texto.len();
        let mut ancho = 0.0;
        // De atrás para adelante: cada grupo de letras termina donde empieza el siguiente.
        for (i, (g, p)) in infos.iter().zip(b.glyph_positions()).enumerate().rev() {
            let inicio = g.cluster as usize;
            glifos.push(KrillaGlyph::new(
                GlyphId::new(g.glyph_id),
                p.x_advance as f32 / em,
                p.x_offset as f32 / em,
                p.y_offset as f32 / em,
                0.0,
                inicio..fin,
                None,
            ));
            ancho += p.x_advance as f32 / em;
            if i == 0 || infos[i - 1].cluster != g.cluster {
                fin = inicio;
            }
        }
        glifos.reverse();
        Ok(Renglon {
            texto,
            glifos,
            ancho: ancho * estilo.tam,
            estilo,
        })
    }

    /// Parte el texto en renglones de hasta `ancho`. Una palabra más larga se corta; nunca se pierde nada.
    pub(crate) fn partir(&self, texto: &str, estilo: Estilo, ancho: f32) -> Result<Vec<Renglon>, String> {
        let mut salida = Vec::new();
        for parrafo in texto.lines() {
            let parrafo = self.escribible(parrafo, estilo.negrita);
            let mut actual = String::new();
            for palabra in parrafo.split(' ').filter(|p| !p.is_empty()) {
                let junto = if actual.is_empty() {
                    palabra.to_owned()
                } else {
                    format!("{actual} {palabra}")
                };
                if self.armar(junto.clone(), estilo)?.ancho <= ancho {
                    actual = junto;
                    continue;
                }
                if !actual.is_empty() {
                    salida.push(self.armar(std::mem::take(&mut actual), estilo)?);
                }
                for c in palabra.chars() {
                    actual.push(c);
                    if self.armar(actual.clone(), estilo)?.ancho > ancho && actual.chars().nth(1).is_some() {
                        actual.pop();
                        salida.push(self.armar(std::mem::take(&mut actual), estilo)?);
                        actual.push(c);
                    }
                }
            }
            salida.push(self.armar(actual, estilo)?);
        }
        if salida.is_empty() {
            salida.push(self.armar(String::new(), estilo)?);
        }
        Ok(salida)
    }

    /// Un solo renglón que termina en `…` si no entra. Solo para lo que está completo en otra parte del documento.
    pub(crate) fn recortar(&self, texto: &str, estilo: Estilo, ancho: f32) -> Result<Renglon, String> {
        let una_linea = texto.lines().collect::<Vec<_>>().join(" ");
        let entero = self.renglon(&una_linea, estilo)?;
        if entero.ancho <= ancho {
            return Ok(entero);
        }
        let mut s = una_linea;
        while s.pop().is_some() {
            let r = self.renglon(&format!("{}…", s.trim_end()), estilo)?;
            if r.ancho <= ancho {
                return Ok(r);
            }
        }
        self.renglon("…", estilo)
    }
}

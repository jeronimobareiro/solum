// SPDX-License-Identifier: GPL-3.0-or-later
//! Panel para unir puntos por su código: qué línea sale de cada uno.

use std::collections::BTreeMap;

use anahi_codigos::{Codigo, Controles};
use anahi_formato::slm::{Clase, Linea};
use anahi_proyecto::Proyecto;
use eframe::egui::{ComboBox, RichText, TextEdit, Ui};

use crate::config;
use crate::estilo::{Tema, media, num};

const USOS: [(Option<Clase>, &str, &str); 4] = [
    (None, "Solo puntos", "punto"),
    (Some(Clase::Breakline), "Breakline", "breakline"),
    (Some(Clase::Contorno), "Contorno", "contorno"),
    (Some(Clase::Hueco), "Hueco", "hueco"),
];
const ARCHIVO: &str = "codigos.txt";

/// Lo que se recuerda de un código entre un levantamiento y otro.
#[derive(Clone, Debug, Default, PartialEq)]
struct Ficha {
    uso: Option<Clase>,
    descripcion: String,
}

/// Biblioteca de códigos de la persona, en su carpeta de configuración.
#[derive(Default)]
pub struct Biblioteca {
    controles: Controles,
    fichas: BTreeMap<String, Ficha>,
}

impl Biblioteca {
    pub fn leer() -> Self {
        config::leer(ARCHIVO).map_or_else(Self::default, |s| Self::de_texto(&s))
    }

    fn de_texto(s: &str) -> Self {
        let mut b = Self::default();
        for l in s.lines() {
            match *l.split('\t').collect::<Vec<_>>() {
                ["", i, f, c, a] => {
                    let [empieza, termina, cierra, arco] = [i, f, c, a].map(str::to_owned);
                    b.controles = Controles {
                        empieza,
                        termina,
                        cierra,
                        arco,
                    };
                }
                [codigo, uso, descripcion] => {
                    let uso = USOS.iter().find(|(.., k)| *k == uso).and_then(|(u, ..)| *u);
                    let descripcion = descripcion.to_owned();
                    b.fichas.insert(codigo.to_owned(), Ficha { uso, descripcion });
                }
                _ => {}
            }
        }
        b
    }

    fn a_texto(&self) -> String {
        let c = &self.controles;
        let mut s = format!("\t{}\t{}\t{}\t{}\n", c.empieza, c.termina, c.cierra, c.arco);
        for (codigo, f) in &self.fichas {
            let uso = USOS.iter().find(|(u, ..)| *u == f.uso).map_or("", |(.., k)| k);
            s += &format!("{codigo}\t{uso}\t{}\n", f.descripcion.replace(['\t', '\n'], " "));
        }
        s
    }

    /// Descripción del primer elemento de un código, si la persona le puso una.
    pub fn descripcion(&self, codigo: &str) -> Option<&str> {
        let nombre = codigo.split([' ', '.', '-']).find(|p| !p.is_empty())?.to_uppercase();
        let f = (self.fichas.get(&nombre))
            .or_else(|| self.fichas.get(nombre.trim_end_matches(|c: char| c.is_ascii_digit())))?;
        (!f.descripcion.is_empty()).then_some(&f.descripcion)
    }
}

/// Lo que se está por crear.
#[derive(Default)]
pub struct Propuesta {
    codigos: Vec<Codigo>,
    pub lineas: Vec<Linea>,
    avisos: Vec<String>,
    /// La del proyecto con que se hizo.
    pub version: u64,
}

impl Propuesta {
    pub fn nueva(p: &Proyecto, b: &mut Biblioteca) -> Self {
        let codigos = p.codigos(&b.controles);
        for c in &codigos {
            // La primera vez que aparece un código, manda cómo se usó en el campo.
            b.fichas.entry(c.nombre.clone()).or_insert_with(|| Ficha {
                uso: c.parece_linea.then_some(Clase::Breakline),
                descripcion: String::new(),
            });
        }
        let (lineas, avisos) = p.por_codigo(&b.controles, |n| b.fichas.get(n).and_then(|f| f.uso));
        Self {
            codigos,
            lineas,
            avisos,
            version: p.version,
        }
    }

    /// Cada línea en coordenadas locales, para mostrarla antes de crearla.
    pub fn trazos(&self, p: &Proyecto) -> Vec<Vec<[f64; 2]>> {
        (self.lineas.iter())
            .map(|l| {
                let mut v: Vec<[f64; 2]> = (l.vertices.iter())
                    .map(|v| [v.este - p.origen[0], v.norte - p.origen[1]])
                    .collect();
                if l.clase != Clase::Breakline {
                    v.extend(v.first().copied());
                }
                v
            })
            .collect()
    }

    /// Dice si hay que rehacer la propuesta y si se pidió crear las líneas.
    pub fn mostrar(&self, ui: &mut Ui, t: &Tema, b: &mut Biblioteca) -> (bool, bool) {
        let (mut cambio, mut escrito) = (false, false);
        let chico = |s: &str| RichText::new(s).font(media(12.0)).color(t.texto_3);
        if self.codigos.is_empty() {
            ui.label(RichText::new("Los puntos de este levantamiento no traen código.").color(t.texto_2));
            return (false, false);
        }
        let n = self.lineas.len();
        let texto = match n {
            0 => "Ninguna línea nueva".to_owned(),
            1 => "Crear 1 línea".to_owned(),
            _ => format!("Crear {} líneas", num(n as f64, 0)),
        };
        let crear = ui.add_enabled(n > 0, eframe::egui::Button::new(texto)).clicked();
        for a in self.avisos.iter().take(20) {
            ui.label(RichText::new(a).color(t.corte));
        }
        ui.add_space(4.0);
        ui.label(chico("Qué sale de cada código"));
        for c in &self.codigos {
            let Some(f) = b.fichas.get_mut(&c.nombre) else { continue };
            ui.horizontal(|ui| {
                let nombre = USOS.iter().find(|(u, ..)| *u == f.uso).map_or("", |(_, n, _)| n);
                ComboBox::from_id_salt(("codigo", &c.nombre))
                    .width(112.0)
                    .selected_text(nombre)
                    .show_ui(ui, |ui| {
                        for (u, n, _) in USOS {
                            cambio |= ui.selectable_value(&mut f.uso, u, n).changed();
                        }
                    });
                ui.label(RichText::new(&c.nombre).font(media(13.0)));
                ui.label(RichText::new(num(c.puntos as f64, 0)).color(t.texto_3));
            });
            escrito |= ui
                .add(
                    TextEdit::singleline(&mut f.descripcion)
                        .id_salt(("descripcion", &c.nombre))
                        .hint_text("Descripción")
                        .desired_width(ui.available_width() - 8.0),
                )
                .lost_focus();
            ui.add_space(4.0);
        }
        ui.label(chico("Palabras que van después del código"));
        let k = &mut b.controles;
        for (que, v) in [
            ("Empieza una línea", &mut k.empieza),
            ("La termina", &mut k.termina),
            ("La cierra", &mut k.cierra),
            ("Pasa por un arco", &mut k.arco),
        ] {
            ui.horizontal(|ui| {
                cambio |= ui.add(TextEdit::singleline(v).desired_width(44.0)).changed();
                ui.label(RichText::new(que).color(t.texto_2));
            });
        }
        if cambio || escrito || crear {
            // Es una comodidad: si no se puede escribir, el levantamiento de hoy sale igual.
            let _ = config::escribir(ARCHIVO, &b.a_texto());
        }
        (cambio, crear)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_biblioteca_vuelve_igual() {
        let mut b = Biblioteca::default();
        b.controles.empieza = "INI".to_owned();
        for (c, uso, d) in [("BC", Some(Clase::Breakline), "Borde de calzada"), ("ARBOL", None, "")] {
            let descripcion = d.to_owned();
            b.fichas.insert(c.to_owned(), Ficha { uso, descripcion });
        }
        let v = Biblioteca::de_texto(&b.a_texto());
        assert_eq!((&v.controles, &v.fichas), (&b.controles, &b.fichas));
        assert_eq!(v.descripcion("bc12 I"), Some("Borde de calzada"));
        assert_eq!((v.descripcion("ARBOL"), v.descripcion("")), (None, None));
    }
}

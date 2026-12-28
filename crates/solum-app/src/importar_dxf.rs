// SPDX-License-Identifier: GPL-3.0-or-later
//! Capas de un DXF, un SHP, un GeoJSON o un KML, y para qué se usa cada una.

use anahi_dxf::leer::{Lectura, Resumen, Unidad, leer};
use anahi_dxf::terreno::Uso;
use anahi_proyecto::gis::Terreno;
use anahi_proyecto::importacion::{Traido, de_dxf, proponer_usos};
use eframe::egui::{Align, ComboBox, Layout, RichText, Ui};
use egui_extras::{Column, TableBuilder};

use crate::estilo::{Tema, media, num};

const USOS: [(Uso, &str); 7] = [
    (Uso::Ignorar, "No usar"),
    (Uso::Curvas, "Curvas de nivel"),
    (Uso::Breaklines, "Breaklines"),
    (Uso::Puntos, "Puntos"),
    (Uso::Triangulos, "Superficie hecha"),
    (Uso::Contorno, "Contorno"),
    (Uso::Hueco, "Huecos"),
];
const UNIDADES: [(f64, &str); 5] = [
    (1.0, "Metros"),
    (0.001, "Milímetros"),
    (0.01, "Centímetros"),
    (0.3048, "Pies"),
    (0.0254, "Pulgadas"),
];

pub struct Plano {
    dibujo: Lectura,
    capas: Vec<(Resumen, Uso)>,
    metros: f64,
    /// De dónde salió el dibujo, si es de un programa GIS.
    gis: Option<Terreno>,
}

impl Plano {
    pub fn abrir(datos: &[u8]) -> Result<Self, String> {
        let dibujo = leer(datos)?;
        let capas = dibujo.capas();
        if capas.is_empty() {
            return Err("El dibujo no tiene líneas, puntos ni caras que Solum pueda leer.".to_owned());
        }
        let usos = proponer_usos(&capas);
        Ok(Self {
            capas: capas.into_iter().zip(usos).collect(),
            dibujo,
            metros: 1.0,
            gis: None,
        })
    }

    pub fn de_gis(terreno: Terreno) -> Result<Self, String> {
        let dibujo = terreno.dibujo();
        let capas = dibujo.capas();
        if capas.is_empty() {
            return Err("El archivo no tiene líneas, puntos ni polígonos.".to_owned());
        }
        let usos = terreno.usos(&capas);
        Ok(Self {
            capas: capas.into_iter().zip(usos).collect(),
            dibujo,
            metros: 1.0,
            gis: Some(terreno),
        })
    }

    pub fn es_gis(&self) -> bool {
        self.gis.is_some()
    }

    pub fn sistema(&self) -> Option<anahi_coord::Utm> {
        self.gis.as_ref()?.sistema
    }

    /// El dibujo otra vez, con la cota de otro campo de la tabla. Los usos elegidos quedan.
    fn rehacer(&mut self) {
        let Some(g) = &self.gis else { return };
        self.dibujo = g.dibujo();
        let nuevas = self.dibujo.capas();
        let usos = g.usos(&nuevas);
        self.capas = (nuevas.into_iter().zip(usos))
            .map(|(r, u)| {
                let antes = self.capas.iter().find(|(a, _)| a.capa == r.capa).map(|(_, u)| *u);
                let u = antes.filter(|a| *a != Uso::Ignorar).unwrap_or(u);
                (r, u)
            })
            .collect();
    }

    pub fn traer(&self) -> Traido {
        let uso = |c: &str| {
            let i = self.capas.binary_search_by(|(r, _)| r.capa.as_str().cmp(c));
            i.map_or(Uso::Ignorar, |i| self.capas[i].1)
        };
        let mut t = match &self.gis {
            Some(g) => g.traer(&self.dibujo, uso),
            None => {
                let mut t = de_dxf(&self.dibujo, uso, self.metros);
                t.avisos.extend(self.dibujo.avisos.iter().cloned());
                t
            }
        };
        for (r, u) in &self.capas {
            let sin_cota = r.cotas.is_none_or(|[a, b]| a == 0.0 && b == 0.0);
            if sin_cota && !matches!(u, Uso::Ignorar | Uso::Contorno | Uso::Hueco) {
                t.avisos.insert(
                    0,
                    (
                        0,
                        format!("La capa «{}» está en cota 0: no sirve para el terreno.", r.capa),
                    ),
                );
            }
        }
        t
    }

    fn unidades(&mut self, ui: &mut Ui, t: &Tema) -> bool {
        let mut cambio = false;
        ui.horizontal(|ui| {
            let declarada = match self.dibujo.unidad {
                Unidad::SinDeclarar => "El dibujo no dice en qué unidad está.".to_owned(),
                u => format!("El dibujo dice estar en {}.", u.nombre()),
            };
            ui.label(RichText::new(declarada).color(t.texto_2));
            ui.label("Leerlo en");
            let nombre = UNIDADES.iter().find(|(m, _)| *m == self.metros).map_or("", |(_, n)| n);
            ComboBox::from_id_salt("unidad_dxf")
                .selected_text(nombre)
                .show_ui(ui, |ui| {
                    for (m, n) in UNIDADES {
                        cambio |= ui.selectable_value(&mut self.metros, m, n).changed();
                    }
                });
        });
        cambio
    }

    /// Dice si cambió algo y hay que volver a armar los puntos.
    pub fn mostrar(&mut self, ui: &mut Ui, t: &Tema) -> bool {
        let mut cambio = false;
        if let Some(g) = &mut self.gis {
            if cotas_de_tabla(ui, t, g) {
                self.rehacer();
                cambio = true;
            }
        } else {
            cambio = self.unidades(ui, t);
        }
        ui.add_space(6.0);
        let titulo = |ui: &mut Ui, s: &str| {
            ui.label(RichText::new(s).font(media(12.0)).color(t.texto_3));
        };
        TableBuilder::new(ui)
            .striped(true)
            .cell_layout(Layout::left_to_right(Align::Center))
            .auto_shrink(false)
            .column(Column::remainder().at_least(180.0).clip(true))
            .column(Column::exact(210.0).clip(true))
            .column(Column::exact(130.0).clip(true))
            .column(Column::exact(160.0))
            .header(28.0, |mut h| {
                for s in ["Capa", "Contenido", "Cotas", "Usar como"] {
                    h.col(|ui| titulo(ui, s));
                }
            })
            .body(|b| {
                b.rows(28.0, self.capas.len(), |mut f| {
                    let i = f.index();
                    let (r, uso) = &mut self.capas[i];
                    let color = if *uso == Uso::Ignorar { t.texto_3 } else { t.texto };
                    f.col(|ui| {
                        ui.label(RichText::new(&r.capa).color(color)).on_hover_text(&r.capa);
                    });
                    f.col(|ui| {
                        ui.label(RichText::new(contenido(r)).color(color));
                    });
                    f.col(|ui| {
                        let cotas = match r.cotas {
                            Some([a, b]) if a == b => num(a, 2),
                            Some([a, b]) => format!("{} a {}", num(a, 2), num(b, 2)),
                            None => String::new(),
                        };
                        ui.label(RichText::new(cotas).color(color));
                    });
                    f.col(|ui| {
                        let nombre = USOS.iter().find(|(u, _)| u == uso).map_or("", |(_, n)| n);
                        ComboBox::from_id_salt(("uso", i))
                            .width(145.0)
                            .selected_text(RichText::new(nombre).color(if *uso == Uso::Ignorar {
                                t.texto_3
                            } else {
                                t.acento_texto
                            }))
                            .show_ui(ui, |ui| {
                                for (u, n) in USOS {
                                    cambio |= ui.selectable_value(uso, u, n).changed();
                                }
                            });
                    });
                });
            });
        cambio
    }
}

/// De dónde sale la cota de cada capa. Dice si cambió algo.
fn cotas_de_tabla(ui: &mut Ui, t: &Tema, g: &mut Terreno) -> bool {
    let mut cambio = false;
    for i in 0..g.capas.len() {
        let campos = g.campos_de_cota(i);
        let (c, elegido) = (&g.capas[i], &mut g.cotas[i]);
        if campos.is_empty() {
            continue;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Cota de «{}»", c.nombre)).color(t.texto_2));
            let nombre = |i: Option<usize>| i.map_or("La del dibujo", |i| c.campos[i].as_str());
            ComboBox::from_id_salt(("cota_gis", i))
                .selected_text(nombre(*elegido))
                .show_ui(ui, |ui| {
                    for k in std::iter::once(None).chain(campos.into_iter().map(Some)) {
                        cambio |= ui.selectable_value(elegido, k, nombre(k)).changed();
                    }
                });
        });
    }
    cambio
}

fn contenido(r: &Resumen) -> String {
    let partes = [
        (r.lineas, "línea", "líneas"),
        (r.puntos, "punto", "puntos"),
        (r.caras, "cara", "caras"),
        (r.textos, "texto", "textos"),
    ];
    let v: Vec<String> = partes
        .iter()
        .filter(|(n, ..)| *n > 0)
        .map(|(n, uno, varios)| format!("{} {}", num(*n as f64, 0), if *n == 1 { uno } else { varios }))
        .collect();
    v.join(", ")
}

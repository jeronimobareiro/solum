// SPDX-License-Identifier: GPL-3.0-or-later
//! La libreta de la estación total: se corrigen alturas y las coordenadas se calculan de nuevo.

use anahi_crudos::{Ajustes, Calculo, Distancia, Levantamiento, calcular, leer};
use eframe::egui::{Align, Button, ComboBox, Layout, RichText, Ui};
use egui_extras::{Column, TableBuilder};

use crate::estilo::{Tema, media, num};
use crate::ventana::numero;

pub struct Libreta {
    original: Levantamiento,
    actual: Levantamiento,
    pub ver_mediciones: bool,
    /// Altura de prisma que se va a cambiar en todas las visuales que la tienen, y por cuál.
    cambio: Option<(f64, f64)>,
}

/// Una fila es una estación o una de sus visuales.
#[derive(Clone, Copy)]
enum Fila {
    Estacion(usize),
    Visual(usize, usize),
}

impl Libreta {
    pub fn abrir(texto: &str) -> Result<Self, String> {
        let l = leer(texto)?;
        Ok(Self {
            original: l.clone(),
            actual: l,
            ver_mediciones: false,
            cambio: None,
        })
    }

    pub fn calcular(&self) -> Calculo {
        calcular(&self.actual, &Ajustes::default())
    }

    /// Lo que se cambió respecto del archivo, para que quede en el proyecto.
    pub fn correcciones(&self) -> Vec<String> {
        let altura = |h: Option<f64>| h.map_or_else(|| "sin dato".to_owned(), |h| format!("{} m", num(h, 3)));
        let mut v = Vec::new();
        for (a, b) in self.original.estaciones.iter().zip(&self.actual.estaciones) {
            if a.altura_instrumento != b.altura_instrumento {
                v.push(format!(
                    "Línea {}: altura de instrumento en {}, de {} a {}",
                    a.linea,
                    a.nombre,
                    altura(a.altura_instrumento),
                    altura(b.altura_instrumento)
                ));
            }
            for (p, q) in a.visuales.iter().zip(&b.visuales) {
                if p.altura_prisma != q.altura_prisma {
                    v.push(format!(
                        "Línea {}: altura de prisma en {}, de {} a {}",
                        p.linea,
                        p.punto,
                        altura(p.altura_prisma),
                        altura(q.altura_prisma)
                    ));
                }
            }
        }
        v
    }

    /// Alturas de prisma distintas y en cuántas visuales está cada una.
    fn alturas(&self) -> Vec<(f64, usize)> {
        let mut v: Vec<f64> = (self.actual.estaciones.iter())
            .flat_map(|e| &e.visuales)
            .filter_map(|v| v.altura_prisma)
            .collect();
        v.sort_by(f64::total_cmp);
        v.chunk_by(|a, b| a == b).map(|c| (c[0], c.len())).collect()
    }

    /// Tabla de mediciones. Dice si algo cambió y hay que recalcular.
    pub fn mostrar(&mut self, ui: &mut Ui, t: &Tema) -> bool {
        let mut cambio = self.cambiar_todas(ui, t);
        ui.add_space(6.0);
        let mut seguir = None;
        let filas: Vec<Fila> = (self.actual.estaciones.iter().enumerate())
            .flat_map(|(i, e)| {
                std::iter::once(Fila::Estacion(i)).chain((0..e.visuales.len()).map(move |k| Fila::Visual(i, k)))
            })
            .collect();
        let titulos = ["Punto", "Horizontal", "Vertical", "Distancia", "Altura", "Código"];
        let mut tabla = TableBuilder::new(ui)
            .striped(true)
            .cell_layout(Layout::left_to_right(Align::Center))
            .auto_shrink(false)
            .column(Column::exact(150.0).clip(true));
        for ancho in [110.0, 110.0, 90.0, 125.0] {
            tabla = tabla.column(Column::exact(ancho).clip(true));
        }
        tabla
            .column(Column::remainder().at_least(80.0).clip(true))
            .header(28.0, |mut h| {
                for s in titulos {
                    h.col(|ui| {
                        ui.label(RichText::new(s).font(media(12.0)).color(t.texto_3));
                    });
                }
            })
            .body(|b| {
                b.rows(26.0, filas.len(), |mut f| match filas[f.index()] {
                    Fila::Estacion(i) => {
                        let e = &mut self.actual.estaciones[i];
                        f.col(|ui| {
                            let nombre = if e.nombre.is_empty() { "sin nombre" } else { &e.nombre };
                            ui.label(RichText::new(format!("Estación {nombre}")).font(media(13.0)));
                        });
                        for _ in 0..3 {
                            f.col(|_| {});
                        }
                        f.col(|ui| cambio |= altura(ui, &mut e.altura_instrumento));
                        f.col(|ui| {
                            ui.label(RichText::new("Altura del instrumento").color(t.texto_3));
                        });
                    }
                    Fila::Visual(i, k) => {
                        let v = &mut self.actual.estaciones[i].visuales[k];
                        let distancia = match v.distancia {
                            Some(Distancia::Inclinada(d)) => num(d, 3),
                            Some(Distancia::Horizontal(d)) => format!("{} hz", num(d, 3)),
                            None => String::new(),
                        };
                        for s in [&v.punto, &angulo(v.circulo), &angulo(v.cenital), &distancia] {
                            f.col(|ui| {
                                ui.label(s);
                            });
                        }
                        f.col(|ui| {
                            cambio |= altura(ui, &mut v.altura_prisma);
                            let ayuda = "Poner esta altura en todas las que siguen de esta estación";
                            if ui.small_button("↓").on_hover_text(ayuda).clicked() {
                                seguir = Some((i, k));
                            }
                        });
                        f.col(|ui| {
                            ui.label(RichText::new(&v.codigo).color(t.texto_2));
                        });
                    }
                });
            });
        if let Some((i, k)) = seguir {
            self.repetir(i, k);
            cambio = true;
        }
        cambio
    }

    fn repetir(&mut self, estacion: usize, desde: usize) {
        let v = &mut self.actual.estaciones[estacion].visuales[desde..];
        let h = v.first().and_then(|v| v.altura_prisma);
        v.iter_mut().for_each(|v| v.altura_prisma = h);
    }

    /// Lo más común: el prisma se cambió en el campo y la libreta siguió con la altura anterior.
    fn cambiar_todas(&mut self, ui: &mut Ui, t: &Tema) -> bool {
        let alturas = self.alturas();
        let Some((primera, _)) = alturas.first() else {
            return false;
        };
        let (mut de, mut a) = self
            .cambio
            .filter(|(d, _)| alturas.iter().any(|(h, _)| h == d))
            .unwrap_or((*primera, *primera));
        let mut aplicar = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Los prismas de").color(t.texto_2));
            let texto = |h: f64, n: usize| format!("{} m ({})", num(h, 3), num(n as f64, 0));
            let cuantas = alturas.iter().find(|(h, _)| *h == de).map_or(0, |(_, n)| *n);
            ComboBox::from_id_salt("prisma")
                .selected_text(texto(de, cuantas))
                .show_ui(ui, |ui| {
                    for (h, n) in &alturas {
                        if ui.selectable_value(&mut de, *h, texto(*h, *n)).changed() {
                            a = *h;
                        }
                    }
                });
            ui.label(RichText::new("pasan a").color(t.texto_2));
            ui.add(
                numero(&mut a, 0.005)
                    .range(0.0..=30.0)
                    .suffix(" m")
                    .custom_formatter(|n, _| num(n, 3)),
            );
            aplicar = ui.add_enabled(a != de, Button::new("Cambiar")).clicked();
        });
        self.cambio = Some((de, a));
        if aplicar {
            for v in self.actual.estaciones.iter_mut().flat_map(|e| &mut e.visuales) {
                if v.altura_prisma == Some(de) {
                    v.altura_prisma = Some(a);
                }
            }
            self.cambio = Some((a, a));
        }
        aplicar
    }
}

fn altura(ui: &mut Ui, h: &mut Option<f64>) -> bool {
    let Some(v) = h else {
        // Sin el dato no hay cota: con un toque se empieza a escribir.
        let falta = ui.button("Falta").on_hover_text("Tocá para escribir la altura");
        if falta.clicked() {
            *h = Some(0.0);
        }
        return falta.clicked();
    };
    ui.add(
        numero(v, 0.005)
            .range(-30.0..=30.0)
            .suffix(" m")
            .custom_formatter(|n, _| num(n, 3)),
    )
    .changed()
}

/// Grados, minutos y segundos.
fn angulo(g: Option<f64>) -> String {
    let Some(g) = g else { return String::new() };
    // Se redondea antes de partir: 59,96″ no puede salir como 60,0″.
    let decimas = (g.abs() * 36_000.0).round();
    let signo = if g < 0.0 { "−" } else { "" };
    let (grados, resto) = ((decimas / 36_000.0).floor(), decimas % 36_000.0);
    let (minutos, segundos) = ((resto / 600.0).floor(), resto % 600.0 / 10.0);
    format!("{signo}{grados:.0}°{minutos:02.0}′{:0>4}″", num(segundos, 1))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use super::*;

    #[test]
    fn angulos() {
        assert_eq!(angulo(Some(89.999_999)), "90°00′00,0″");
        assert_eq!(angulo(Some(179.352_389)), "179°21′08,6″");
        assert_eq!(angulo(None), "");
    }

    #[test]
    fn una_correccion_se_recalcula_y_se_anota() {
        let t = "*110001+00000000000000E1 84..10+0000000002000000 85..10+0000000001000000 86..10+0000000000100000 88..10+0000000000001500\n\
                 *110002+0000000000000001 21.324+0000000009000000 22.324+0000000009000000 31..00+0000000000050000 87..10+0000000000001300\n";
        let mut l = Libreta::abrir(t).unwrap();
        let cota = |l: &Libreta| {
            let c = l.calcular();
            c.lectura.puntos.iter().find(|p| p.nombre == "1").unwrap().cota
        };
        let antes = cota(&l);
        assert_eq!((l.alturas(), l.correcciones().len()), (vec![(1.3, 1)], 0));
        l.actual.estaciones[0].visuales[0].altura_prisma = Some(1.8);
        assert!((antes - cota(&l) - 0.5).abs() < 1e-9);
        assert_eq!(
            l.correcciones(),
            ["Línea 2: altura de prisma en 1, de 1,300 m a 1,800 m"]
        );
    }
}

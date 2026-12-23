// SPDX-License-Identifier: GPL-3.0-or-later
//! Arma las zonas de la ventana. El contenido de cada una es un método corto.

use std::sync::Arc;
use std::time::Instant;

use eframe::egui::{
    self, Align, CentralPanel, Color32, Context, DragValue, Frame, Key, Layout, Margin, Panel, Rect, RichText, Sense,
    Stroke, Ui, ViewportCommand, pos2, vec2,
};
use egui_extras::{Column, TableBuilder};

use crate::Opciones;
use crate::controles::{dato, etapa, etiqueta, fila, grupo, grupo_sobre, icono, pestana, separador};
use crate::datos::{ORIGEN, Proyecto};
use crate::estilo::{self, Tema, cota, media, num, semi};
use crate::iconos;
use crate::planta::{self, Camara, Mostrar};
use crate::vista3d::{self, Malla, Orbita};

const ETAPAS: [&str; 4] = ["Terreno", "Explanación", "Volúmenes", "Memoria"];
const TABLAS: [&str; 3] = ["Puntos", "Plataformas", "Volúmenes"];

pub struct Ventana {
    p: Proyecto,
    oscuro: bool,
    etapa: usize,
    tabla: usize,
    en_3d: bool,
    herramienta: usize,
    plataforma_elegida: bool,
    camara: Camara,
    orbita: Orbita,
    ver: Mostrar,
    malla: Option<(u64, Arc<Malla>)>,
    paso_malla: f64,
    version_malla: u64,
    raton: Option<[f64; 2]>,
    tiempo_calculo: f64,
    medicion: Option<Medicion>,
}

struct Medicion {
    cuadros: u32,
    hechos: u32,
    inicio: Instant,
}

impl Ventana {
    pub fn nueva(ctx: &Context, o: Opciones) -> Result<Self, String> {
        estilo::aplicar(ctx, estilo::tema(o.oscuro));
        Ok(Self {
            p: Proyecto::ejemplo()?,
            oscuro: o.oscuro,
            etapa: o.etapa,
            tabla: o.etapa,
            en_3d: o.en_3d,
            herramienta: 0,
            plataforma_elegida: o.etapa > 0,
            camara: Camara {
                centro: [0.0; 2],
                escala: 0.0,
            },
            orbita: Orbita::default(),
            ver: Mostrar {
                puntos: false,
                triangulos: false,
                curvas: true,
                breaklines: false,
            },
            malla: None,
            paso_malla: o.malla.unwrap_or(0.25),
            version_malla: 0,
            raton: None,
            tiempo_calculo: 0.0,
            medicion: o.medir.map(|n| Medicion {
                cuadros: n,
                hechos: 0,
                inicio: Instant::now(),
            }),
        })
    }

    fn t(&self) -> &'static Tema {
        estilo::tema(self.oscuro)
    }

    fn ir_a(&mut self, etapa: usize) {
        self.etapa = etapa;
        self.tabla = etapa;
        self.plataforma_elegida = etapa > 0;
    }

    fn cambiar_tema(&mut self, ctx: &Context) {
        self.oscuro = !self.oscuro;
        estilo::aplicar(ctx, self.t());
        self.malla = None;
    }

    fn recalcular(&mut self) {
        let t = Instant::now();
        self.p.recalcular();
        self.tiempo_calculo = t.elapsed().as_secs_f64() * 1000.0;
    }

    fn medir(&mut self, ctx: &Context) {
        let triangulos = self.malla.as_ref().map_or(0, |(_, m)| m.triangulos);
        let Some(m) = &mut self.medicion else { return };
        // Los primeros cuadros suben la malla y rasterizan íconos.
        if m.hechos == 5 {
            m.inicio = Instant::now();
        }
        m.hechos += 1;
        self.orbita.giro += 0.03;
        ctx.request_repaint();
        if m.hechos == m.cuadros + 5 {
            println!(
                "{triangulos} triángulos: {:.1} ms por cuadro",
                m.inicio.elapsed().as_secs_f64() * 1000.0 / f64::from(m.cuadros)
            );
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }
}

fn marco(t: &Tema, m: Margin) -> Frame {
    Frame::new().fill(t.panel).inner_margin(m)
}

impl eframe::App for Ventana {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let t = self.t();
        if ctx.input(|i| i.key_pressed(Key::F)) && !ctx.egui_wants_keyboard_input() {
            self.camara.escala = 0.0;
            self.orbita = Orbita::default();
        }
        Panel::top("titulo")
            .exact_size(44.0)
            .frame(marco(t, Margin::symmetric(12, 0)))
            .show(ui, |ui| self.titulo(ui));
        Panel::top("contextual")
            .exact_size(44.0)
            .frame(marco(t, Margin::symmetric(12, 0)))
            .show(ui, |ui| self.contextual(ui));
        Panel::bottom("estado")
            .exact_size(26.0)
            .frame(marco(t, Margin::symmetric(12, 0)))
            .show(ui, |ui| self.estado(ui));
        Panel::left("riel")
            .exact_size(52.0)
            .resizable(false)
            .frame(marco(t, Margin::symmetric(8, 8)))
            .show(ui, |ui| self.riel(ui));
        Panel::left("lateral")
            .default_size(300.0)
            .size_range(250.0..=440.0)
            .frame(marco(t, Margin::ZERO))
            .show(ui, |ui| {
                Panel::bottom("propiedades")
                    .default_size(330.0)
                    .min_size(160.0)
                    .resizable(true)
                    .frame(marco(t, Margin::ZERO))
                    .show(ui, |ui| self.propiedades(ui));
                CentralPanel::default()
                    .frame(marco(t, Margin::ZERO))
                    .show(ui, |ui| self.arbol(ui));
            });
        Panel::bottom("tablas")
            .default_size(210.0)
            .size_range(110.0..=480.0)
            .resizable(true)
            .frame(marco(t, Margin::ZERO))
            .show(ui, |ui| self.tablas(ui));
        CentralPanel::default()
            .frame(Frame::new())
            .show(ui, |ui| self.lienzo(ui));
        self.medir(&ctx);
    }
}

impl Ventana {
    fn titulo(&mut self, ui: &mut Ui) {
        let (t, ctx, r) = (self.t(), ui.ctx().clone(), ui.max_rect());
        // La barra propia mueve y maximiza la ventana, como la del sistema.
        let fondo = ui.interact(r, ui.scope_id().with("mover"), Sense::click_and_drag());
        let maximizada = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if fondo.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if fondo.double_clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximizada));
        }
        ui.horizontal_centered(|ui| {
            let (l, _) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
            iconos::logo(ui, l.center(), 28.0);
            ui.add_enabled_ui(false, |ui| {
                for (c, n) in [
                    ("guardar", "Guardar"),
                    ("abrir", "Abrir"),
                    ("deshacer", "Deshacer"),
                    ("rehacer", "Rehacer"),
                ] {
                    icono(ui, t, c, n, false, 28.0);
                }
            });
            ui.label(RichText::new("Terreno de ejemplo.slm").font(semi(13.0)));
            ui.label(RichText::new("Prueba de interfaz").color(t.texto_3));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icono(ui, t, "cerrar", "Cerrar", false, 30.0).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                if icono(ui, t, "maximizar", "Maximizar", false, 30.0).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximizada));
                }
                if icono(ui, t, "minimizar", "Minimizar", false, 30.0).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
                separador(ui, t);
                if self.boton_calcular(ui).clicked() || ctx.input(|i| i.key_pressed(Key::F5)) {
                    self.recalcular();
                    self.ir_a(2);
                }
            });
        });
        // Etapas centradas en la ventana, no en el espacio que sobra.
        let ancho = 372.0;
        let centro = Rect::from_center_size(pos2(r.center().x, r.center().y), vec2(ancho, 34.0));
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(centro)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                grupo(ui, t, |ui| {
                    for (i, nombre) in ETAPAS.iter().enumerate() {
                        let lista = i < 3;
                        let resp = etapa(ui, t, nombre, self.etapa == i, lista);
                        if lista && resp.clicked() {
                            self.ir_a(i);
                        } else if !lista {
                            resp.on_hover_text("Llega con el hito 6 de la Fase 1");
                        }
                    }
                });
            },
        );
    }

    fn boton_calcular(&self, ui: &mut Ui) -> egui::Response {
        let t = self.t();
        let (r, resp) = ui.allocate_exact_size(vec2(98.0, 30.0), Sense::click());
        let color = if resp.hovered() {
            planta::mezcla(t.primario, Color32::BLACK, 0.12)
        } else {
            t.primario
        };
        ui.painter().rect_filled(r, 6.0, color);
        iconos::pintar(
            ui,
            "calcular",
            Rect::from_center_size(r.left_center() + vec2(19.0, 0.0), vec2(16.0, 16.0)),
            t.sobre_primario,
        );
        ui.painter().text(
            r.left_center() + vec2(33.0, 0.0),
            egui::Align2::LEFT_CENTER,
            "Calcular",
            media(13.0),
            t.sobre_primario,
        );
        resp.on_hover_text("Calcular volúmenes (F5)")
    }

    fn contextual(&mut self, ui: &mut Ui) {
        let t = self.t();
        ui.horizontal_centered(|ui| {
            grupo(ui, t, |ui| {
                if icono(ui, t, "vista_planta", "Planta", !self.en_3d, 28.0).clicked() {
                    self.en_3d = false;
                }
                if icono(ui, t, "vista_3d", "Vista 3D", self.en_3d, 28.0).clicked() {
                    self.en_3d = true;
                }
            });
            let mut plataforma = self.plataforma_elegida;
            egui::ComboBox::from_id_salt("superficie")
                .width(230.0)
                .selected_text(if plataforma {
                    "Terreno + Plataforma P1"
                } else {
                    "Terreno natural"
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut plataforma, false, "Terreno natural");
                    ui.selectable_value(&mut plataforma, true, "Terreno + Plataforma P1");
                });
            self.plataforma_elegida = plataforma;
            separador(ui, t);
            if self.etapa < 2 {
                let herramientas: &[(&str, &str)] = if self.etapa == 0 {
                    &[
                        ("seleccionar", "Seleccionar"),
                        ("puntos", "Punto"),
                        ("breakline", "Breakline"),
                        ("contorno", "Contorno"),
                        ("mover", "Mover"),
                        ("medida", "Medir"),
                    ]
                } else {
                    &[
                        ("seleccionar", "Seleccionar"),
                        ("plataforma", "Plataforma"),
                        ("talud", "Talud"),
                        ("mover", "Mover"),
                        ("medida", "Medir"),
                    ]
                };
                grupo(ui, t, |ui| {
                    for (i, (c, n)) in herramientas.iter().enumerate() {
                        if icono(ui, t, c, n, self.herramienta.min(herramientas.len() - 1) == i, 28.0).clicked() {
                            self.herramienta = i;
                        }
                    }
                });
                separador(ui, t);
            }
            grupo(ui, t, |ui| {
                for (c, n, v) in [
                    ("curvas", "Curvas de nivel", &mut self.ver.curvas),
                    ("tin", "Triángulos", &mut self.ver.triangulos),
                    ("puntos", "Puntos", &mut self.ver.puntos),
                    ("breakline", "Breaklines", &mut self.ver.breaklines),
                ] {
                    if icono(ui, t, c, &format!("Mostrar: {}", n.to_lowercase()), *v, 28.0).clicked() {
                        *v = !*v;
                    }
                }
            });
        });
    }

    fn riel(&mut self, ui: &mut Ui) {
        let (t, ctx) = (self.t(), ui.ctx().clone());
        ui.spacing_mut().item_spacing.y = 6.0;
        for (i, (c, n)) in [
            ("tin", "Terreno"),
            ("plataforma", "Explanación"),
            ("volumen", "Volúmenes"),
        ]
        .iter()
        .enumerate()
        {
            if icono(ui, t, c, n, self.etapa == i, 36.0).clicked() {
                self.ir_a(i);
            }
        }
        ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            let nombre = if self.oscuro {
                "Pasar a tema claro"
            } else {
                "Pasar a tema oscuro"
            };
            if icono(ui, t, "preferencias", nombre, false, 36.0).clicked() {
                self.cambiar_tema(&ctx);
            }
            icono(
                ui,
                t,
                "ayuda",
                "F encuadra · la rueda acerca · arrastrar desplaza o gira",
                false,
                36.0,
            );
        });
    }

    fn cabecera(ui: &mut Ui, titulo: &str) {
        Frame::new()
            .inner_margin(Margin {
                left: 14,
                right: 12,
                top: 9,
                bottom: 7,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(titulo).font(semi(14.0)));
            });
    }

    fn arbol(&mut self, ui: &mut Ui) {
        let t = self.t();
        Self::cabecera(ui, ETAPAS[self.etapa]);
        ui.spacing_mut().item_spacing.y = 0.0;
        let y = ui.cursor().top();
        ui.painter()
            .hline(ui.max_rect().x_range(), y, Stroke::new(1.0, t.borde));
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let n = |v: usize| num(v as f64, 0);
            if self.etapa == 0 {
                if fila(ui, t, "puntos", "Puntos", &n(self.p.puntos.len()), false).clicked() {
                    self.tabla = 0;
                }
                if fila(ui, t, "tin", "Superficies", "1", !self.plataforma_elegida).clicked() {
                    self.plataforma_elegida = false;
                }
                if fila(ui, t, "curvas", "Curvas de nivel", &n(self.p.curvas.len()), false).clicked() {
                    self.ver.curvas = true;
                }
                if fila(ui, t, "breakline", "Breaklines", &n(self.p.breaklines.len()), false).clicked() {
                    self.ver.breaklines = true;
                }
            }
            if fila(ui, t, "plataforma", "Plataformas", "1", self.plataforma_elegida).clicked() {
                self.plataforma_elegida = true;
                self.tabla = 1;
            }
            if self.etapa > 0 {
                fila(ui, t, "talud", "Taludes", "2", false);
            }
            if self.etapa == 2 && fila(ui, t, "volumen", "Comparaciones", "1", false).clicked() {
                self.tabla = 2;
            }
        });
    }

    fn propiedades(&mut self, ui: &mut Ui) {
        let t = self.t();
        Self::cabecera(ui, "Propiedades");
        let mut cambio = false;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            Frame::new()
                .inner_margin(Margin {
                    left: 14,
                    right: 12,
                    top: 0,
                    bottom: 10,
                })
                .show(ui, |ui| {
                    ui.spacing_mut().interact_size.y = 22.0;
                    let grupo = |ui: &mut Ui, s: &str| {
                        ui.add_space(4.0);
                        ui.label(RichText::new(s).font(media(11.0)).color(t.texto_3));
                    };
                    if self.plataforma_elegida {
                        let f = &mut self.p.plataforma;
                        grupo(ui, "PLATAFORMA");
                        dato(ui, t, "Nombre", "P1");
                        cambio |= campo(ui, t, "Cota", &mut f.cota, " m", 95.0..=130.0, 0.05);
                        cambio |= campo(ui, t, "Largo", &mut f.largo, " m", 5.0..=70.0, 0.1);
                        cambio |= campo(ui, t, "Ancho", &mut f.ancho, " m", 5.0..=50.0, 0.1);
                        grupo(ui, "TALUDES (H:V)");
                        cambio |= campo(ui, t, "Corte", &mut f.talud_corte, " : 1", 0.25..=4.0, 0.05);
                        cambio |= campo(ui, t, "Relleno", &mut f.talud_relleno, " : 1", 0.5..=4.0, 0.05);
                        grupo(ui, "VOLUMEN EN CUADRÍCULA");
                        let v = self.p.volumen;
                        dato(ui, t, "Corte", &format!("{} m³", num(v.corte, 1)));
                        dato(ui, t, "Relleno", &format!("{} m³", num(v.relleno, 1)));
                        let abiertos = self.p.taludes.iter().filter(|s| s.pie.is_none()).count();
                        if abiertos > 0 {
                            ui.label(
                                RichText::new("El talud sale del levantamiento: el volumen es parcial.").color(t.corte),
                            );
                        }
                    } else {
                        grupo(ui, "SUPERFICIE");
                        dato(ui, t, "Nombre", "Terreno natural");
                        dato(ui, t, "Cota mín.", &format!("{} m", cota(self.p.cota_min)));
                        dato(ui, t, "Cota máx.", &format!("{} m", cota(self.p.cota_max)));
                        dato(ui, t, "Puntos", &num(self.p.puntos.len() as f64, 0));
                        dato(ui, t, "Triángulos", &num(self.p.tin.caras.len() as f64, 0));
                        dato(ui, t, "Área", &format!("{} m²", num(self.p.tin.area(), 0)));
                        grupo(ui, "VER");
                        ui.checkbox(&mut self.ver.curvas, "Curvas de nivel cada 0,50 m");
                        ui.checkbox(&mut self.ver.triangulos, "Triángulos");
                        ui.checkbox(&mut self.ver.puntos, "Puntos");
                        ui.checkbox(&mut self.ver.breaklines, "Breaklines");
                    }
                });
        });
        if cambio {
            self.recalcular();
        }
    }

    fn tablas(&mut self, ui: &mut Ui) {
        let t = self.t();
        Frame::new()
            .inner_margin(Margin {
                left: 14,
                right: 14,
                top: 4,
                bottom: 0,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 20.0;
                    for (i, n) in TABLAS.iter().enumerate() {
                        if pestana(ui, t, n, self.tabla == i).clicked() {
                            self.tabla = i;
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let n = if self.tabla == 0 {
                            format!("{} puntos", num(self.p.puntos.len() as f64, 0))
                        } else {
                            "1 fila".to_owned()
                        };
                        ui.label(RichText::new(n).color(t.texto_3));
                    });
                });
            });
        let y = ui.cursor().top() - 3.0;
        ui.painter()
            .hline(ui.max_rect().x_range(), y, Stroke::new(1.0, t.borde));
        let (f, v) = (self.p.plataforma, self.p.volumen);
        let puntos = &self.p.puntos;
        match self.tabla {
            0 => tabla(
                ui,
                t,
                &["Id", "Norte (Y)", "Este (X)", "Cota (Z)", "Código"],
                puntos.len(),
                |i| {
                    let q = puntos[i];
                    vec![
                        (i + 1).to_string(),
                        num(ORIGEN[1] + q.y, 3),
                        num(ORIGEN[0] + q.x, 3),
                        num(q.z, 3),
                        "TN".to_owned(),
                    ]
                },
            ),
            1 => tabla(
                ui,
                t,
                &[
                    "Plataforma",
                    "Cota (m)",
                    "Largo (m)",
                    "Ancho (m)",
                    "Talud corte",
                    "Talud relleno",
                ],
                1,
                |_| {
                    vec![
                        "P1".to_owned(),
                        num(f.cota, 2),
                        num(f.largo, 2),
                        num(f.ancho, 2),
                        format!("{} : 1", num(f.talud_corte, 2)),
                        format!("{} : 1", num(f.talud_relleno, 2)),
                    ]
                },
            ),
            _ => tabla(
                ui,
                t,
                &["Comparación", "Corte (m³)", "Relleno (m³)", "Neto (m³)", "Método"],
                1,
                |_| {
                    vec![
                        "Terreno → P1".to_owned(),
                        num(v.corte, 1),
                        num(v.relleno, 1),
                        num(v.corte - v.relleno, 1),
                        "Grilla 0,25 m".to_owned(),
                    ]
                },
            ),
        }
    }

    fn lienzo(&mut self, ui: &mut Ui) {
        let t = self.t();
        let r = ui.max_rect();
        if self.en_3d {
            if self.malla.as_ref().is_none_or(|(v, _)| *v != self.p.version) {
                self.version_malla += 1;
                self.malla = Some((self.p.version, Arc::new(Malla::nueva(&self.p, t, self.paso_malla))));
            }
            if let Some((_, m)) = &self.malla {
                vista3d::mostrar(ui, t, &mut self.orbita, m, self.version_malla);
            }
            self.raton = None;
        } else {
            let (clic, raton) = planta::mostrar(ui, t, &self.p, &mut self.camara, &self.ver, self.plataforma_elegida);
            self.raton = raton;
            if let Some(si) = clic {
                self.plataforma_elegida = si;
            }
        }
        let zona = Rect::from_min_size(r.right_top() + vec2(-112.0, 12.0), vec2(100.0, 36.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(zona), |ui| {
            grupo_sobre(ui, t, t.panel, |ui| {
                for (c, n, k) in [
                    ("acercar", "Acercar", 1.25),
                    ("alejar", "Alejar", 0.8),
                    ("encuadrar", "Encuadrar (F)", 0.0),
                ] {
                    if icono(ui, t, c, n, false, 28.0).clicked() {
                        if k == 0.0 {
                            self.camara.escala = 0.0;
                            self.orbita = Orbita::default();
                        } else {
                            self.camara.acercar(k);
                            self.orbita.distancia /= k as f32;
                        }
                    }
                }
            });
        });
        let g = ui.painter();
        let texto = if self.en_3d {
            let n = self.malla.as_ref().map_or(0, |(_, m)| m.triangulos);
            format!("Superficie final · {} triángulos", num(n as f64, 0))
        } else {
            format!(
                "Terreno natural + Plataforma P1 · {} puntos",
                num(self.p.puntos.len() as f64, 0)
            )
        };
        let gal = g.layout_no_wrap(texto, estilo::letra(12.0), t.texto_2);
        let c = Rect::from_min_size(r.left_bottom() + vec2(14.0, -40.0), gal.size() + vec2(20.0, 12.0));
        g.rect(c, 6.0, t.panel, Stroke::new(1.0, t.borde), egui::StrokeKind::Inside);
        g.galley(c.min + vec2(10.0, 6.0), gal, t.texto_2);
    }

    fn estado(&mut self, ui: &mut Ui) {
        let t = self.t();
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 18.0;
            let chico = |s: String| RichText::new(s).size(12.0).color(t.texto_2);
            ui.label(chico("Calculado".to_owned()));
            ui.label(chico("UTM 21S · m · m³".to_owned()));
            let v = self.p.volumen;
            ui.label(chico(format!(
                "Corte {} m³ · Relleno {} m³",
                num(v.corte, 0),
                num(v.relleno, 0)
            )));
            if self.tiempo_calculo > 0.0 {
                ui.label(chico(format!("Recalculado en {} ms", num(self.tiempo_calculo, 0))));
            }
            if let Some(m) = self.raton {
                ui.label(chico(format!(
                    "N {}  E {}",
                    num(ORIGEN[1] + m[1], 2),
                    num(ORIGEN[0] + m[0], 2)
                )));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(chico("Terreno generado, no real · no apto para proyecto".to_owned()));
            });
        });
    }
}

fn campo(
    ui: &mut Ui,
    t: &Tema,
    nombre: &str,
    v: &mut f64,
    unidad: &str,
    rango: std::ops::RangeInclusive<f64>,
    paso: f64,
) -> bool {
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size = vec2(110.0, 26.0);
        etiqueta(ui, t, nombre);
        ui.add(
            DragValue::new(v)
                .speed(paso)
                .range(rango)
                .suffix(unidad)
                .custom_formatter(|n, _| num(n, 2))
                .custom_parser(|s| s.replace(',', ".").parse().ok()),
        )
        .changed()
    })
    .inner
}

fn tabla(ui: &mut Ui, t: &Tema, columnas: &[&str], filas: usize, celda: impl Fn(usize) -> Vec<String>) {
    let mut tb = TableBuilder::new(ui)
        .striped(true)
        .cell_layout(Layout::right_to_left(Align::Center))
        .auto_shrink(false);
    for i in 0..columnas.len() {
        tb = tb.column(if i == 0 {
            Column::initial(110.0).at_least(60.0)
        } else {
            Column::remainder().at_least(80.0)
        });
    }
    tb.header(28.0, |mut h| {
        for c in columnas {
            h.col(|ui| {
                ui.add_space(10.0);
                ui.label(RichText::new(*c).font(media(12.0)).color(t.texto_3));
            });
        }
    })
    .body(|b| {
        b.rows(24.0, filas, |mut f| {
            for valor in celda(f.index()) {
                f.col(|ui| {
                    ui.add_space(10.0);
                    ui.label(valor);
                });
            }
        });
    });
}

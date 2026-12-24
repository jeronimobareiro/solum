// SPDX-License-Identifier: GPL-3.0-or-later
//! Cambios a mano del terreno desde el panel: cota de un punto, subir o bajar todo y simplificar.

use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use anahi_grilla::Geoide;
use anahi_proyecto::edicion::Simplificado;
use anahi_proyecto::{Estado, Proyecto};
use eframe::egui::{RichText, Spinner, Ui, vec2};

use crate::controles::{dato, etiqueta};
use crate::estilo::{Tema, num};
use crate::ventana::numero;

pub struct Retoques {
    /// Punto y cota que se está escribiendo.
    cota: Option<(usize, f64)>,
    subir: f64,
    error: f64,
    tarea: Option<Tarea>,
}

struct Tarea {
    /// Versión del proyecto con que se empezó: si cambió, lo calculado ya no sirve.
    version: u64,
    fin: Receiver<Result<Simplificado, String>>,
}

impl Retoques {
    pub fn nuevo() -> Self {
        Self {
            cota: None,
            subir: 0.0,
            error: 0.05,
            tarea: None,
        }
    }

    /// Campo para corregir la cota de un punto. El terreno se rehace al terminar de escribir.
    pub fn cota(&mut self, ui: &mut Ui, t: &Tema, p: &Proyecto, i: usize) -> Option<Estado> {
        let actual = p.puntos[i].z;
        if self.cota.is_none_or(|(k, _)| k != i) {
            self.cota = Some((i, actual));
        }
        let (_, z) = self.cota.as_mut()?;
        let r = ui
            .horizontal(|ui| {
                ui.spacing_mut().interact_size = vec2(110.0, 26.0);
                etiqueta(ui, t, "Cota");
                ui.add(
                    numero(z, 0.01)
                        .range(-1000.0..=9000.0)
                        .suffix(" m")
                        .custom_formatter(|n, _| num(n, 3)),
                )
            })
            .inner;
        if r.has_focus() || r.dragged() {
            return None;
        }
        let nueva = *z;
        self.cota = None;
        ((nueva - actual).abs() > 1e-9).then(|| p.cambiar_cotas([(i, (nueva * 1e4).round() / 1e4)]))
    }

    pub fn subir(&mut self, ui: &mut Ui, t: &Tema, p: &Proyecto) -> Option<Estado> {
        let mut aplicar = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size = vec2(80.0, 26.0);
            etiqueta(ui, t, "Subir todo");
            ui.add(
                numero(&mut self.subir, 0.01)
                    .range(-1000.0..=1000.0)
                    .suffix(" m")
                    .custom_formatter(|n, _| num(n, 3)),
            )
            .on_hover_text("Con un número negativo, baja");
            aplicar = ui
                .add_enabled(self.subir != 0.0, eframe::egui::Button::new("Aplicar"))
                .clicked();
        });
        if p.edicion.desplazamiento != 0.0 {
            dato(ui, t, "Ya se movió", &format!("{} m", num(p.edicion.desplazamiento, 3)));
        }
        aplicar.then(|| p.subir(std::mem::take(&mut self.subir)))
    }

    /// Pasar las cotas del GPS con un modelo de geoide.
    pub fn geoide(&self, ui: &mut Ui, t: &Tema, p: &Proyecto) -> Option<Result<Estado, String>> {
        let nota = |ui: &mut Ui, texto: &str| {
            ui.label(RichText::new(texto).color(t.texto_3));
        };
        if let Some(g) = &p.edicion.geoide {
            dato(ui, t, "Geoide", &g.modelo);
            dato(ui, t, "Se restó", &format!("{} m en promedio", num(g.media(), 3)));
            nota(
                ui,
                "Compará con un mojón de cota conocida. Si queda una diferencia pareja, corregila en Triángulos, con Subir todo.",
            );
            return ui
                .button("Volver a las cotas del GPS")
                .clicked()
                .then(|| Ok(p.sin_geoide()));
        }
        if anahi_proyecto::sistema::utm(&p.sistema).is_none() {
            nota(
                ui,
                "Para pasar cotas del GPS a nivel del mar, el terreno tiene que tener un sistema UTM.",
            );
            return None;
        }
        nota(
            ui,
            "Si las cotas vinieron del GPS sin corregir, son sobre el elipsoide. En Paraguay eso da entre 3 y 24 m de más.",
        );
        ui.horizontal(|ui| {
            let modelo = if ui.button("Pasar con EGM2008").clicked() {
                Geoide::egm2008()
            } else if ui.button("Otro modelo…").clicked() {
                let elegido = rfd::FileDialog::new()
                    .set_title("Elegir un modelo de geoide")
                    .add_filter("Modelos de geoide", &["gtx", "isg", "tif", "tiff"])
                    .add_filter("Todos los archivos", &["*"])
                    .pick_file();
                Geoide::abrir(&elegido?)
            } else {
                return None;
            };
            Some(modelo.and_then(|m| p.con_geoide(&m)))
        })
        .inner
    }

    /// Reducir puntos sin pasar un error. La cuenta va en otro hilo porque puede tardar segundos.
    pub fn simplificar(&mut self, ui: &mut Ui, t: &Tema, p: &Proyecto) -> Option<Result<Estado, String>> {
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size = vec2(80.0, 26.0);
            etiqueta(ui, t, "Error máximo");
            ui.add_enabled(
                self.tarea.is_none(),
                numero(&mut self.error, 0.005)
                    .range(0.001..=20.0)
                    .suffix(" m")
                    .custom_formatter(|n, _| num(n, 3)),
            );
        });
        if let Some(tarea) = &self.tarea {
            let r = match tarea.fin.try_recv() {
                Ok(r) => r,
                Err(TryRecvError::Empty) => {
                    ui.horizontal(|ui| {
                        ui.add(Spinner::new().size(16.0));
                        ui.label(RichText::new("Buscando los puntos que hacen falta…").color(t.texto_2));
                    });
                    ui.ctx().request_repaint_after(Duration::from_millis(100));
                    return None;
                }
                Err(TryRecvError::Disconnected) => Err("La cuenta se cortó.".to_owned()),
            };
            let vieja = tarea.version != p.version;
            self.tarea = None;
            return (!vieja).then(|| r.map(|s| s.estado));
        }
        let quitados = p.edicion.simplificados.len();
        if quitados > 0 {
            let error = p.edicion.error_simplificado.unwrap_or_default();
            let texto = format!(
                "Quedan {} de {} puntos. Al simplificar, ninguno de los quitados quedó a más de {} m.",
                num(p.en_uso() as f64, 0),
                num((p.en_uso() + quitados) as f64, 0),
                num(error, 3)
            );
            ui.label(RichText::new(texto).color(t.texto_2));
        }
        ui.horizontal(|ui| {
            if ui.button("Simplificar").clicked() {
                let (d, nombre, error) = (p.documento(), p.nombre.clone(), self.error);
                let (aviso, fin) = channel();
                std::thread::spawn(move || {
                    let r = Proyecto::desde(d, &nombre).and_then(|p| p.simplificar(error));
                    // Si la ventana ya se cerró, nadie espera la respuesta.
                    let _ = aviso.send(r);
                });
                self.tarea = Some(Tarea {
                    version: p.version,
                    fin,
                });
            }
            (quitados > 0 && ui.button("Volver a todos").clicked()).then(|| Ok(p.sin_simplificar()))
        })
        .inner
    }
}

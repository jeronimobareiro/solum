// SPDX-License-Identifier: GPL-3.0-or-later
//! Nube de puntos: qué clases entran, cuánto se aligera y la lectura, que va en otro hilo.

use std::collections::BTreeSet;
use std::ops::ControlFlow;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use anahi_formato::PuntoLeido;
use anahi_nube::{Ajuste, Aligerado, Ficha, Formato, Nube, Recuento, Unidad, nombre_clase};
use anahi_proyecto::importacion::de_nube;
use eframe::egui::{ProgressBar, RichText, ScrollArea, Ui};

use crate::estilo::{Tema, media, num};
use crate::ventana::numero;

/// Con más que esto el terreno se arma, pero la ventana deja de responder con soltura.
const TOPE: usize = 500_000;
const SUELO: u8 = 2;

pub struct Abierta {
    nube: Nube,
    ajuste: Ajuste,
    /// Con qué ajuste se leyó y qué dio.
    leida: Option<(Ajuste, Resumen)>,
    tarea: Option<Tarea>,
    metros: [f64; 2],
}

struct Resumen {
    quedan: usize,
    considerados: u64,
    error: f64,
    recuento: Recuento,
}

struct Tarea {
    ajuste: Ajuste,
    leidos: Arc<AtomicU64>,
    parar: Arc<AtomicBool>,
    fin: Receiver<Result<(Aligerado, Recuento), String>>,
}

impl Drop for Tarea {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::Relaxed);
    }
}

impl Abierta {
    pub fn abrir(ruta: &Path) -> Result<Self, String> {
        let nube = Nube::abrir(ruta)?;
        let f = nube.ficha();
        let planta = match f.unidad {
            Unidad::Grados => {
                return Err(
                    "La nube está en latitud y longitud. Exportala en coordenadas planas, como UTM, y volvé a probar."
                        .to_owned(),
                );
            }
            Unidad::Lineal(m) => m,
            Unidad::SinDeclarar => 1.0,
        };
        let cota = match f.unidad_cota {
            Unidad::Lineal(m) => m,
            _ => planta,
        };
        let clases = if f.trae_clases { vec![SUELO] } else { Vec::new() };
        let ajuste = Ajuste {
            celda: 1.0 / planta,
            // Encendido parte también el ruido de un suelo plano y deja puntos encimados: lo decide la persona.
            error_max: None,
            clases,
            tope: TOPE,
        };
        let mut a = Self {
            nube,
            ajuste,
            leida: None,
            tarea: None,
            metros: [planta, cota],
        };
        a.leer();
        Ok(a)
    }

    pub fn ficha(&self) -> &Ficha {
        self.nube.ficha()
    }

    pub fn leyendo(&self) -> bool {
        self.tarea.is_some()
    }

    fn leer(&mut self) {
        let (aviso, fin) = channel();
        let (leidos, parar) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicBool::new(false)));
        let (nube, ajuste, l, p) = (self.nube.clone(), self.ajuste.clone(), leidos.clone(), parar.clone());
        std::thread::spawn(move || {
            let r = nube.aligerar(&ajuste, |a| {
                l.store(a.leidos, Ordering::Relaxed);
                if p.load(Ordering::Relaxed) {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            });
            // Si la ventana ya se cerró, nadie espera la respuesta.
            let _ = aviso.send(r);
        });
        self.tarea = Some(Tarea {
            ajuste: self.ajuste.clone(),
            leidos,
            parar,
            fin,
        });
    }

    /// Los puntos, en metros, cuando la lectura termina.
    pub fn recibir(&mut self) -> Option<Result<Vec<PuntoLeido>, String>> {
        let r = match self.tarea.as_ref()?.fin.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("La lectura de la nube se cortó.".to_owned()),
        };
        let ajuste = self.tarea.take()?.ajuste.clone();
        Some(r.map(|(a, recuento)| {
            let puntos = de_nube(&a, self.metros[0], self.metros[1]);
            let resumen = Resumen {
                quedan: a.puntos.len(),
                considerados: a.considerados,
                error: a.error * self.metros[1],
                recuento,
            };
            self.leida = Some((ajuste, resumen));
            puntos
        }))
    }

    /// Lo que se guarda en el proyecto en lugar del archivo.
    pub fn descripcion(&self, archivo: &str) -> Vec<u8> {
        let f = self.ficha();
        let Some((a, r)) = &self.leida else { return Vec::new() };
        let j = serde_json::json!({
            "archivo": archivo,
            "version": f.version,
            "puntos_en_el_archivo": f.puntos,
            "epsg": f.epsg,
            "metros_por_unidad": self.metros,
            "clases_usadas": a.clases,
            "celda": a.celda,
            "error_max": a.error_max,
            "puntos_considerados": r.considerados,
            "puntos_guardados": r.quedan,
            "diferencia_de_cota_maxima": r.error,
        });
        serde_json::to_vec_pretty(&j).unwrap_or_default()
    }

    pub fn avisos(&self) -> Vec<(usize, String)> {
        let f = self.ficha();
        let mut v = Vec::new();
        if !f.trae_clases {
            v.push("La nube no dice qué puntos son suelo: entran también árboles, techos y vehículos.");
        } else if self
            .leida
            .as_ref()
            .is_some_and(|(a, r)| a.clases == [SUELO] && r.quedan == 0)
        {
            v.push("Ningún punto está marcado como suelo. Elegí otras clases y volvé a leer.");
        }
        if f.unidad == Unidad::SinDeclarar {
            v.push("La nube no dice en qué unidad está: se lee en metros.");
        } else if self.metros[0] != 1.0 {
            v.push("La nube está en pies: se pasa a metros.");
        }
        if self.leida.as_ref().is_some_and(|(_, r)| !r.recuento.completo) {
            v.push("La lectura no llegó al final del archivo.");
        }
        v.into_iter().map(|s| (0, s.to_owned())).collect()
    }

    pub fn mostrar(&mut self, ui: &mut Ui, t: &Tema) {
        let f = self.nube.ficha().clone();
        let n = |v: u64| num(v as f64, 0);
        let formato = match f.formato {
            Formato::Las => "LAS",
            Formato::Laz => "LAZ",
            Formato::E57 => "E57",
        };
        let mut texto = format!("{} puntos · {formato} {}", n(f.puntos), f.version);
        if f.escaneos > 1 {
            texto += &format!(" · {} escaneos", f.escaneos);
        }
        ui.label(RichText::new(texto).font(media(13.0)));
        ui.add_space(8.0);
        let titulo = |ui: &mut Ui, s: &str| {
            ui.label(RichText::new(s).font(media(12.0)).color(t.texto_3));
        };
        let leyendo = self.leyendo();
        ui.add_enabled_ui(!leyendo, |ui| {
            if f.trae_clases {
                titulo(ui, "Clases que entran");
                let cuantos = self.leida.as_ref().map(|(_, r)| &r.recuento.por_clase);
                let mut lista: BTreeSet<u8> = self.ajuste.clases.iter().copied().chain([SUELO]).collect();
                if let Some(c) = cuantos {
                    lista.extend((0..=255u8).filter(|k| c[usize::from(*k)] > 0));
                }
                let mut elegidas: BTreeSet<u8> = self.ajuste.clases.iter().copied().collect();
                ScrollArea::vertical().max_height(210.0).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for c in lista {
                        let mut va = elegidas.contains(&c);
                        let mut nombre = nombre_clase(c).to_owned();
                        if let Some(k) = cuantos {
                            nombre += &format!(" · {} puntos", n(k[usize::from(c)]));
                        }
                        if ui.checkbox(&mut va, nombre).changed() {
                            if va {
                                elegidas.insert(c);
                            } else if elegidas.len() > 1 {
                                // Sin ninguna, la lectura traería todas.
                                elegidas.remove(&c);
                            }
                        }
                    }
                });
                self.ajuste.clases = elegidas.into_iter().collect();
                ui.add_space(8.0);
            }
            titulo(ui, "Cuánto se aligera");
            ui.horizontal(|ui| {
                ui.label("Un punto cada");
                let mut celda = self.ajuste.celda * self.metros[0];
                if ui
                    .add(
                        numero(&mut celda, 0.02)
                            .range(0.05..=100.0)
                            .suffix(" m")
                            .custom_formatter(|n, _| num(n, 2)),
                    )
                    .changed()
                {
                    self.ajuste.celda = celda / self.metros[0];
                }
            });
            ui.horizontal(|ui| {
                let mut pone = self.ajuste.error_max.is_some();
                let ayuda = "Donde el terreno sube o baja más que esto dentro de una celda, quedan más puntos";
                ui.checkbox(&mut pone, "Más puntos donde la cota cambia más de")
                    .on_hover_text(ayuda);
                let mut e = self.ajuste.error_max.unwrap_or(0.1 / self.metros[1]) * self.metros[1];
                ui.add_enabled(
                    pone,
                    numero(&mut e, 0.005)
                        .range(0.01..=10.0)
                        .suffix(" m")
                        .custom_formatter(|n, _| num(n, 2)),
                );
                self.ajuste.error_max = pone.then_some(e / self.metros[1]);
            });
        });
        ui.add_space(10.0);
        if let Some(tarea) = &self.tarea {
            let leidos = tarea.leidos.load(Ordering::Relaxed);
            let parte = leidos as f32 / f.puntos.max(1) as f32;
            ui.add(
                ProgressBar::new(parte)
                    .desired_width(ui.available_width().min(420.0))
                    .text(format!("Leyendo: {} de {} puntos", n(leidos), n(f.puntos))),
            );
            ui.ctx().request_repaint_after(Duration::from_millis(80));
            return;
        }
        let igual = self.leida.as_ref().is_some_and(|(a, _)| *a == self.ajuste);
        if ui
            .add_enabled(!igual, eframe::egui::Button::new("Leer con este ajuste"))
            .clicked()
        {
            self.leer();
        }
        if let Some((_, r)) = &self.leida {
            ui.add_space(8.0);
            ui.label(format!(
                "Quedan {} de {} puntos. Entre un punto quitado y el que lo representa hay hasta {} m de cota.",
                num(r.quedan as f64, 0),
                n(r.considerados),
                num(r.error, 2)
            ));
        }
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later
//! Secciones transversales de un eje: el dibujo de una y la tabla de todas, con áreas y volúmenes.

use eframe::egui::{Align, Layout, RichText, Ui, UiBuilder, vec2};

use anahi_formato::slm;
use anahi_proyecto::Muestra;
use anahi_proyecto::ejes::Trazado;

use crate::estilo::{Tema, num, semi};
use crate::seccion::{self, Puntas};
use crate::ventana::tabla;

/// Devuelve la sección que se eligió, si se eligió otra.
pub fn mostrar(
    ui: &mut Ui,
    t: &Tema,
    trazado: &Trazado,
    ancho: slm::Secciones,
    con_final: bool,
    k: usize,
) -> Option<usize> {
    let mut elegida = None;
    let r = ui.available_rect_before_wrap();
    let (dibujo, lista) = r.split_left_right_at_fraction(0.44);
    let s = &trazado.secciones[k];
    let n = trazado.secciones.len();
    ui.scope_builder(UiBuilder::new().max_rect(dibujo), |ui| {
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            for (texto, otra, ayuda) in [
                ("‹", k.checked_sub(1), "Sección anterior"),
                ("›", Some(k + 1).filter(|k| *k < n), "Sección siguiente"),
            ] {
                let boton = ui.add_enabled_ui(otra.is_some(), |ui| {
                    ui.add_sized(vec2(26.0, 24.0), eframe::egui::Button::new(texto))
                });
                if boton.inner.on_hover_text(ayuda).clicked() {
                    elegida = otra;
                }
            }
            ui.label(RichText::new(trazado.escrita(s.distancia, 2)).font(semi(13.0)));
            let texto = format!("Sección {} de {n}, mirando hacia adelante", k + 1);
            ui.label(RichText::new(texto).color(t.texto_3));
        });
        let m: Vec<Muestra> = (s.cortes.iter().flatten())
            .map(|q| Muestra {
                d: q[0] + ancho.izquierda,
                terreno: q[1],
                fin: q[2],
            })
            .collect();
        let puntas = Puntas {
            nombres: ["Izq.", "Der."],
            desde: -ancho.izquierda,
        };
        let nombres = ["Terreno", "Final"];
        let largo = ancho.izquierda + ancho.derecha;
        seccion::mostrar(ui, t, &m, largo, con_final, nombres, &puntas);
    });
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(lista)
            .layout(Layout::top_down(Align::Min)),
        |ui| {
            let id = ui.scope_id().with("metodo");
            let mut medias = ui.data(|d| d.get_temp(id)).unwrap_or(false);
            ui.add_space(4.0);
            if con_final {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Volumen").color(t.texto_3));
                    ui.selectable_value(&mut medias, false, "Prismoidal")
                        .on_hover_text("Usa también la sección del medio de cada tramo. Es el más preciso.");
                    ui.selectable_value(&mut medias, true, "Áreas medias")
                        .on_hover_text("Promedia las dos secciones de cada tramo. Es el de las planillas de obra.");
                });
                ui.data_mut(|d| d.insert_temp(id, medias));
            } else {
                let nota = "Las áreas y los volúmenes comparan el terreno con la superficie final. Todavía no hay ninguna plataforma.";
                ui.label(RichText::new(nota).color(t.texto_3));
            }
            let columnas = [
                "Progresiva",
                "Corte (m²)",
                "Relleno (m²)",
                "Corte (m³)",
                "Relleno (m³)",
            ];
            let filas = if con_final { n + 1 } else { n };
            let clic = tabla(ui, t, &columnas, filas, Some(k), None, |i| {
                let volumen = |v: anahi_eje::Volumen| {
                    (if medias { v.area_media } else { v.prismoidal }).map(|v| num(v, 1))
                };
                let Some(s) = trazado.secciones.get(i) else {
                    let cabeza = ["Total".to_owned(), String::new(), String::new()];
                    return cabeza.into_iter().chain(volumen(trazado.total)).collect();
                };
                let mut v = vec![trazado.escrita(s.distancia, 2)];
                if con_final {
                    v.extend([num(s.areas.corte, 2), num(s.areas.relleno, 2)]);
                    v.extend(volumen(s.volumen));
                } else {
                    v.extend(["—"; 4].map(str::to_owned));
                }
                v
            });
            elegida = clic.filter(|i| *i < n).or(elegida);
        },
    );
    elegida
}

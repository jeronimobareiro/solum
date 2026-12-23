// SPDX-License-Identifier: GPL-3.0-or-later
//! Controles propios, todos con los colores del tema.

use eframe::egui::{
    Align2, Color32, CornerRadius, Rect, Response, Sense, Stroke, StrokeKind, Ui, WidgetInfo, accesskit::Role, pos2,
    vec2,
};

use crate::estilo::{Tema, letra, media};
use crate::iconos;

/// Botón de solo ícono; el nombre va en la ayuda emergente y en el nombre accesible.
pub fn icono(ui: &mut Ui, t: &Tema, clave: &str, nombre: &str, activo: bool, lado: f32) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(lado, lado), Sense::click());
    let fondo = if activo {
        t.acento_suave
    } else if resp.hovered() {
        t.hover
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(r, CornerRadius::same(6), fondo);
    let color = if !ui.is_enabled() {
        t.deshabilitado
    } else if activo {
        t.acento
    } else {
        t.texto_2
    };
    iconos::pintar(ui, clave, Rect::from_center_size(r.center(), vec2(18.0, 18.0)), color);
    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, activo, nombre));
    resp.on_hover_text(nombre)
}

/// Grupo de botones sobre un fondo tenue.
pub fn grupo<R>(ui: &mut Ui, t: &Tema, contenido: impl FnOnce(&mut Ui) -> R) -> R {
    grupo_sobre(ui, t, t.fondo, contenido)
}

/// Igual que [`grupo`], con otro fondo: el del panel cuando va sobre el dibujo.
pub fn grupo_sobre<R>(ui: &mut Ui, t: &Tema, fondo: Color32, contenido: impl FnOnce(&mut Ui) -> R) -> R {
    eframe::egui::Frame::new()
        .fill(fondo)
        .stroke(Stroke::new(1.0, if fondo == t.panel { t.borde } else { fondo }))
        .corner_radius(7)
        .inner_margin(3)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.horizontal(contenido).inner
        })
        .inner
}

pub fn separador(ui: &mut Ui, t: &Tema) {
    let (r, _) = ui.allocate_exact_size(vec2(9.0, 28.0), Sense::hover());
    ui.painter()
        .vline(r.center().x, r.y_range().shrink(5.0), Stroke::new(1.0, t.borde_fuerte));
}

/// Fila del árbol: ícono, nombre, cantidad y flecha.
pub fn fila(ui: &mut Ui, t: &Tema, clave: &str, nombre: &str, dato: &str, elegida: bool) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    let g = ui.painter();
    if elegida {
        g.rect_filled(r, 0.0, t.acento_suave);
    } else if resp.hovered() {
        g.rect_filled(r, 0.0, t.hover);
    }
    g.hline(r.x_range(), r.bottom(), Stroke::new(1.0, t.borde));
    let y = r.center().y;
    iconos::pintar(
        ui,
        clave,
        Rect::from_center_size(pos2(r.left() + 22.0, y), vec2(16.0, 16.0)),
        t.acento,
    );
    let color = if elegida { t.acento_texto } else { t.texto };
    let n = g.text(
        pos2(r.left() + 40.0, y),
        Align2::LEFT_CENTER,
        nombre,
        media(13.0),
        color,
    );
    g.text(
        pos2(n.right() + 8.0, y),
        Align2::LEFT_CENTER,
        dato,
        letra(12.0),
        t.texto_3,
    );
    let x = r.right() - 16.0;
    g.line(
        vec![pos2(x - 2.0, y - 4.0), pos2(x + 2.0, y), pos2(x - 2.0, y + 4.0)],
        Stroke::new(1.4, t.texto_3),
    );
    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, elegida, nombre));
    resp
}

/// Pestaña de texto con subrayado de acento.
pub fn pestana(ui: &mut Ui, t: &Tema, nombre: &str, activa: bool) -> Response {
    let color = if activa { t.acento_texto } else { t.texto_2 };
    let gal = ui
        .painter()
        .layout_no_wrap(nombre.to_owned(), if activa { media(13.0) } else { letra(13.0) }, color);
    let (r, resp) = ui.allocate_exact_size(vec2(gal.size().x + 4.0, 30.0), Sense::click());
    let color = if resp.hovered() && !activa { t.texto } else { color };
    ui.painter()
        .galley_with_override_text_color(r.center() - gal.size() / 2.0, gal, color);
    if activa {
        ui.painter()
            .hline(r.x_range(), r.bottom() - 1.0, Stroke::new(2.0, t.acento));
    }
    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, activa, nombre));
    resp
}

/// Etapa del flujo de trabajo, en la barra de título.
pub fn etapa(ui: &mut Ui, t: &Tema, nombre: &str, activa: bool, disponible: bool) -> Response {
    let color = if !disponible {
        t.deshabilitado
    } else if activa {
        t.acento_texto
    } else {
        t.texto_2
    };
    let gal = ui
        .painter()
        .layout_no_wrap(nombre.to_owned(), if activa { media(13.0) } else { letra(13.0) }, color);
    let (r, resp) = ui.allocate_exact_size(vec2(gal.size().x + 24.0, 28.0), Sense::click());
    if activa {
        ui.painter().rect(
            r,
            CornerRadius::same(5),
            t.panel,
            Stroke::new(1.0, t.borde),
            StrokeKind::Inside,
        );
    }
    ui.painter().galley(r.center() - gal.size() / 2.0, gal, color);
    resp.widget_info(|| WidgetInfo::selected(Role::Button, disponible, activa, nombre));
    resp
}

pub fn dato(ui: &mut Ui, t: &Tema, nombre: &str, valor: &str) {
    ui.horizontal(|ui| {
        etiqueta(ui, t, nombre);
        ui.label(valor);
    });
}

/// Nombre de un campo en su columna de ancho fijo.
pub fn etiqueta(ui: &mut Ui, t: &Tema, nombre: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(96.0, ui.spacing().interact_size.y), Sense::hover());
    ui.painter()
        .text(r.left_center(), Align2::LEFT_CENTER, nombre, letra(13.0), t.texto_2);
}

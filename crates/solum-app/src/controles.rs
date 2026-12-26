// SPDX-License-Identifier: GPL-3.0-or-later
//! Controles propios, todos con los colores del tema.

use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    Align2, Color32, Context, CornerRadius, Id, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder,
    WidgetInfo, accesskit::Role, pos2, vec2,
};

use crate::estilo::{Tema, letra, media, semi};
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

/// Fila del árbol: ícono, nombre, cantidad y, si es una capa, el ojo que la muestra u oculta.
///
/// `capa` trae la visibilidad y si se puede cambiar en la vista actual.
pub fn fila(
    ui: &mut Ui,
    t: &Tema,
    clave: &str,
    nombre: &str,
    dato: &str,
    elegida: bool,
    capa: Option<(&mut bool, bool)>,
) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    let g = ui.painter();
    if elegida {
        g.rect_filled(r, 0.0, t.acento_suave);
    } else if resp.hovered() {
        g.rect_filled(r, 0.0, t.hover);
    }
    let y = r.center().y;
    iconos::pintar(
        ui,
        clave,
        Rect::from_center_size(pos2(r.left() + 22.0, y), vec2(16.0, 16.0)),
        if elegida { t.acento } else { t.texto_2 },
    );
    let color = if elegida { t.acento_texto } else { t.texto };
    let n = g.text(
        pos2(r.left() + 40.0, y),
        Align2::LEFT_CENTER,
        nombre,
        letra(13.0),
        color,
    );
    g.text(
        pos2(n.right() + 8.0, y),
        Align2::LEFT_CENTER,
        dato,
        letra(12.0),
        t.texto_3,
    );
    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, elegida, nombre));
    if let Some((visible, disponible)) = capa {
        let zona = Rect::from_center_size(pos2(r.right() - 22.0, y), vec2(26.0, 26.0));
        let ojo = ui.interact(zona, resp.id.with("ojo"), Sense::click());
        let color = match (disponible, ojo.hovered(), *visible) {
            (false, _, _) => t.deshabilitado,
            (_, true, _) => t.acento,
            (_, _, true) => t.texto_2,
            _ => t.texto_3,
        };
        let clave = if *visible { "ojo" } else { "ojo_cerrado" };
        iconos::pintar(
            ui,
            clave,
            Rect::from_center_size(zona.center(), vec2(16.0, 16.0)),
            color,
        );
        let ayuda = match (disponible, *visible) {
            (false, _) => "Solo en planta".to_owned(),
            (_, true) => format!("Ocultar {}", nombre.to_lowercase()),
            _ => format!("Mostrar {}", nombre.to_lowercase()),
        };
        ojo.widget_info(|| WidgetInfo::selected(Role::Button, true, *visible, &ayuda));
        if ojo.on_hover_text(ayuda).clicked() && disponible {
            *visible = !*visible;
        }
    }
    resp
}

/// Título de un grupo de filas.
pub fn titulo_grupo(ui: &mut Ui, t: &Tema, nombre: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
    ui.painter().text(
        pos2(r.left() + 14.0, r.center().y + 2.0),
        Align2::LEFT_CENTER,
        nombre,
        media(12.0),
        t.texto_3,
    );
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
pub fn etapa(ui: &mut Ui, t: &Tema, nombre: &str, activa: bool) -> Response {
    let color = if activa { t.acento_texto } else { t.texto_2 };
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
    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, activa, nombre));
    resp
}

pub fn dato(ui: &mut Ui, t: &Tema, nombre: &str, valor: &str) {
    ui.horizontal(|ui| {
        etiqueta(ui, t, nombre);
        // Un nombre de archivo largo no ensancha el panel; entero se ve al pasar el ratón.
        ui.add(eframe::egui::Label::new(valor).truncate());
    });
}

/// Lo que hay para corregir, arriba de los campos.
///
/// Va siempre, aunque no haya nada: si apareciera recién con el primer aviso, egui les cambiaría la identidad
/// a los campos de abajo y el que se está escribiendo perdería lo que falta.
pub fn avisos<S: Into<String>>(ui: &mut Ui, t: &Tema, v: impl IntoIterator<Item = S>) {
    ui.vertical(|ui| {
        ui.set_max_width(ancho_de_texto(ui));
        for a in v {
            ui.label(eframe::egui::RichText::new(a).color(t.corte));
        }
    });
}

/// Ancho para un texto de varios renglones. Una fila ancha estira el panel, y sin tope el texto se cortaría en el borde.
pub fn ancho_de_texto(ui: &Ui) -> f32 {
    ui.available_width().min(ui.clip_rect().width() - 34.0).max(160.0)
}

/// Lo que queda para el campo a la derecha de su nombre.
pub const CAMPO: f32 = 150.0;

/// Nombre de un campo. Se estira con el panel para que los campos queden contra el borde derecho.
pub fn etiqueta(ui: &mut Ui, t: &Tema, nombre: &str) {
    let libre = ui.available_width().min(ui.clip_rect().width() - 34.0);
    let ancho = (libre - CAMPO - ui.spacing().item_spacing.x).clamp(96.0, 260.0);
    let (r, _) = ui.allocate_exact_size(vec2(ancho, ui.spacing().interact_size.y), Sense::hover());
    ui.painter()
        .text(r.left_center(), Align2::LEFT_CENTER, nombre, letra(13.0), t.texto_2);
}

/// Lo que se lee de un grupo sin abrirlo.
pub struct Resumen {
    pub texto: String,
    /// Hay algo para corregir adentro.
    pub mal: bool,
}

impl<S: Into<String>> From<S> for Resumen {
    fn from(s: S) -> Self {
        Self {
            texto: s.into(),
            mal: false,
        }
    }
}

fn estado(clave: &str) -> Id {
    Id::unique(("grupo de propiedades", clave))
}

/// El último grupo que se abrió con el ratón, una sola vez: el dibujo de abajo lo acompaña.
pub fn recien_abierto(ctx: &Context) -> Option<&'static str> {
    ctx.data_mut(|d| d.remove_temp(Id::unique("grupo recién abierto")))
}

/// Abre un grupo desde otro lado.
pub fn abrir(ctx: &Context, clave: &str) {
    ctx.data_mut(|d| d.insert_temp(estado(clave), true));
}

/// Grupo de campos que se pliega, con su resumen a la vista. Recuerda si estaba abierto aunque se elija otra cosa.
pub fn plegable(
    ui: &mut Ui,
    t: &Tema,
    clave: &'static str,
    titulo: &str,
    resumen: impl Into<Resumen>,
    de_entrada: bool,
    contenido: impl FnOnce(&mut Ui),
) {
    let resumen = resumen.into();
    let mut abierto = ui.data(|d| d.get_temp(estado(clave))).unwrap_or(de_entrada);
    ui.spacing_mut().item_spacing.y = 0.0;
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
    let todo = Rect::from_x_y_ranges(ui.clip_rect().x_range(), r.y_range());
    let g = ui.painter().clone();
    if resp.hovered() {
        g.rect_filled(todo, 0.0, t.hover);
    }
    g.hline(todo.x_range(), r.top(), Stroke::new(1.0, t.borde));
    let c = pos2(r.left() + 3.0, r.center().y);
    let flecha = if abierto {
        [vec2(-4.0, -2.0), vec2(0.0, 2.0), vec2(4.0, -2.0)]
    } else {
        [vec2(-2.0, -4.0), vec2(2.0, 0.0), vec2(-2.0, 4.0)]
    };
    g.add(Shape::line(flecha.map(|d| c + d).to_vec(), Stroke::new(1.4, t.texto_3)));
    let color = if resumen.mal { t.corte } else { t.texto_3 };
    for (texto, letra, color, y) in [
        (titulo, semi(13.0), t.texto, -8.0),
        (resumen.texto.as_str(), letra(11.0), color, 9.0),
    ] {
        let mut l = LayoutJob::simple_singleline(texto.to_owned(), letra, color);
        l.wrap = TextWrapping::truncate_at_width((todo.right() - r.left() - 32.0).max(60.0));
        let gal = g.layout_job(l);
        g.galley(pos2(r.left() + 16.0, r.center().y + y - gal.size().y / 2.0), gal, color);
    }
    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, abierto, titulo));
    if resp.clicked() {
        abierto = !abierto;
        ui.data_mut(|d| {
            d.insert_temp(estado(clave), abierto);
            if abierto {
                d.insert_temp(Id::unique("grupo recién abierto"), clave);
            }
        });
    }
    if abierto {
        // Con identidad propia: si otro grupo de arriba se abre o se pliega, el campo que se está escribiendo sigue.
        ui.scope_builder(UiBuilder::new().scope_id(estado(clave).with("adentro")), |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            contenido(ui);
        });
        ui.add_space(10.0);
    }
    ui.spacing_mut().item_spacing.y = 4.0;
}

// SPDX-License-Identifier: GPL-3.0-or-later
//! Diagrama de masas de un eje: dónde sobra o falta tierra, y cuánto hay que llevarla.

use eframe::egui::{
    Align, Align2, Color32, DragValue, Id, Layout, Mesh, PointerButton, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui,
    UiBuilder, epaint::PathStroke, pos2, vec2,
};

use anahi_eje::Masas;
use anahi_formato::slm::Acarreo;
use anahi_proyecto::ejes::Trazado;

use crate::estilo::{Tema, letra, media, num};
use crate::planta::{mezcla, placa};
use crate::seccion::redondo;
use crate::ventana::tabla;

#[derive(Default)]
pub struct Eventos {
    /// Distancia sobre el eje señalada con el ratón.
    pub marca: Option<f64>,
    pub acarreo: Option<Acarreo>,
}

pub fn mostrar(ui: &mut Ui, t: &Tema, trazado: &Trazado, m: &Masas, a: Acarreo) -> Eventos {
    let mut ev = Eventos::default();
    let r = ui.available_rect_before_wrap();
    let (dibujo, lista) = r.split_left_right_at_fraction(0.58);
    ui.scope_builder(UiBuilder::new().max_rect(dibujo), |ui| {
        dibujar(ui, t, trazado, m, a, &mut ev);
    });
    let lista = UiBuilder::new().max_rect(lista).layout(Layout::top_down(Align::Min));
    ui.scope_builder(lista, |ui| {
        ajustes(ui, t, m, a, &mut ev);
        ui.add_space(4.0);
        movimientos(ui, t, trazado, m);
    });
    ev
}

fn ajustes(ui: &mut Ui, t: &Tema, m: &Masas, a: Acarreo, ev: &mut Eventos) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Línea de compensación").color(t.texto_2));
        let mut linea = m.linea;
        let campo = DragValue::new(&mut linea).speed(1.0).suffix(" m³");
        let campo = campo.custom_formatter(|v, _| num(v, 1));
        let campo = campo.custom_parser(|v| v.trim().replace('.', "").replace(',', ".").parse().ok());
        let ayuda =
            "Lo que queda entre la línea y la curva se compensa dentro de la obra. También se arrastra en el dibujo.";
        if ui.add(campo).on_hover_text(ayuda).changed() {
            ev.acarreo = Some(Acarreo {
                linea: Some(linea),
                ..a
            });
        }
        let boton = ui.add_enabled_ui(a.linea.is_some(), |ui| ui.button("La de menos transporte"));
        if boton.inner.clicked() {
            ev.acarreo = Some(Acarreo { linea: None, ..a });
        }
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new("Distancia libre").color(t.texto_2));
        let mut libre = a.libre;
        let campo = DragValue::new(&mut libre).speed(5.0).range(0.0..=1.0e6).suffix(" m");
        let campo = campo.custom_formatter(|v, _| num(v, 0));
        let campo = campo.custom_parser(|v| v.trim().replace('.', "").replace(',', ".").parse().ok());
        let ayuda = "Lo que ya está incluido en el precio de la excavación. Lo que viaja más se mide aparte.";
        if ui.add(campo).on_hover_text(ayuda).changed() {
            ev.acarreo = Some(Acarreo { libre, ..a });
        }
        let total = m.total();
        if a.libre > 0.0 {
            let texto = format!(
                "{} m³ viajan más, {} m³·m por encima",
                num(total.largo, 0),
                num(total.momento_largo, 0)
            );
            ui.label(RichText::new(texto).color(t.texto_3));
        }
    });
}

fn movimientos(ui: &mut Ui, t: &Tema, trazado: &Trazado, m: &Masas) {
    let tramo = |a: f64, b: f64| [trazado.escrita(a, 0), trazado.escrita(b, 0)];
    let mut filas: Vec<Vec<String>> = Vec::new();
    let mut poner = |que: &str, [a, b]: [String; 2], v: f64, d: Option<[f64; 2]>| {
        let [d, momento] = d.map_or([String::new(), String::new()], |d| [num(d[0], 0), num(d[1], 0)]);
        filas.push(vec![que.to_owned(), a, b, num(v, 1), d, momento]);
    };
    for a in &m.acarreos {
        let que = if a.adelante { "Adelante" } else { "Atrás" };
        poner(
            que,
            tramo(a.desde, a.hasta),
            a.volumen,
            Some([a.distancia(), a.momento]),
        );
    }
    if m.cruzado > 0.0 {
        poner("Al costado", Default::default(), m.cruzado, None);
    }
    for r in &m.restos {
        let que = if r.volumen > 0.0 { "Sobra" } else { "Falta" };
        poner(que, tramo(r.desde, r.hasta), r.volumen.abs(), None);
    }
    let total = m.total();
    if total.volumen > 0.0 {
        let d = [total.distancia(), total.momento];
        poner("Total", Default::default(), total.volumen, Some(d));
    }
    let columnas = ["Tierra", "Desde", "Hasta", "m³", "Distancia (m)", "m³·m"];
    tabla(ui, t, &columnas, filas.len(), None, None, |i| filas[i].clone());
}

fn dibujar(ui: &mut Ui, t: &Tema, trazado: &Trazado, m: &Masas, a: Acarreo, ev: &mut Eventos) {
    let (r, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    let g = ui.painter_at(r);
    let area = Rect::from_min_max(r.min + vec2(74.0, 26.0), r.max - vec2(22.0, 26.0));
    if area.width() < 80.0 || area.height() < 30.0 {
        return;
    }
    let (menor, mayor) = (m.curva.iter()).fold((0.0_f64, 0.0_f64), |(a, b), q| (a.min(q[1]), b.max(q[1])));
    if mayor - menor < 1e-6 {
        let texto = "Todavía no hay tierra para mover: agregá la rasante y la sección tipo del camino.";
        g.text(r.center(), Align2::CENTER_CENTER, texto, letra(13.0), t.texto_2);
        return;
    }
    let ex = f64::from(area.width()) / trazado.eje.largo();
    let ey = f64::from(area.height()) * 0.9 / (mayor - menor);
    let medio = f64::midpoint(menor, mayor);
    let x = |s: f64| area.left() + (s * ex) as f32;
    let y = |v: f64| area.center().y - ((v - medio) * ey) as f32;
    let en = |s: f64, v: f64| pos2(x(s), y(v));

    let paso = redondo(28.0 / ey);
    let mut v = (menor / paso).floor() * paso;
    while v <= mayor + paso {
        if area.y_range().contains(y(v)) {
            let color = if v.abs() < paso / 2.0 { t.texto_3 } else { t.rejilla };
            g.hline(area.x_range(), y(v), Stroke::new(1.0, color));
            let lugar = pos2(area.left() - 8.0, y(v));
            let decimales = usize::from(paso < 1.0);
            g.text(lugar, Align2::RIGHT_CENTER, num(v, decimales), letra(11.0), t.texto_2);
        }
        v += paso;
    }
    for s in trazado.progresivas.redondas(redondo(76.0 / ex).max(1.0)) {
        g.vline(x(s), area.y_range(), Stroke::new(1.0, t.rejilla));
        let lugar = pos2(x(s), area.bottom() + 12.0);
        g.text(
            lugar,
            Align2::CENTER_CENTER,
            trazado.escrita(s, 0),
            letra(11.0),
            t.texto_2,
        );
    }
    g.text(
        pos2(area.left(), r.top() + 13.0),
        Align2::LEFT_CENTER,
        "Tierra acumulada, en m³: sube donde sobra corte y baja donde falta relleno",
        letra(11.0),
        t.texto_2,
    );

    rellenar(&g, t, m, &en);
    let entera = [pos2(area.left(), y(m.linea)), pos2(area.right(), y(m.linea))];
    g.extend(Shape::dashed_line(&entera, Stroke::new(1.0, t.texto_3), 3.0, 4.0));
    let quebrada: Vec<Pos2> = m.referencia.iter().map(|q| en(q[0], q[1])).collect();
    g.extend(Shape::dashed_line(&quebrada, Stroke::new(1.6, t.texto), 7.0, 4.0));
    let curva = m.curva.iter().map(|q| en(q[0], q[1])).collect();
    g.add(Shape::line(curva, PathStroke::new(2.4, t.acento)));
    for a in &m.acarreos {
        let ancho = x(a.hasta) - x(a.desde);
        let flecha = if a.adelante { "→" } else { "←" };
        let texto = format!("{flecha} {} m³ a {} m", num(a.volumen, 0), num(a.distancia(), 0));
        let gal = g.layout_no_wrap(texto, media(11.0), t.texto);
        let s = f64::midpoint(a.desde, a.hasta);
        let [arriba, abajo] = [m.en(s).unwrap_or(m.linea), referencia(m, s)].map(y);
        // Donde no entra, el dato queda en la tabla.
        if ancho > gal.size().x + 8.0 && (arriba - abajo).abs() > 22.0 {
            let lugar = pos2(x(s), f32::midpoint(arriba, abajo));
            g.galley(lugar - gal.size() / 2.0, gal, t.texto);
        }
    }

    // Mover la línea de compensación.
    let id = Id::unique("linea_de_compensacion");
    let sobre = |q: Pos2| (q.y - y(m.linea)).abs() < 7.0 && area.x_range().contains(q.x);
    if resp.drag_started_by(PointerButton::Primary) {
        let agarrada = ui.input(|i| i.pointer.press_origin()).is_some_and(sobre);
        ui.data_mut(|d| d.insert_temp(id, agarrada));
    }
    let agarrada = resp.dragged() && ui.data(|d| d.get_temp(id)).unwrap_or(false);
    if agarrada || resp.hover_pos().is_some_and(sobre) {
        ui.ctx().set_cursor_icon(eframe::egui::CursorIcon::ResizeVertical);
    }
    if let (true, Some(q)) = (agarrada, resp.interact_pointer_pos()) {
        let v = (medio - f64::from(q.y - area.center().y) / ey).clamp(menor, mayor);
        // Al metro cúbico, o más fino en una obra chica.
        let paso = redondo(1.0 / ey).min(1.0);
        ev.acarreo = Some(Acarreo {
            linea: Some((v / paso).round() * paso),
            ..a
        });
    }
    let Some(q) = resp.hover_pos().filter(|q| area.x_range().contains(q.x)) else {
        return;
    };
    let s = f64::from(q.x - area.left()) / ex;
    if let Some(v) = m.en(s) {
        g.vline(q.x, area.y_range(), Stroke::new(1.0, t.texto_3));
        g.circle_filled(en(s, v), 3.5, t.acento);
        let texto = format!("{} · {} m³", trazado.escrita(s, 2), num(v, 1));
        let ancho = g.layout_no_wrap(texto.clone(), media(12.0), t.texto).size().x / 2.0 + 8.0;
        let centro =
            q.x.clamp(area.left() + ancho, (area.right() - ancho).max(area.left() + ancho));
        placa(&g, t, pos2(centro, area.top() + 12.0), &texto, t.texto);
    }
    ev.marca = Some(s);
}

/// Contra qué se compensa en ese lugar.
fn referencia(m: &Masas, s: f64) -> f64 {
    let v = &m.referencia;
    let i = v.partition_point(|q| q[0] <= s).clamp(1, v.len() - 1);
    let (a, b) = (v[i - 1], v[i]);
    let k = if b[0] > a[0] { (s - a[0]) / (b[0] - a[0]) } else { 1.0 };
    a[1] + (b[1] - a[1]) * k.clamp(0.0, 1.0)
}

/// Entre la curva y su referencia: un color si la tierra va hacia adelante y otro si vuelve.
fn rellenar(g: &eframe::egui::Painter, t: &Tema, m: &Masas, en: &impl Fn(f64, f64) -> Pos2) {
    let mut malla = Mesh::default();
    for w in m.referencia.windows(2).filter(|w| w[1][0] > w[0][0]) {
        let [s0, s1] = [w[0][0], w[1][0]];
        let q = [s0, s1].map(|s| (s, m.en(s).unwrap_or(0.0), referencia(m, s)));
        let color: Color32 = if q[0].1 + q[1].1 > q[0].2 + q[1].2 {
            t.corte
        } else {
            t.relleno
        };
        let color = mezcla(t.panel, color, 0.28);
        let k = malla.vertices.len() as u32;
        for (s, a, b) in q {
            malla.colored_vertex(en(s, a), color);
            malla.colored_vertex(en(s, b), color);
        }
        malla.add_triangle(k, k + 1, k + 2);
        malla.add_triangle(k + 1, k + 2, k + 3);
    }
    g.add(Shape::mesh(malla));
}

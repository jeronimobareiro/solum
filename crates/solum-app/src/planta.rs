// SPDX-License-Identifier: GPL-3.0-or-later
//! Vista en planta, dibujada con el pintor de egui.

use eframe::egui::{
    Align2, Color32, CornerRadius, Mesh, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, epaint, pos2, vec2,
};

use crate::datos::Proyecto;
use crate::estilo::{Tema, cota, letra, media, num, semi};

pub struct Camara {
    pub centro: [f64; 2],
    /// Píxeles lógicos por metro; 0 pide encuadrar.
    pub escala: f64,
}

impl Camara {
    fn a_pantalla(&self, r: Rect, p: [f64; 2]) -> Pos2 {
        let dx = (p[0] - self.centro[0]) * self.escala;
        let dy = (p[1] - self.centro[1]) * self.escala;
        pos2(r.center().x + dx as f32, r.center().y - dy as f32)
    }
    fn a_mundo(&self, r: Rect, p: Pos2) -> [f64; 2] {
        [
            self.centro[0] + f64::from(p.x - r.center().x) / self.escala,
            self.centro[1] - f64::from(p.y - r.center().y) / self.escala,
        ]
    }
    pub fn acercar(&mut self, factor: f64) {
        self.escala = (self.escala * factor).clamp(0.5, 400.0);
    }
}

pub struct Mostrar {
    pub puntos: bool,
    pub triangulos: bool,
    pub curvas: bool,
    pub breaklines: bool,
}

/// Dibuja la planta. Devuelve `Some(true)` si se eligió la plataforma y `Some(false)` el terreno.
pub fn mostrar(
    ui: &mut Ui,
    t: &Tema,
    p: &Proyecto,
    cam: &mut Camara,
    ver: &Mostrar,
    elegida: bool,
) -> (Option<bool>, Option<[f64; 2]>) {
    let (r, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    if cam.escala <= 0.0 {
        let e = crate::datos::EXTENSION;
        cam.centro = Proyecto::centro();
        cam.escala = (f64::from(r.width()) / e[0]).max(f64::from(r.height()) / e[1]) * 0.98;
    }
    if resp.dragged() {
        let d = resp.drag_delta();
        cam.centro[0] -= f64::from(d.x) / cam.escala;
        cam.centro[1] += f64::from(d.y) / cam.escala;
    }
    if let Some(m) = resp.hover_pos() {
        let rueda = ui.input(|i| i.smooth_scroll_delta().y);
        if rueda != 0.0 {
            let antes = cam.a_mundo(r, m);
            cam.acercar(f64::from(rueda / 240.0).exp());
            let despues = cam.a_mundo(r, m);
            cam.centro[0] += antes[0] - despues[0];
            cam.centro[1] += antes[1] - despues[1];
        }
    }
    let g = ui.painter_at(r);
    g.rect_filled(r, 0.0, t.panel);
    rejilla(&g, r, t, cam);
    let xy = |q: [f64; 2]| cam.a_pantalla(r, q);

    if ver.triangulos {
        for c in &p.tin.caras {
            let v = c.map(|i| xy([p.tin.vertices[i].x, p.tin.vertices[i].y]));
            g.add(Shape::closed_line(v.to_vec(), Stroke::new(0.6, t.borde_fuerte)));
        }
    }
    if ver.curvas {
        // Zona de la plataforma, sus taludes y su globo: ahí no van rótulos.
        let f = &p.plataforma;
        let tapado = Rect::from_two_pos(
            xy([f.centro[0] - f.largo / 2.0, f.centro[1] - f.ancho / 2.0]),
            xy([f.centro[0] + f.largo / 2.0, f.centro[1] + f.ancho / 2.0]),
        );
        let tapado = Rect::from_min_max(tapado.min - vec2(60.0, 60.0), tapado.max + vec2(310.0, 60.0));
        for c in &p.curvas {
            let s = if c.maestra {
                Stroke::new(1.5, t.curva_maestra)
            } else {
                Stroke::new(0.8, t.curva)
            };
            for l in &c.lineas {
                let v: Vec<Pos2> = l.iter().map(|q| xy(*q)).collect();
                g.add(Shape::line(v.clone(), s));
                if c.maestra {
                    rotulo(&g, r, t, &v, tapado, &format!("{} m", cota(c.cota)));
                }
            }
        }
    }
    if ver.breaklines {
        for l in &p.breaklines {
            let v: Vec<Pos2> = l.iter().map(|q| xy([q.x, q.y])).collect();
            g.extend(Shape::dashed_line(&v, Stroke::new(1.6, t.texto_2), 9.0, 4.0));
        }
    }
    if ver.puntos {
        for q in &p.puntos {
            g.circle_filled(xy([q.x, q.y]), 1.3, t.texto_3);
        }
    }
    let cuerpo = plataforma(&g, t, p, &xy, elegida);
    let raton = resp.hover_pos().map(|m| cam.a_mundo(r, m));
    let clic = resp
        .clicked()
        .then(|| resp.interact_pointer_pos().is_some_and(|m| cuerpo.contains(m)));
    (clic, raton)
}

fn rejilla(g: &Painter, r: Rect, t: &Tema, cam: &Camara) {
    let paso = [1.0, 5.0, 10.0, 50.0, 100.0]
        .into_iter()
        .find(|p| p * cam.escala >= 28.0)
        .unwrap_or(500.0);
    let (a, b) = (cam.a_mundo(r, r.left_bottom()), cam.a_mundo(r, r.right_top()));
    let s = Stroke::new(1.0, t.rejilla);
    let mut x = (a[0] / paso).floor() * paso;
    while x <= b[0] {
        g.vline(cam.a_pantalla(r, [x, 0.0]).x, r.y_range(), s);
        x += paso;
    }
    let mut y = (a[1] / paso).floor() * paso;
    while y <= b[1] {
        g.hline(r.x_range(), cam.a_pantalla(r, [0.0, y]).y, s);
        y += paso;
    }
}

/// Rótulo de cota sobre la curva, girado con ella y con el fondo tapado.
fn rotulo(g: &Painter, r: Rect, t: &Tema, v: &[Pos2], tapado: Rect, texto: &str) {
    let largo: f32 = v.windows(2).map(|w| w[0].distance(w[1])).sum();
    if largo < 160.0 {
        return;
    }
    let galera = g.layout_no_wrap(texto.to_owned(), media(11.0), t.acento_texto);
    let medio = galera.size().x / 2.0 + 4.0;
    let en = |d: f32| {
        let mut resto = d;
        for w in v.windows(2) {
            let l = w[0].distance(w[1]);
            if resto <= l && l > 0.0 {
                return w[0].lerp(w[1], resto / l);
            }
            resto -= l;
        }
        v[v.len() - 1]
    };
    let c = [0.5, 0.35, 0.65, 0.2, 0.8]
        .map(|f| largo * f)
        .into_iter()
        .find(|d| r.shrink(50.0).contains(en(*d)) && !tapado.contains(en(*d)));
    let Some(c) = c else { return };
    let (a, b) = (en(c - medio), en(c + medio));
    let (a, b) = if b.x < a.x { (b, a) } else { (a, b) };
    let dir = (b - a).normalized();
    let m = a.lerp(b, 0.5);
    g.line_segment([m - dir * medio, m + dir * medio], Stroke::new(13.0, t.panel));
    let origen = m - dir * (galera.size().x / 2.0) - dir.rot90() * (galera.size().y / 2.0);
    g.add(epaint::TextShape::new(origen, galera, t.acento_texto).with_angle(dir.angle()));
}

fn plataforma(g: &Painter, t: &Tema, p: &Proyecto, xy: &impl Fn([f64; 2]) -> Pos2, elegida: bool) -> Rect {
    let f = &p.plataforma;
    let (a, b) = (f.largo / 2.0, f.ancho / 2.0);
    let rect = Rect::from_two_pos(
        xy([f.centro[0] - a, f.centro[1] - b]),
        xy([f.centro[0] + a, f.centro[1] + b]),
    );
    let n = p.taludes.len();
    let mut tapa = Mesh::default();
    let mut pies = Vec::new();
    for i in 0..n {
        let (s, q) = (&p.taludes[i], &p.taludes[(i + 1) % n]);
        if let (Some(sp), Some(qp)) = (s.pie, q.pie) {
            let color = if s.corte { t.corte } else { t.relleno };
            let k = tapa.vertices.len() as u32;
            for v in [s.borde, sp, qp, q.borde] {
                tapa.colored_vertex(xy(v), mezcla(t.panel, color, 0.10));
            }
            tapa.add_triangle(k, k + 1, k + 2);
            tapa.add_triangle(k, k + 2, k + 3);
            pies.push((xy(sp), xy(qp), color));
        }
    }
    g.add(Shape::mesh(tapa));
    // Rayado: arranca siempre del borde alto del talud y alterna largo y corto.
    for (i, s) in p.taludes.iter().enumerate() {
        let Some(pie) = s.pie else { continue };
        let (alto, bajo) = if s.corte {
            (xy(pie), xy(s.borde))
        } else {
            (xy(s.borde), xy(pie))
        };
        let fin = if i % 2 == 0 { bajo } else { alto.lerp(bajo, 0.45) };
        g.line_segment([alto, fin], Stroke::new(0.9, if s.corte { t.corte } else { t.relleno }));
    }
    for (u, v, color) in pies {
        g.line_segment([u, v], Stroke::new(1.6, color));
    }
    g.rect_filled(rect, 0.0, mezcla(t.panel, t.acento, 0.07));
    g.rect_stroke(
        rect,
        0.0,
        Stroke::new(if elegida { 2.6 } else { 1.6 }, t.acento),
        StrokeKind::Middle,
    );
    if rect.width() > 190.0 {
        g.text(
            rect.center() - vec2(0.0, 10.0),
            Align2::CENTER_CENTER,
            "Plataforma P1",
            media(13.0),
            t.texto,
        );
        g.text(
            rect.center() + vec2(0.0, 10.0),
            Align2::CENTER_CENTER,
            format!("Cota {} m", cota(f.cota)),
            letra(13.0),
            t.texto_2,
        );
    }
    let lejos_de_esquina = |q: [f64; 2]| (q[0] - f.centro[0]).abs() < a - 5.0 || (q[1] - f.centro[1]).abs() < b - 5.0;
    for (texto, color, corte) in [
        (rotulo_talud("Corte", f.talud_corte), t.corte, true),
        (rotulo_talud("Relleno", f.talud_relleno), t.relleno, false),
    ] {
        // En el talud más ancho de ese tipo.
        let mejor = p
            .taludes
            .iter()
            .filter(|s| s.corte == corte && lejos_de_esquina(s.borde))
            .filter_map(|s| Some((xy(s.borde), xy(s.pie?))))
            .max_by(|a, b| a.0.distance(a.1).total_cmp(&b.0.distance(b.1)));
        if let Some((u, v)) = mejor.filter(|(u, v)| u.distance(*v) > 26.0) {
            placa(g, t, u.lerp(v, 0.5), &texto, color);
        }
    }
    let lineas = [
        format!("Plataforma P1 · Cota {} m", cota(f.cota)),
        format!("Corte: {} m³", num(p.volumen.corte, 0)),
        format!("Relleno: {} m³", num(p.volumen.relleno, 0)),
    ];
    globo(g, t, rect, &lineas);
    rect
}

/// `Corte 1,5:1`, sin decimales de más.
fn rotulo_talud(nombre: &str, m: f64) -> String {
    let n = num(m, 2);
    format!("{nombre} {}:1", n.trim_end_matches('0').trim_end_matches(','))
}

fn placa(g: &Painter, t: &Tema, c: Pos2, texto: &str, color: Color32) {
    let gal = g.layout_no_wrap(texto.to_owned(), media(11.0), color);
    let r = Rect::from_center_size(c, gal.size() + vec2(8.0, 3.0));
    g.rect_filled(r, 3.0, t.panel);
    g.galley(r.min + vec2(4.0, 1.5), gal, color);
}

fn globo(g: &Painter, t: &Tema, plataforma: Rect, lineas: &[String; 3]) {
    let r = Rect::from_min_size(plataforma.right_center() + vec2(78.0, -70.0), vec2(212.0, 68.0));
    let ancla = pos2(plataforma.right() - 24.0, plataforma.center().y + 24.0);
    g.line_segment([ancla, r.left_center()], Stroke::new(1.0, t.texto_2));
    g.circle_filled(ancla, 3.0, t.texto_2);
    g.rect(
        r,
        CornerRadius::same(6),
        t.panel,
        Stroke::new(1.0, t.borde_fuerte),
        StrokeKind::Inside,
    );
    for (i, l) in lineas.iter().enumerate() {
        let f = if i == 0 { semi(12.0) } else { letra(12.0) };
        let c = [t.texto, t.corte, t.relleno][i];
        g.text(r.min + vec2(10.0, 15.0 + 19.0 * i as f32), Align2::LEFT_CENTER, l, f, c);
    }
}

pub fn mezcla(a: Color32, b: Color32, k: f32) -> Color32 {
    a.lerp_to_gamma(b, k)
}

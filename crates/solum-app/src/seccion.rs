// SPDX-License-Identifier: GPL-3.0-or-later
//! Gráfico de la sección: terreno natural contra superficie final, con el corte y el relleno pintados.

use eframe::egui::{Align2, Color32, Mesh, Pos2, Rect, Sense, Shape, Stroke, Ui, epaint::PathStroke, pos2, vec2};

use crate::estilo::{Tema, con_signo, letra, media, num};
use crate::planta::mezcla;
use crate::redes;
use anahi_proyecto::redes::Cruce;
use anahi_proyecto::{Muestra, Proyecto};

/// Exageraciones verticales posibles; se usa la mayor que entra y se declara.
pub const EXAGERACIONES: [f64; 7] = [20.0, 10.0, 5.0, 2.0, 1.5, 1.0, 0.5];

/// Cómo se nombran las puntas de la sección y desde dónde se mide.
pub struct Puntas {
    pub nombres: [&'static str; 2],
    pub desde: f64,
}

/// Lo que hace falta para poner algo encima de la sección ya dibujada.
pub struct Dibujo {
    /// Distancia señalada con el ratón.
    pub marca: Option<f64>,
    area: Rect,
    ex: f64,
    ez: f64,
    medio: f64,
}

impl Dibujo {
    /// Lugar en la pantalla de una distancia, medida desde la punta izquierda, y una cota.
    pub fn en(&self, d: f64, z: f64) -> Pos2 {
        pos2(
            self.area.left() + (d * self.ex) as f32,
            self.area.center().y - ((z - self.medio) * self.ez) as f32,
        )
    }
}

/// Dibuja la sección, si pasa por el terreno. `tubos` son los que la cruzan.
#[allow(clippy::too_many_arguments)]
pub fn mostrar(
    ui: &mut Ui,
    t: &Tema,
    m: &[Muestra],
    largo: f64,
    con_diseno: bool,
    nombres: [&str; 2],
    puntas: &Puntas,
    (p, tubos): (&Proyecto, &[Cruce]),
) -> Option<Dibujo> {
    let (r, resp) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    let g = ui.painter_at(r);
    if m.len() < 2 {
        g.text(
            r.center(),
            Align2::CENTER_CENTER,
            "La sección no pasa por el levantamiento.",
            letra(13.0),
            t.texto_2,
        );
        return None;
    }
    let area = Rect::from_min_max(r.min + vec2(62.0, 30.0), r.max - vec2(24.0, 24.0));
    if area.width() < 80.0 || area.height() < 30.0 {
        return None;
    }
    let (z0, z1) = m.iter().fold((f64::MAX, f64::MIN), |(a, b), q| {
        let fin = if con_diseno { q.fin } else { q.terreno };
        (a.min(q.terreno).min(fin), b.max(q.terreno).max(fin))
    });
    let (z0, z1) = (tubos.iter()).fold((z0, z1), |(a, b), c| (a.min(c.cota - c.radio), b.max(c.cota + c.radio)));
    let ex = f64::from(area.width()) / largo;
    let alto = f64::from(area.height());
    let k = EXAGERACIONES
        .into_iter()
        .find(|k| (z1 - z0) * ex * k <= alto * 0.9)
        .unwrap_or(0.5);
    let ez = (ex * k).min(alto * 0.9 / (z1 - z0).max(0.1));
    let medio = f64::midpoint(z0, z1);
    let mut dibujo = Dibujo {
        marca: None,
        area,
        ex,
        ez,
        medio,
    };
    let en = |d: f64, z: f64| dibujo.en(d, z);

    // Cotas a la izquierda y distancias abajo, en números redondos.
    let paso_z = redondo(28.0 / ez);
    let visible = alto / 2.0 / ez;
    let mut z = ((medio - visible) / paso_z).ceil() * paso_z;
    while z <= medio + visible {
        let y = en(0.0, z).y;
        g.hline(area.x_range(), y, Stroke::new(1.0, t.rejilla));
        let texto = num(z, if paso_z < 1.0 { 1 } else { 0 });
        g.text(
            pos2(area.left() - 8.0, y),
            Align2::RIGHT_CENTER,
            texto,
            letra(11.0),
            t.texto_2,
        );
        z += paso_z;
    }
    let paso_d = redondo(80.0 / ex);
    let mut d = (puntas.desde / paso_d).ceil() * paso_d;
    while d <= puntas.desde + largo {
        let x = en(d - puntas.desde, 0.0).x;
        g.vline(x, area.y_range(), Stroke::new(1.0, t.rejilla));
        let texto = num(d, if paso_d < 1.0 { 1 } else { 0 });
        g.text(
            pos2(x, area.bottom() + 11.0),
            Align2::CENTER_CENTER,
            texto,
            letra(11.0),
            t.texto_2,
        );
        d += paso_d;
    }
    for (x, ancla, s) in [
        (area.left(), Align2::LEFT_CENTER, puntas.nombres[0]),
        (area.right(), Align2::RIGHT_CENTER, puntas.nombres[1]),
    ] {
        g.text(pos2(x, r.top() + 16.0), ancla, s, media(12.0), t.texto);
    }

    if con_diseno {
        relleno(&g, t, m, &en);
        let fin: Vec<Pos2> = m.iter().map(|q| en(q.d, q.fin)).collect();
        g.add(Shape::line(fin, PathStroke::new(2.2, t.acento)));
    }
    let natural: Vec<Pos2> = m.iter().map(|q| en(q.d, q.terreno)).collect();
    if con_diseno {
        // A trazos donde el terreno deja de existir; igual se lee por debajo de la línea final.
        g.extend(Shape::dashed_line(&natural, Stroke::new(1.4, t.texto_2), 7.0, 3.0));
    } else {
        g.add(Shape::line(natural, PathStroke::new(1.8, t.texto_2)));
    }
    for c in tubos {
        let radios = [(c.radio * ex) as f32, (c.radio * ez) as f32];
        redes::corte(&g, t, p, c, en(c.distancia, c.cota), radios);
    }
    // Al lado del nombre de la primera punta.
    let corrida = 18.0 + 7.0 * puntas.nombres[0].chars().count() as f32;
    referencias(
        &g,
        t,
        area,
        (corrida, r.top() + 16.0),
        con_diseno.then_some(nombres),
        ez / ex,
    );

    let senalada = resp
        .hover_pos()
        .filter(|p| area.x_range().contains(p.x))
        .and_then(|raton| {
            let d = f64::from(raton.x - area.left()) / ex;
            m.iter().min_by(|a, b| (a.d - d).abs().total_cmp(&(b.d - d).abs()))
        });
    let Some(q) = senalada else { return Some(dibujo) };
    let x = en(q.d, 0.0).x;
    g.vline(x, area.y_range(), Stroke::new(1.0, t.texto_3));
    g.circle_filled(en(q.d, q.terreno), 3.0, t.texto_2);
    let mut texto = format!("{} m · Terreno {}", num(q.d + puntas.desde, 2), num(q.terreno, 2));
    if con_diseno {
        g.circle_filled(en(q.d, q.fin), 3.5, t.acento);
        let dz = q.fin - q.terreno;
        texto += &format!(" · Final {}", num(q.fin, 2));
        if dz.abs() > 1e-3 {
            let que = if dz < 0.0 { "Corte" } else { "Relleno" };
            texto += &format!(" · {que} {} m", con_signo(dz, 2));
        }
    }
    let gal = g.layout_no_wrap(texto, media(12.0), t.texto);
    let ancho = gal.size() + vec2(14.0, 8.0);
    let izquierda = (x + 10.0).min(area.right() - ancho.x);
    let caja = Rect::from_min_size(pos2(izquierda, area.top() + 2.0), ancho);
    g.rect_filled(caja, 5.0, t.panel);
    g.rect_stroke(
        caja,
        5.0,
        Stroke::new(1.0, t.borde_fuerte),
        eframe::egui::StrokeKind::Inside,
    );
    g.galley(caja.min + vec2(7.0, 4.0), gal, t.texto);
    dibujo.marca = Some(q.d);
    Some(dibujo)
}

/// Franja entre las dos líneas. Cada tramo toma el color de su diferencia media.
fn relleno(g: &eframe::egui::Painter, t: &Tema, m: &[Muestra], en: &impl Fn(f64, f64) -> Pos2) {
    let mut malla = Mesh::default();
    for w in m.windows(2) {
        let dz = w[0].fin - w[0].terreno + w[1].fin - w[1].terreno;
        if dz.abs() < 1e-3 {
            continue;
        }
        let c: Color32 = mezcla(t.panel, if dz < 0.0 { t.corte } else { t.relleno }, 0.38);
        let b = malla.vertices.len() as u32;
        for q in w {
            malla.colored_vertex(en(q.d, q.terreno), c);
            malla.colored_vertex(en(q.d, q.fin), c);
        }
        malla.add_triangle(b, b + 1, b + 2);
        malla.add_triangle(b + 1, b + 2, b + 3);
    }
    g.add(Shape::mesh(malla));
}

fn referencias(
    g: &eframe::egui::Painter,
    t: &Tema,
    area: Rect,
    (corrida, y): (f32, f32),
    nombres: Option<[&str; 2]>,
    k: f64,
) {
    let mut x = area.left() + corrida;
    let escribir = |x: f32, s: &str| {
        g.text(pos2(x, y), Align2::LEFT_CENTER, s, letra(11.0), t.texto_2)
            .right()
            + 16.0
    };
    if let Some([antes, despues]) = nombres {
        g.extend(Shape::dashed_line(
            &[pos2(x, y), pos2(x + 20.0, y)],
            Stroke::new(1.4, t.texto_2),
            7.0,
            3.0,
        ));
        x = escribir(x + 25.0, antes);
        g.hline(x..=x + 20.0, y, Stroke::new(2.2, t.acento));
        x = escribir(x + 25.0, despues);
        for (c, s) in [(t.corte, "Corte"), (t.relleno, "Relleno")] {
            let q = Rect::from_center_size(pos2(x + 5.0, y), vec2(10.0, 10.0));
            g.rect_filled(q, 2.0, mezcla(t.panel, c, 0.38));
            x = escribir(x + 15.0, s);
        }
    } else {
        g.hline(x..=x + 20.0, y, Stroke::new(1.8, t.texto_2));
        x = escribir(x + 25.0, "Terreno natural");
    }
    let escala = if (k - 1.0).abs() < 1e-9 {
        "Vertical sin exagerar".to_owned()
    } else {
        format!("Vertical ×{}", crate::estilo::corto(k))
    };
    escribir(x, &escala);
}

/// Menor de 1, 2 o 5 por una potencia de diez que no baja de `minimo`.
pub fn redondo(minimo: f64) -> f64 {
    let base = 10_f64.powf(minimo.log10().floor());
    [1.0, 2.0, 5.0]
        .into_iter()
        .map(|k| k * base)
        .find(|p| *p >= minimo)
        .unwrap_or(base * 10.0)
}

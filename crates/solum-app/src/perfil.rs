// SPDX-License-Identifier: GPL-3.0-or-later
//! Perfil del terreno a lo largo de un eje, con la rasante, que se edita acá mismo, y sus bandas.

use eframe::egui::{
    Align2, CursorIcon, Mesh, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, epaint::PathStroke, pos2, vec2,
};

use anahi_formato::slm::{Eje, VerticeDeRasante};
use anahi_geom::Corte;
use anahi_proyecto::ejes::Trazado;

use crate::estilo::{Tema, con_signo, letra, media, num};
use crate::medidas::{AIRE, ALTO, Medida, encima_de};
use crate::planta::{mezcla, placa};
use crate::seccion::{EXAGERACIONES, redondo};

/// Alto de una banda y ancho de sus nombres.
const BANDA: f32 = 17.0;
const NOMBRES: f32 = 78.0;

#[derive(Default)]
pub struct Eventos {
    /// Distancia sobre el eje señalada con el ratón.
    pub marca: Option<f64>,
    pub rasante: Option<Vec<VerticeDeRasante>>,
}

/// Qué parte del eje se ve; nada es todo.
pub type Vista = Option<[f64; 2]>;

/// Rasante como estaba al agarrarla, y qué vértice se mueve.
type Agarre = Option<(usize, Vec<VerticeDeRasante>)>;

pub fn mostrar(ui: &mut Ui, t: &Tema, trazado: &Trazado, e: &Eje, con_final: bool, vista: &mut Vista) -> Eventos {
    let mut ev = Eventos::default();
    let (r, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    let g = ui.painter_at(r);
    let largo = trazado.eje.largo();
    let bandas = if trazado.rasante.is_some() { 5 } else { 3 } + usize::from(trazado.peralte.is_some());
    let area = Rect::from_min_max(
        r.min + vec2(NOMBRES, 26.0),
        r.max - vec2(22.0, 6.0 + BANDA * bandas as f32),
    );
    if area.width() < 80.0 || area.height() < 30.0 {
        return ev;
    }
    let [s0, s1] = vista.unwrap_or([0.0, largo]);
    let ex = f64::from(area.width()) / (s1 - s0).max(0.1);

    // Todo lo que se ve tiene que entrar en el alto.
    let a_la_vista = |c: &[Corte], k: usize| -> Vec<f64> {
        (c.iter().flatten())
            .filter(|q| q[0] >= s0 && q[0] <= s1)
            .map(|q| q[k])
            .collect()
    };
    let mut cotas = a_la_vista(&trazado.perfil, 1);
    if con_final {
        cotas.extend(a_la_vista(&trazado.perfil, 2));
    }
    cotas.extend(
        (e.rasante.iter())
            .filter(|q| q.distancia >= s0 && q.distancia <= s1)
            .map(|q| q.cota),
    );
    let extremos = [s0, s1]
        .into_iter()
        .filter_map(|s| trazado.rasante.as_ref()?.en(s).map(|q| q[0]));
    cotas.extend(extremos);
    let (z0, z1) = cotas
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), z| (a.min(*z), b.max(*z)));
    if z1 < z0 {
        let texto = "Esta parte del eje no pasa por el terreno.";
        g.text(r.center(), Align2::CENTER_CENTER, texto, letra(13.0), t.texto_2);
        return ev;
    }
    // Mientras se arrastra un vértice la escala queda quieta.
    let id = resp.id.with("escala");
    let fija = ui.data(|d| d.get_temp::<(f64, f64)>(id)).filter(|_| resp.dragged());
    let (medio, ez) = fija.unwrap_or_else(|| {
        let alto = f64::from(area.height());
        let k = (EXAGERACIONES.into_iter())
            .find(|k| (z1 - z0) * ex * k <= alto * 0.86)
            .unwrap_or(0.5);
        (f64::midpoint(z0, z1), (ex * k).min(alto * 0.86 / (z1 - z0).max(0.1)))
    });
    ui.data_mut(|d| d.insert_temp(id, (medio, ez)));
    let x = |s: f64| area.left() + ((s - s0) * ex) as f32;
    let y = |z: f64| area.center().y - ((z - medio) * ez) as f32;
    let en = |s: f64, z: f64| pos2(x(s), y(z));

    cotas_al_costado(&g, t, area, medio, ez, &y);
    let paso = redondo(76.0 / ex).max(1.0);
    let marcas: Vec<f64> = (trazado.progresivas.redondas(paso).into_iter())
        .filter(|s| *s >= s0 && *s <= s1)
        .collect();
    for s in &marcas {
        g.vline(x(*s), area.top()..=r.bottom(), Stroke::new(1.0, t.rejilla));
    }

    let d = ui.painter_at(area);
    let trazo = |c: &[Corte], k: usize| -> Vec<Vec<Pos2>> {
        c.iter().map(|c| c.iter().map(|q| en(q[0], q[k])).collect()).collect()
    };
    for (c, raya) in trazado.costados.iter().zip([2.0, 6.0]) {
        for v in trazo(c, 1) {
            d.extend(Shape::dashed_line(&v, Stroke::new(1.0, t.texto_3), raya, 3.0));
        }
    }
    let rasante: Vec<(f64, f64)> = trazado.rasante.as_ref().map_or_else(Vec::new, |r| puntos(r, s0, s1));
    if let Some(r) = &trazado.rasante {
        relleno(&d, t, trazado, r, [s0, s1], &en);
    }
    if con_final {
        for v in trazo(&trazado.perfil, 2) {
            d.extend(Shape::dashed_line(&v, Stroke::new(1.6, t.relleno), 8.0, 3.0));
        }
    }
    for v in trazo(&trazado.perfil, 1) {
        d.add(Shape::line(v, PathStroke::new(1.8, t.texto_2)));
    }
    for c in trazado.faltas().filter(|c| c.regla.es_vertical()) {
        // Una falta sin largo se marca igual.
        let [a, b] = [c.desde.min(c.hasta - 2.0), c.hasta.max(c.desde + 2.0)].map(|s| s.clamp(s0, s1));
        let v: Vec<Pos2> = (0..=60)
            .filter_map(|i| {
                let s = a + (b - a) * f64::from(i) / 60.0;
                trazado.rasante.as_ref()?.en(s).map(|q| en(s, q[0]))
            })
            .collect();
        g.add(Shape::line(v, Stroke::new(11.0, t.corte.gamma_multiply(0.35))));
    }
    if !rasante.is_empty() {
        let v = rasante.iter().map(|(s, z)| en(*s, *z)).collect();
        d.add(Shape::line(v, PathStroke::new(2.4, t.acento)));
    }
    altos_y_bajos(&d, t, trazado, &en);
    let escala = format!("Vertical ×{}", crate::estilo::corto(ez / ex));
    referencias(
        &g,
        t,
        area,
        r.top() + 13.0,
        e,
        con_final,
        trazado.rasante.is_some(),
        &escala,
    );
    dibujar_bandas(&g, t, area, trazado, [s0, s1], &marcas, &x);

    // Editar la rasante.
    let agarre_id = resp.id.with("agarre");
    let raton = resp.interact_pointer_pos().or(resp.hover_pos());
    let sobre = |m: Pos2| (e.rasante.iter()).position(|q| en(q.distancia, q.cota).distance(m) < 10.0);
    if resp.drag_started() {
        let inicio = ui.input(|i| i.pointer.press_origin());
        let agarre: Agarre = inicio.and_then(sobre).map(|i| (i, e.rasante.clone()));
        ui.data_mut(|d| d.insert_temp(agarre_id, agarre));
    }
    let agarre: Agarre = ui.data(|d| d.get_temp(agarre_id)).flatten();
    if resp.dragged() {
        if let (Some((i, v)), Some(m)) = (&agarre, raton) {
            let mut v = v.clone();
            let cota = medio - f64::from(m.y - area.center().y) / ez;
            let mut s = s0 + f64::from(m.x - area.left()) / ex;
            // Los extremos se quedan en su progresiva; los demás, entre sus vecinos.
            if *i == 0 || *i == v.len() - 1 {
                s = v[*i].distancia;
            } else {
                s = s.clamp(v[*i - 1].distancia + 0.5, v[*i + 1].distancia - 0.5);
            }
            (v[*i].distancia, v[*i].cota) = ((s * 10.0).round() / 10.0, (cota * 100.0).round() / 100.0);
            ev.rasante = Some(v);
        } else if vista.is_some() {
            let corre = f64::from(resp.drag_delta().x) / ex;
            let corre = corre.clamp(s1 - largo, s0);
            *vista = Some([s0 - corre, s1 - corre]);
        }
    }
    if let Some(m) = resp.hover_pos() {
        let rueda = ui.input(|i| i.smooth_scroll_delta().y);
        if rueda != 0.0 {
            let k = f64::from(-rueda / 240.0).exp();
            let s = s0 + f64::from(m.x - area.left()) / ex;
            let (a, b) = ((s - (s - s0) * k).max(0.0), (s + (s1 - s) * k).min(largo));
            *vista = (b - a < largo * 0.999).then_some([a, b.max(a + 5.0).min(largo)]);
        }
    }
    let encima = raton.and_then(sobre);
    if encima.is_some() || (resp.dragged() && agarre.is_some()) {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
    if let Some(m) = resp.interact_pointer_pos() {
        if resp.secondary_clicked() && e.rasante.len() > 2 {
            if let Some(i) = sobre(m) {
                let mut v = e.rasante.clone();
                v.remove(i);
                let n = v.len() - 1;
                (v[0].largo, v[n].largo) = (0.0, 0.0);
                ev.rasante = Some(v);
            }
        } else if resp.double_clicked() && sobre(m).is_none() && !e.rasante.is_empty() && area.contains(m) {
            let s = s0 + f64::from(m.x - area.left()) / ex;
            let i = e.rasante.partition_point(|q| q.distancia < s);
            if i > 0 && i < e.rasante.len() {
                let mut v = e.rasante.clone();
                let cota = medio - f64::from(m.y - area.center().y) / ez;
                v.insert(
                    i,
                    VerticeDeRasante {
                        distancia: (s * 10.0).round() / 10.0,
                        cota: (cota * 100.0).round() / 100.0,
                        largo: 0.0,
                    },
                );
                ev.rasante = Some(v);
            }
        }
    }
    // La poligonal de la rasante y sus vértices.
    if !e.rasante.is_empty() {
        let v: Vec<Pos2> = e.rasante.iter().map(|q| en(q.distancia, q.cota)).collect();
        d.extend(Shape::dashed_line(&v, Stroke::new(0.8, t.acento), 3.0, 3.0));
        for (i, q) in v.iter().enumerate() {
            let lado = if encima == Some(i) { 9.0 } else { 7.0 };
            let caja = Rect::from_center_size(*q, vec2(lado, lado));
            g.rect(caja, 1.0, t.panel, Stroke::new(1.5, t.acento), StrokeKind::Middle);
        }
    }

    if ev.rasante.is_none() {
        let lugar = |i: usize| en(e.rasante[i].distancia, e.rasante[i].cota);
        ev.rasante = numeros(ui, t, area, e, [s0, s1], &lugar);
    }

    let Some(m) = resp.hover_pos().filter(|m| area.x_range().contains(m.x)) else {
        return ev;
    };
    let s = s0 + f64::from(m.x - area.left()) / ex;
    g.vline(m.x, area.y_range(), Stroke::new(1.0, t.texto_3));
    let mut texto = trazado.escrita(s, 2);
    if let Some([z, fin]) = trazado.cotas(s) {
        texto += &format!(" · Terreno {}", num(z, 2));
        g.circle_filled(en(s, z), 3.0, t.texto_2);
        if con_final && (fin - z).abs() > 1e-3 {
            texto += &format!(" · Final {}", num(fin, 2));
        }
    }
    if let Some([z, i]) = trazado.rasante.as_ref().and_then(|r| r.en(s)) {
        texto += &format!(" · Rasante {} · {} %", num(z, 2), con_signo(i * 100.0, 2));
        g.circle_filled(en(s, z), 3.5, t.acento);
        if let Some([terreno, _]) = trazado.cotas(s) {
            let que = if z < terreno { "Corte" } else { "Relleno" };
            texto += &format!(" · {que} {} m", num((z - terreno).abs(), 2));
        }
    }
    let ancho = g.layout_no_wrap(texto.clone(), media(12.0), t.texto).size().x + 16.0;
    let centro = m.x.clamp(
        area.left() + ancho / 2.0,
        (area.right() - ancho / 2.0).max(area.left() + ancho / 2.0),
    );
    placa(&g, t, pos2(centro, area.top() + 12.0), &texto, t.texto);
    ev.marca = Some(s);
    ev
}

/// La cota de cada vértice de la rasante y el largo de su curva, para escribirlos ahí mismo.
///
/// Los que se pisarían no se muestran: aparecen al acercar el perfil.
fn numeros(
    ui: &mut Ui,
    t: &Tema,
    area: Rect,
    e: &Eje,
    [s0, s1]: [f64; 2],
    lugar: &impl Fn(usize) -> Pos2,
) -> Option<Vec<VerticeDeRasante>> {
    const COTA: f32 = 74.0;
    const LARGO: f32 = 70.0;
    let mut v = e.rasante.clone();
    let ultimo = v.len().checked_sub(1)?;
    let mut ocupado: Vec<Rect> = Vec::new();
    let mut cambio = false;
    for (i, q) in v
        .iter_mut()
        .enumerate()
        .filter(|(_, q)| q.distancia >= s0 && q.distancia <= s1)
    {
        let con_curva = i > 0 && i < ultimo;
        let ancho = if con_curva { COTA + AIRE + LARGO } else { COTA };
        let c = lugar(i);
        // Arriba del vértice, o abajo si no entra: nunca encima, que de ahí se lo agarra.
        let mut r = encima_de(c - vec2(0.0, 12.0), ancho);
        if r.top() < area.top() {
            r = r.translate(vec2(0.0, ALTO + 22.0));
        }
        let corrido = r
            .left()
            .clamp(area.left() + 2.0, (area.right() - ancho).max(area.left() + 2.0));
        r = r.translate(vec2(corrido - r.left(), 0.0));
        if r.bottom() > area.bottom() || ocupado.iter().any(|o| o.expand(3.0).intersects(r)) {
            continue;
        }
        ocupado.push(r);
        let caja = Rect::from_min_size(r.min, vec2(COTA, ALTO));
        let nombre = format!("Cota V{}", i + 1);
        cambio |=
            Medida::metros(&nombre, -1000.0..=9000.0, 0.01).poner(ui, t, ("cota de rasante", i), caja, &mut q.cota);
        if con_curva {
            let caja = Rect::from_min_max(r.min + vec2(COTA + AIRE, 0.0), r.max);
            let campo = Medida::metros("Largo curva", 0.0..=5000.0, 1.0);
            cambio |= campo.poner(ui, t, ("curva de rasante", i), caja, &mut q.largo);
        }
    }
    cambio.then_some(v)
}

/// La rasante con un punto cada pocos metros en las curvas.
fn puntos(r: &anahi_eje::Rasante, s0: f64, s1: f64) -> Vec<(f64, f64)> {
    let mut s: Vec<f64> = r.quiebres().iter().map(|q| q.distancia).collect();
    for c in r.curvas() {
        // El vértice queda afuera de la curva: no es un punto de la rasante, solo un lugar más.
        s.extend((0..=24).map(|i| c.desde + c.largo * f64::from(i) / 24.0));
    }
    s.extend([s0, s1]);
    s.sort_by(f64::total_cmp);
    s.into_iter().filter_map(|s| r.en(s).map(|q| (s, q[0]))).collect()
}

fn relleno(
    g: &Painter,
    t: &Tema,
    trazado: &Trazado,
    r: &anahi_eje::Rasante,
    [s0, s1]: [f64; 2],
    en: &impl Fn(f64, f64) -> Pos2,
) {
    const N: u32 = 500;
    let mut malla = Mesh::default();
    let punto = |i: u32| {
        let s = s0 + (s1 - s0) * f64::from(i) / f64::from(N);
        Some((s, trazado.cotas(s)?[0], r.en(s)?[0]))
    };
    let mut antes = punto(0);
    for i in 1..=N {
        let ahora = punto(i);
        if let (Some(a), Some(b)) = (antes, ahora) {
            let dz = a.2 - a.1 + b.2 - b.1;
            let c = mezcla(t.panel, if dz < 0.0 { t.corte } else { t.relleno }, 0.30);
            let k = malla.vertices.len() as u32;
            for q in [a, b] {
                malla.colored_vertex(en(q.0, q.1), c);
                malla.colored_vertex(en(q.0, q.2), c);
            }
            malla.add_triangle(k, k + 1, k + 2);
            malla.add_triangle(k + 1, k + 2, k + 3);
        }
        antes = ahora;
    }
    g.add(Shape::mesh(malla));
}

pub fn cotas_al_costado(g: &Painter, t: &Tema, area: Rect, medio: f64, ez: f64, y: &impl Fn(f64) -> f32) {
    let paso = redondo(28.0 / ez);
    let visible = f64::from(area.height()) / 2.0 / ez;
    let mut z = ((medio - visible) / paso).ceil() * paso;
    while z <= medio + visible {
        g.hline(area.x_range(), y(z), Stroke::new(1.0, t.rejilla));
        let decimales = if paso < 0.1 { 2 } else { usize::from(paso < 1.0) };
        let lugar = pos2(area.left() - 8.0, y(z));
        g.text(lugar, Align2::RIGHT_CENTER, num(z, decimales), letra(11.0), t.texto_2);
        z += paso;
    }
}

fn altos_y_bajos(g: &Painter, t: &Tema, trazado: &Trazado, en: &impl Fn(f64, f64) -> Pos2) {
    for c in trazado.rasante.iter().flat_map(|r| r.curvas()) {
        let Some([s, z]) = c.extremo() else { continue };
        let q = en(s, z);
        // El triángulo apunta a la rasante desde afuera de la curva.
        let d = if c.convexa() { -1.0 } else { 1.0 };
        let v = vec![q, q + vec2(-5.0, 9.0 * d), q + vec2(5.0, 9.0 * d)];
        g.add(Shape::convex_polygon(v, t.acento, Stroke::NONE));
        let que = if c.convexa() { "Alto" } else { "Bajo" };
        let texto = format!("{que} {} · {}", trazado.escrita(s, 2), num(z, 2));
        // Contra el borde se corre hacia adentro: a medias no se lee.
        let y = (q.y + 20.0 * d).clamp(g.clip_rect().top() + 11.0, g.clip_rect().bottom() - 11.0);
        placa(g, t, pos2(q.x, y), &texto, t.acento_texto);
    }
}

#[allow(clippy::too_many_arguments)]
fn referencias(g: &Painter, t: &Tema, area: Rect, y: f32, e: &Eje, con_final: bool, con_rasante: bool, escala: &str) {
    let mut x = area.left();
    let mut poner = |s: Stroke, raya: Option<f32>, texto: &str| {
        let v = [pos2(x, y), pos2(x + 20.0, y)];
        match raya {
            Some(l) => g.extend(Shape::dashed_line(&v, s, l, 3.0)),
            None => {
                g.line_segment(v, s);
            }
        }
        let fin = g.text(pos2(x + 25.0, y), Align2::LEFT_CENTER, texto, letra(11.0), t.texto_2);
        x = fin.right() + 16.0;
    };
    poner(Stroke::new(1.8, t.texto_2), None, "Terreno en el eje");
    let s = Stroke::new(1.0, t.texto_3);
    poner(
        s,
        Some(2.0),
        &format!("A {} m a la izquierda", num(e.secciones.izquierda, 1)),
    );
    poner(
        s,
        Some(6.0),
        &format!("A {} m a la derecha", num(e.secciones.derecha, 1)),
    );
    if con_final {
        poner(Stroke::new(1.6, t.relleno), Some(8.0), "Con las plataformas");
    }
    if con_rasante {
        poner(Stroke::new(2.4, t.acento), None, "Rasante");
    }
    g.text(pos2(x, y), Align2::LEFT_CENTER, escala, letra(11.0), t.texto_2);
}

/// Progresiva, cotas y curvatura, debajo del dibujo y en su misma escala.
fn dibujar_bandas(
    g: &Painter,
    t: &Tema,
    area: Rect,
    trazado: &Trazado,
    [s0, s1]: [f64; 2],
    marcas: &[f64],
    x: &impl Fn(f64) -> f32,
) {
    let mut arriba = area.bottom() + 4.0;
    let ancho = area.left() - NOMBRES..=area.right() + 22.0;
    let banda = |nombre: &str, y: f32| {
        g.hline(ancho.clone(), y, Stroke::new(1.0, t.borde));
        let lugar = pos2(area.left() - 8.0, y + BANDA / 2.0);
        g.text(lugar, Align2::RIGHT_CENTER, nombre, letra(11.0), t.texto_3);
    };
    let numeros = |y: f32, f: &dyn Fn(f64) -> Option<(String, eframe::egui::Color32)>| {
        for s in marcas {
            if let Some((texto, color)) = f(*s) {
                let gal = g.layout_no_wrap(texto, letra(11.0), color);
                let medio = gal.size().x / 2.0;
                let c = x(*s).clamp(area.left() + medio, area.right() + 20.0 - medio);
                let q = pos2(c - medio, y + BANDA / 2.0 - gal.size().y / 2.0);
                g.rect_filled(Rect::from_min_size(q, gal.size()), 0.0, t.panel);
                g.galley(q, gal, color);
            }
        }
    };
    let cota = |s: f64| trazado.cotas(s).map(|q| q[0]);
    let roja = |s: f64| trazado.rasante.as_ref().and_then(|r| r.en(s)).map(|q| q[0]);
    banda("Progresiva", arriba);
    numeros(arriba, &|s| Some((trazado.escrita(s, 0), t.texto)));
    arriba += BANDA;
    banda("Terreno", arriba);
    numeros(arriba, &|s| cota(s).map(|z| (num(z, 2), t.texto_2)));
    arriba += BANDA;
    if trazado.rasante.is_some() {
        banda("Rasante", arriba);
        numeros(arriba, &|s| roja(s).map(|z| (num(z, 2), t.acento_texto)));
        arriba += BANDA;
        banda("Corte/relleno", arriba);
        numeros(arriba, &|s| {
            let d = roja(s)? - cota(s)?;
            Some((con_signo(d, 2), if d < 0.0 { t.corte } else { t.relleno }))
        });
        arriba += BANDA;
    }
    banda("Curvatura", arriba);
    let medio = arriba + BANDA / 2.0;
    let mayor = (trazado.eje.tramos().iter().flat_map(|t| t.curvatura)).fold(1e-9f64, |m, k| m.max(k.abs()));
    // Hacia arriba dobla a la derecha.
    let alto = |k: f64| medio - (k / mayor) as f32 * (BANDA / 2.0 - 2.0);
    for q in trazado.eje.tramos().iter().filter(|q| q.hasta() >= s0 && q.desde <= s1) {
        let [a, b] = [x(q.desde.max(s0)), x(q.hasta().min(s1))];
        let k = |s: f64| q.curvatura[0] + (q.curvatura[1] - q.curvatura[0]) * (s - q.desde) / q.largo;
        let v = vec![
            pos2(a, medio),
            pos2(a, alto(k(q.desde.max(s0)))),
            pos2(b, alto(k(q.hasta().min(s1)))),
            pos2(b, medio),
        ];
        g.add(Shape::line(v, PathStroke::new(1.2, t.texto_2)));
        if q.clase() == anahi_eje::Clase::Arco && b - a > 60.0 {
            let texto = format!("R {}", num(1.0 / q.curvatura[0].abs(), 1));
            let lugar = pos2((a + b) / 2.0, medio);
            let gal = g.layout_no_wrap(texto, letra(10.0), t.texto_2);
            let caja = Rect::from_center_size(lugar, gal.size() + vec2(4.0, -4.0));
            g.rect_filled(caja, 0.0, t.panel);
            g.galley(lugar - gal.size() / 2.0, gal, t.texto_2);
        }
    }
    let Some(p) = &trazado.peralte else { return };
    arriba += BANDA;
    banda("Peralte", arriba);
    let medio = arriba + BANDA / 2.0;
    g.hline(area.x_range(), medio, Stroke::new(1.0, t.rejilla));
    let mayor = (p.puntos().iter().flat_map(|q| q.1)).fold(1e-9f64, |m, e| m.max(e.abs()));
    let mut lugares: Vec<f64> = p.puntos().iter().map(|q| q.0).filter(|s| *s > s0 && *s < s1).collect();
    lugares.insert(0, s0);
    lugares.push(s1);
    // El borde izquierdo de la calzada lleno, y el derecho cortado: hacia arriba, más alto que el eje.
    for i in 0..2 {
        let v: Vec<Pos2> = (lugares.iter())
            .filter_map(|s| Some(pos2(x(*s), medio - (p.en(*s)?[i] / mayor) as f32 * (BANDA / 2.0 - 2.0))))
            .collect();
        if i == 0 {
            g.add(Shape::line(v, PathStroke::new(1.4, t.acento)));
        } else {
            g.extend(Shape::dashed_line(&v, Stroke::new(1.2, t.texto_2), 4.0, 3.0));
        }
    }
    for c in p.curvas.iter().filter(|c| c.completo[0] <= s1 && c.completo[1] >= s0) {
        let gal = g.layout_no_wrap(format!("{} %", num(c.peralte * 100.0, 1)), letra(10.0), t.texto_2);
        let lugar = pos2(x(f64::midpoint(c.completo[0], c.completo[1])), medio);
        g.rect_filled(
            Rect::from_center_size(lugar, gal.size() + vec2(4.0, -4.0)),
            0.0,
            t.panel,
        );
        g.galley(lugar - gal.size() / 2.0, gal, t.texto_2);
    }
}

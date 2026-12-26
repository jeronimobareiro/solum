// SPDX-License-Identifier: GPL-3.0-or-later
//! Perfil de una red por donde va el agua: terreno, cámaras, tubos y los que cruzan.

use eframe::egui::{Align2, Color32, Rect, Sense, Shape, Stroke, StrokeKind, Ui, epaint::PathStroke, pos2, vec2};

use anahi_proyecto::Proyecto;
use anahi_proyecto::redes::Perfil;
use anahi_redes::Red;

use crate::estilo::{Tema, letra, media, num, semi};
use crate::medidas::{ALTO, Medida, debajo_de, encima_de, repartir};
use crate::perfil::cotas_al_costado;
use crate::redes::{self, Elegido};
use crate::seccion::EXAGERACIONES;

const BANDA: f32 = 17.0;
const NOMBRES: f32 = 100.0;
const BANDAS: usize = 6;

pub enum Evento {
    Elegir(Elegido),
    /// La red con las cotas nuevas de su tubo elegido.
    Cambiar(Box<Red>),
}

pub fn mostrar(ui: &mut Ui, t: &Tema, p: &Proyecto, k: usize, perfil: &Perfil, elegido: Elegido) -> Option<Evento> {
    let (r, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click());
    let g = ui.painter_at(r);
    let (red, revision) = (&p.redes[k], &p.control_de_redes.revisiones[k]);
    let area = Rect::from_min_max(
        r.min + vec2(NOMBRES, 38.0),
        r.max - vec2(26.0, 6.0 + BANDA * BANDAS as f32),
    );
    let largo = perfil.camaras.last().copied().unwrap_or(0.0);
    if area.width() < 80.0 || area.height() < 30.0 || largo <= 0.0 {
        return None;
    }
    // Las cámaras del recorrido, en orden.
    let camaras: Vec<usize> = (perfil.tubos.first().map(|i| red.tubos[*i].desde).into_iter())
        .chain(perfil.tubos.iter().map(|i| red.tubos[*i].hasta))
        .collect();
    let tapa = |c: usize| red.fondo(c).zip(revision.profundidades[c]).map(|(z, h)| z + h);
    let terreno = perfil.terreno.iter().flatten();
    let cotas = terreno
        .flat_map(|q| [q[1], q[2]])
        .chain(perfil.tubos.iter().flat_map(|i| {
            let u = &red.tubos[*i];
            [
                u.cotas[0],
                u.cotas[1],
                u.cotas[0] + u.medida.interior,
                u.cotas[1] + u.medida.interior,
            ]
        }))
        .chain(camaras.iter().filter_map(|c| tapa(*c)))
        .chain(perfil.cruces.iter().flat_map(|c| [c.cota - c.radio, c.cota + c.radio]));
    let (z0, z1) = cotas.fold((f64::MAX, f64::MIN), |(a, b), z| (a.min(z), b.max(z)));
    let ex = f64::from(area.width()) / largo;
    let alto = f64::from(area.height());
    let exagera = (EXAGERACIONES.into_iter())
        .find(|k| (z1 - z0) * ex * k <= alto * 0.88)
        .unwrap_or(0.5);
    let ez = (ex * exagera).min(alto * 0.88 / (z1 - z0).max(0.1));
    let medio = f64::midpoint(z0, z1);
    let x = |s: f64| area.left() + (s * ex) as f32;
    let y = |z: f64| area.center().y - ((z - medio) * ez) as f32;
    let en = |s: f64, z: f64| pos2(x(s), y(z));
    cotas_al_costado(&g, t, area, medio, ez, &y);
    for s in &perfil.camaras {
        g.vline(x(*s), area.top()..=r.bottom(), Stroke::new(1.0, t.rejilla));
    }

    let d = ui.painter_at(area.expand2(vec2(8.0, 2.0)));
    let con_final = perfil.terreno.iter().flatten().any(|q| (q[1] - q[2]).abs() > 1e-3);
    for tramo in &perfil.terreno {
        let linea = |c: usize| tramo.iter().map(|q| en(q[0], q[c])).collect::<Vec<_>>();
        if con_final {
            d.extend(Shape::dashed_line(&linea(1), Stroke::new(1.4, t.texto_2), 7.0, 3.0));
            d.add(Shape::line(linea(2), PathStroke::new(2.2, t.acento)));
        } else {
            d.add(Shape::line(linea(1), PathStroke::new(1.8, t.texto_2)));
        }
    }
    let color = redes::color(t, red.clase);
    for (n, i) in perfil.tubos.iter().enumerate() {
        let (u, s) = (&red.tubos[*i], [perfil.camaras[n], perfil.camaras[n + 1]]);
        let mal = !revision.tramos[*i].faltas.is_empty();
        let (fondo, lomo) = (u.cotas, u.cotas.map(|z| z + u.medida.interior));
        let v = vec![
            en(s[0], fondo[0]),
            en(s[1], fondo[1]),
            en(s[1], lomo[1]),
            en(s[0], lomo[0]),
        ];
        let (borde, dentro) = if elegido == Elegido::Tubo(*i) {
            (Stroke::new(2.6, t.acento), 0.45)
        } else if mal {
            (Stroke::new(1.8, t.corte), 0.3)
        } else {
            (Stroke::new(1.6, color), 0.3)
        };
        d.add(Shape::convex_polygon(v, borde.color.gamma_multiply(dentro), borde));
    }
    for (c, s) in camaras.iter().zip(&perfil.camaras) {
        let Some(fondo) = red.fondo(*c) else { continue };
        let arriba = tapa(*c).unwrap_or(fondo + 1.0);
        let ancho = ((1.2 * ex) as f32).clamp(6.0, 26.0);
        if red.clase.a_presion() {
            let suya = elegido == Elegido::Camara(*c);
            let color = if suya { t.acento } else { color };
            if let Some(z) = red.eje(*c) {
                d.circle(
                    en(*s, z),
                    4.5,
                    t.panel,
                    Stroke::new(if suya { 2.4 } else { 1.6 }, color),
                );
            }
            let nombre = &red.camaras[*c].nombre;
            g.text(
                pos2(x(*s), area.top() - 8.0),
                Align2::CENTER_CENTER,
                nombre,
                semi(11.0),
                color,
            );
            continue;
        }
        let caja = Rect::from_x_y_ranges(x(*s) - ancho / 2.0..=x(*s) + ancho / 2.0, y(arriba)..=y(fondo));
        let suya = elegido == Elegido::Camara(*c);
        let borde = if suya {
            Stroke::new(2.4, t.acento)
        } else {
            Stroke::new(1.4, color)
        };
        d.rect(caja, 0.0, t.panel.gamma_multiply(0.75), borde, StrokeKind::Middle);
        let nombre = &red.camaras[*c].nombre;
        g.text(
            pos2(x(*s), area.top() - 8.0),
            Align2::CENTER_CENTER,
            nombre,
            semi(11.0),
            borde.color,
        );
    }
    for c in &perfil.cruces {
        redes::corte(
            &d,
            t,
            p,
            c,
            en(c.distancia, c.cota),
            [(c.radio * ex) as f32, (c.radio * ez) as f32],
        );
    }

    let mut arriba = area.bottom() + 4.0;
    let ancho = area.left() - NOMBRES..=area.right() + 26.0;
    let mut banda = |nombre: &str| {
        g.hline(ancho.clone(), arriba, Stroke::new(1.0, t.borde));
        let medio = arriba + BANDA / 2.0;
        g.text(
            pos2(area.left() - 28.0, medio),
            Align2::RIGHT_CENTER,
            nombre,
            letra(11.0),
            t.texto_3,
        );
        arriba += BANDA;
        medio
    };
    // Lo de cada cámara, si no pisa al anterior.
    let por_camara = |y: f32, f: &dyn Fn(usize, usize) -> Option<(String, Color32)>| {
        let mut fin = f32::MIN;
        for (n, (c, s)) in camaras.iter().zip(&perfil.camaras).enumerate() {
            let Some((texto, color)) = f(n, *c) else { continue };
            let gal = g.layout_no_wrap(texto, letra(11.0), color);
            let caja = Align2::CENTER_CENTER.anchor_size(pos2(x(*s), y), gal.size());
            if caja.left() > fin {
                fin = caja.right() + 5.0;
                g.rect_filled(caja, 0.0, t.panel);
                g.galley(caja.min, gal, color);
            }
        }
    };
    let por_tubo = |y: f32, f: &dyn Fn(usize) -> String| {
        for (n, i) in perfil.tubos.iter().enumerate() {
            let [a, b] = [perfil.camaras[n], perfil.camaras[n + 1]];
            let gal = g.layout_no_wrap(f(*i), letra(11.0), t.texto);
            if gal.size().x + 6.0 < ((b - a) * ex) as f32 {
                let lugar = pos2(x(f64::midpoint(a, b)), y) - gal.size() / 2.0;
                g.galley(lugar, gal, t.texto);
            }
        }
    };
    por_camara(banda("Distancia"), &|n, _| Some((num(perfil.camaras[n], 2), t.texto_2)));
    por_camara(
        banda(if red.clase.a_presion() { "Terreno" } else { "Tapa" }),
        &|_, c| tapa(c).map(|z| (num(z, 2), t.texto)),
    );
    por_camara(banda("Fondo"), &|_, c| {
        red.fondo(c).map(|z| (num(z, 2), t.acento_texto))
    });
    por_camara(banda("Profundidad"), &|_, c| {
        revision.profundidades[c].map(|h| (num(h, 2), t.texto))
    });
    por_tubo(banda("Tubo"), &|i| red.tubos[i].medida.nombre());
    por_tubo(banda("Largo, pend."), &|i| {
        let q = &revision.tramos[i];
        format!("{} m, {} %", num(q.largo, 2), num(q.pendiente * 100.0, 2))
    });

    // Qué es cada línea, arriba.
    let mut lugar = pos2(area.left(), r.top() + 12.0);
    let mut referencia = |s: Stroke, raya: bool, texto: &str| {
        let v = [lugar, lugar + vec2(20.0, 0.0)];
        if raya {
            g.extend(Shape::dashed_line(&v, s, 7.0, 3.0));
        } else {
            g.line_segment(v, s);
        }
        let fin = g.text(
            lugar + vec2(25.0, 0.0),
            Align2::LEFT_CENTER,
            texto,
            letra(11.0),
            t.texto_2,
        );
        lugar.x = fin.right() + 16.0;
    };
    if con_final {
        referencia(Stroke::new(1.4, t.texto_2), true, "Terreno natural");
        referencia(Stroke::new(2.2, t.acento), false, "Terreno terminado");
    } else {
        referencia(Stroke::new(1.8, t.texto_2), false, "Terreno");
    }
    referencia(Stroke::new(1.6, color), false, "Tubos");
    if perfil.tubos.iter().any(|i| !revision.tramos[*i].faltas.is_empty()) {
        referencia(Stroke::new(1.8, t.corte), false, "Para corregir");
    }
    let escala = format!("Vertical ×{}", crate::estilo::corto((ez / ex * 10.0).round() / 10.0));
    g.text(lugar, Align2::LEFT_CENTER, escala, letra(11.0), t.texto_2);

    if let Elegido::Tubo(i) = elegido
        && !red.clase.a_presion()
        && let Some(n) = perfil.tubos.iter().position(|q| *q == i)
    {
        let puntas = [perfil.camaras[n], perfil.camaras[n + 1]].map(x);
        let u = &red.tubos[i];
        let alturas =
            [u.cotas[0], f64::midpoint(u.cotas[0], u.cotas[1]), u.cotas[1]].map(|z| [y(z), y(z + u.medida.interior)]);
        if let Some(r) = numeros(ui, t, area, red, i, puntas, alturas) {
            return Some(Evento::Cambiar(Box::new(r)));
        }
    } else if !red.clase.a_presion() {
        let nota = "Tocá un tubo para cambiar sus cotas";
        g.text(
            pos2(r.right() - 26.0, lugar.y),
            Align2::RIGHT_CENTER,
            nota,
            letra(11.0),
            t.texto_3,
        );
    }

    let raton = resp.hover_pos().filter(|m| area.x_range().contains(m.x))?;
    let s = f64::from(raton.x - area.left()) / ex;
    let n = perfil.camaras.partition_point(|c| *c <= s).clamp(1, perfil.tubos.len()) - 1;
    let i = perfil.tubos[n];
    let u = &red.tubos[i];
    if raton.y < area.bottom() {
        let fondo = u.cotas[0] - red.pendiente(i) * (s - perfil.camaras[n]);
        g.vline(x(s), area.y_range(), Stroke::new(1.0, t.texto_3));
        let mut texto = format!("{} m · Fondo {}", num(s, 2), num(fondo, 2));
        let cerca = (perfil.terreno.iter().flatten()).min_by(|a, b| (a[0] - s).abs().total_cmp(&(b[0] - s).abs()));
        if let Some(q) = cerca.filter(|q| (q[0] - s).abs() < 1.0) {
            let tapada = q[2] - fondo - u.medida.interior - u.medida.espesor;
            texto += &format!(" · Terreno {} · Tapada {} m", num(q[2], 2), num(tapada, 2));
        }
        let gal = g.layout_no_wrap(texto, media(12.0), t.texto);
        let ancho = gal.size() + vec2(14.0, 8.0);
        let caja = Rect::from_min_size(pos2((x(s) + 10.0).min(area.right() - ancho.x), area.top() + 2.0), ancho);
        g.rect(caja, 5.0, t.panel, Stroke::new(1.0, t.borde_fuerte), StrokeKind::Inside);
        g.galley(caja.min + vec2(7.0, 4.0), gal, t.texto);
    }
    resp.clicked().then(|| {
        let cerca = camaras
            .iter()
            .zip(&perfil.camaras)
            .find(|(_, s)| (x(**s) - raton.x).abs() < 9.0);
        Evento::Elegir(cerca.map_or(Elegido::Tubo(i), |(c, _)| Elegido::Camara(*c)))
    })
}

/// De dónde sale, cuánto baja y a dónde llega el tubo elegido. `alturas` son su fondo y su lomo en cada campo.
fn numeros(
    ui: &mut Ui,
    t: &Tema,
    area: Rect,
    red: &Red,
    i: usize,
    [a, b]: [f32; 2],
    alturas: [[f32; 2]; 3],
) -> Option<Red> {
    const ANCHO: f32 = 88.0;
    let mut r = red.clone();
    let [desde, hasta] = [r.tubos[i].desde, r.tubos[i].hasta].map(|c| r.camaras[c].nombre.clone());
    let lugares = repartir(
        &[a + ANCHO / 2.0 + 10.0, f32::midpoint(a, b), b - ANCHO / 2.0 - 10.0],
        ANCHO,
        [area.left() + 2.0, area.right() - 2.0],
    );
    // Los tres del mismo lado del tubo: abajo, o arriba si alguno no entra.
    let abajo = alturas.iter().all(|[fondo, _]| fondo + 10.0 + ALTO < area.bottom());
    let caja = |n: usize| {
        let [fondo, lomo] = alturas[n];
        if abajo {
            debajo_de(pos2(lugares[n], fondo + 10.0), ANCHO)
        } else {
            encima_de(pos2(lugares[n], lomo - 10.0), ANCHO)
        }
    };
    let cota = f64::MIN..=f64::MAX;
    let mut cambio = false;
    let nombre = format!("Sale de {desde}");
    let campo = Medida::metros(&nombre, cota.clone(), 0.01);
    cambio |= campo.poner(ui, t, ("sale", i), caja(0), &mut r.tubos[i].cotas[0]);
    let mut pendiente = r.pendiente(i) * 100.0;
    let campo = Medida::por_ciento("Pendiente", cota.clone(), 2);
    if campo.poner(ui, t, ("pendiente del tubo", i), caja(1), &mut pendiente) {
        redes::poner_pendiente(&mut r, i, pendiente);
        cambio = true;
    }
    let nombre = format!("Llega a {hasta}");
    let campo = Medida::metros(&nombre, cota, 0.01);
    cambio |= campo.poner(ui, t, ("llega", i), caja(2), &mut r.tubos[i].cotas[1]);
    cambio.then_some(r)
}

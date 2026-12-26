// SPDX-License-Identifier: GPL-3.0-or-later
//! La sección tipo de un camino dibujada con sus medidas, que se editan ahí mismo.
//!
//! Es un esquema: el terreno se inventa inclinado para que se vean a la vez un lado en corte y otro en relleno.

use eframe::egui::{
    Align2, Color32, Id, Mesh, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, epaint::PathStroke, pos2,
};

use anahi_formato::slm::{Parte, SeccionTipo};

use crate::estilo::{Tema, letra, media};
use crate::medidas::{ALTO, Medida, adentro, debajo_de, repartir};
use crate::planta::mezcla;

const ANCHO: f32 = 74.0;

/// Los dos lados miden lo mismo pero se quieren editar por separado.
pub fn separados() -> Id {
    Id::unique("lados de la sección tipo por separado")
}

/// Del eje hacia afuera, dónde termina cada parte y a qué altura. En relleno no van las que son solo de corte.
fn recorrido(partes: &[Parte], en_corte: bool) -> Vec<(usize, [f64; 2])> {
    let (mut x, mut z) = (0.0, 0.0);
    (partes.iter().enumerate())
        .filter(|(_, p)| en_corte || !p.solo_corte)
        .map(|(i, p)| {
            x += p.ancho;
            z += p.ancho * p.pendiente;
            (i, [x, z])
        })
        .collect()
}

/// Hasta dónde llega un talud que sale a `h` del terreno, si el terreno sube `m` por metro para ese lado.
/// Uno tan tendido que no lo encuentra se corta en `tope`.
fn pie(h: f64, talud: f64, m: f64, tope: f64) -> f64 {
    let acerca = 1.0 / talud.max(0.01) - m;
    if acerca > 0.0 { (h / acerca).min(tope) } else { tope }
}

pub fn colores_de_capas(t: &Tema) -> [Color32; 3] {
    [t.texto_2, mezcla(t.panel, t.texto_3, 0.65), t.terreno_bajo]
}

/// Devuelve la sección tipo si se cambió algo.
pub fn mostrar(ui: &mut Ui, t: &Tema, s: &SeccionTipo) -> Option<SeccionTipo> {
    let (r, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    let g = ui.painter_at(r);
    let y = r.top() + 12.0;
    let nota = "Esquema: a la derecha en corte, a la izquierda en relleno.";
    g.text(
        pos2(r.left() + 14.0, y),
        Align2::LEFT_CENTER,
        nota,
        letra(11.0),
        t.texto_3,
    );
    let zona = Rect::from_min_max(
        pos2(r.left() + 14.0, r.top() + 24.0 + ALTO + 14.0),
        pos2(r.right() - 14.0, r.bottom() - ALTO - 14.0),
    );
    if zona.width() < 300.0 || zona.height() < 50.0 {
        let texto = "Agrandá este panel para ver la sección tipo.";
        g.text(r.center(), Align2::CENTER_CENTER, texto, letra(13.0), t.texto_2);
        return None;
    }
    let mut s = s.clone();
    let iguales = s.izquierda == s.derecha && !ui.data(|d| d.get_temp(separados())).unwrap_or(false);
    let (der, izq) = (recorrido(&s.derecha, true), recorrido(&s.izquierda, false));
    let borde = |v: &[(usize, [f64; 2])]| v.last().map_or([0.0; 2], |q| q.1);
    let ([xd, zd], [xi, zi]) = (borde(&der), borde(&izq));
    let ancho = (xd + xi).max(1.0);
    let h = (ancho * 0.06).clamp(0.3, 3.0);
    let m = (zd - zi + 2.0 * h) / ancho;
    let terreno = |x: f64| zi - h + m * (x + xi);
    let (corte, relleno) = (
        pie(h, s.talud_corte, m, ancho * 0.5),
        pie(h, s.talud_relleno, m, ancho * 0.5),
    );
    let (x0, x1) = (-xi - relleno - ancho * 0.08, xd + corte + ancho * 0.08);
    let grueso: f64 = s.capas.iter().map(|c| c.espesor).sum();
    let bajos = [terreno(x0), zd, zi - relleno / s.talud_relleno.max(0.01), -grueso];
    let altos = [terreno(x1), 0.0, zd + corte / s.talud_corte.max(0.01)];
    let (z0, z1) = (
        bajos.into_iter().fold(f64::MAX, f64::min),
        altos.into_iter().fold(f64::MIN, f64::max),
    );
    // Sin exagerar la vertical: así los taludes se ven como son.
    let k = (f64::from(zona.width()) / (x1 - x0)).min(f64::from(zona.height()) / (z1 - z0).max(0.1));
    let (mx, mz) = (f64::midpoint(x0, x1), f64::midpoint(z0, z1));
    let en = |x: f64, z: f64| {
        pos2(
            zona.center().x + ((x - mx) * k) as f32,
            zona.center().y - ((z - mz) * k) as f32,
        )
    };

    let lados = [(1.0, &der, &s.derecha), (-1.0, &izq, &s.izquierda)];
    for (lado, c, talud, sube) in [
        (1.0, [xd, zd], s.talud_corte, 1.0),
        (-1.0, [xi, zi], s.talud_relleno, -1.0),
    ] {
        let largo = if lado > 0.0 { corte } else { relleno };
        let punta = [c[0] + largo, c[1] + sube * largo / talud.max(0.01)];
        // Entre el terreno y lo construido, por tramos: ni el corte ni el relleno son convexos.
        let mut linea = vec![[0.0, 0.0]];
        linea.extend((if lado > 0.0 { &der } else { &izq }).iter().map(|q| q.1));
        linea.push(punta);
        for w in linea.windows(2) {
            entre(&g, t, w, lado, &terreno, &en);
        }
    }
    let colores = colores_de_capas(t);
    for (lado, v, partes) in &lados {
        let mut antes = [0.0, 0.0];
        for (i, q) in v.iter() {
            if partes[*i].paquete {
                let mut alto = 0.0;
                for (n, c) in s.capas.iter().enumerate() {
                    let caja = [
                        (antes, alto),
                        (*q, alto),
                        (*q, alto + c.espesor),
                        (antes, alto + c.espesor),
                    ];
                    let caja = caja.map(|(p, d)| en(lado * p[0], p[1] - d)).to_vec();
                    g.add(Shape::convex_polygon(caja, colores[n % colores.len()], Stroke::NONE));
                    alto += c.espesor;
                }
            }
            antes = *q;
        }
    }
    g.extend(Shape::dashed_line(
        &[en(x0, terreno(x0)), en(x1, terreno(x1))],
        Stroke::new(1.4, t.texto_2),
        7.0,
        3.0,
    ));
    let mut linea = vec![en(-xi - relleno, zi - relleno / s.talud_relleno.max(0.01))];
    linea.extend(izq.iter().rev().map(|(_, q)| en(-q[0], q[1])));
    linea.push(en(0.0, 0.0));
    linea.extend(der.iter().map(|(_, q)| en(q[0], q[1])));
    linea.push(en(xd + corte, zd + corte / s.talud_corte.max(0.01)));
    g.add(Shape::line(linea, PathStroke::new(2.2, t.acento)));
    let eje = en(0.0, 0.0);
    let arriba = zona.top() - 6.0;
    g.extend(Shape::dashed_line(
        &[pos2(eje.x, arriba), pos2(eje.x, zona.bottom())],
        Stroke::new(1.0, t.acento),
        8.0,
        3.0,
    ));
    g.text(
        pos2(eje.x, arriba - 8.0),
        Align2::CENTER_CENTER,
        "Eje",
        media(11.0),
        t.acento_texto,
    );

    let mut cambio = false;
    let abajo = r.bottom() - ALTO - 6.0;
    // Los anchos arriba, con su cota; las pendientes abajo.
    let derecha = [eje.x + 20.0, r.right() - 10.0];
    let izquierda = [r.left() + 10.0, eje.x - 20.0];
    for (lado, v) in [(1.0, &der), (-1.0, &izq)] {
        if lado < 0.0 && iguales {
            continue;
        }
        let partes = if lado > 0.0 { &mut s.derecha } else { &mut s.izquierda };
        let mut x = vec![eje.x];
        x.extend(v.iter().map(|(_, q)| en(lado * q[0], 0.0).x));
        g.hline(
            eje.x.min(x[x.len() - 1])..=eje.x.max(x[x.len() - 1]),
            arriba,
            Stroke::new(1.0, t.texto_3),
        );
        for x in &x {
            g.vline(*x, arriba - 4.0..=arriba + 4.0, Stroke::new(1.0, t.texto_3));
        }
        // De izquierda a derecha, que es como se reparten.
        let mut orden: Vec<(usize, f32)> = (v.iter().zip(x.windows(2)))
            .map(|((i, _), w)| (*i, f32::midpoint(w[0], w[1])))
            .collect();
        if lado < 0.0 {
            orden.reverse();
        }
        let lugares: Vec<f32> = orden.iter().map(|q| q.1).collect();
        let topes = if lado > 0.0 { derecha } else { izquierda };
        for ((i, suyo), x) in orden.iter().zip(repartir(&lugares, ANCHO, topes)) {
            let p = &mut partes[*i];
            let caja = debajo_de(pos2(x, r.top() + 22.0), ANCHO);
            guia(&g, t, pos2(x, caja.bottom()), pos2(*suyo, arriba));
            let nombre = p.nombre.clone();
            let id = ("sección tipo", lado as i8, *i);
            cambio |= Medida::metros(&nombre, 0.0..=200.0, 0.05).poner(ui, t, (id, "ancho"), caja, &mut p.ancho);
            let mut por_ciento = p.pendiente * 100.0;
            let caja = debajo_de(pos2(x, abajo), ANCHO);
            let campo = Medida::por_ciento("Pendiente", -500.0..=500.0, 1);
            if campo.poner(ui, t, (id, "pendiente"), caja, &mut por_ciento) {
                p.pendiente = por_ciento / 100.0;
                cambio = true;
            }
        }
    }
    if iguales && cambio {
        s.izquierda.clone_from(&s.derecha);
    }
    // Las capas, a la izquierda. Con los lados distintos ahí van las pendientes, y se editan en Propiedades.
    if iguales {
        let n = s.capas.len();
        let lugares: Vec<f32> = (0..n).map(|i| eje.x - 60.0 - 84.0 * (n - 1 - i) as f32).collect();
        for ((i, c), x) in s.capas.iter_mut().enumerate().zip(repartir(&lugares, ANCHO, izquierda)) {
            let nombre = c.nombre.clone();
            let campo = Medida {
                color: Some(colores[i % colores.len()]),
                ..Medida::metros(&nombre, 0.0..=5.0, 0.01)
            };
            let caja = debajo_de(pos2(x, abajo), ANCHO);
            cambio |= campo.poner(ui, t, ("capa de la sección tipo", i), caja, &mut c.espesor);
        }
    }
    let entre_filas = Rect::from_min_max(pos2(r.left() + 8.0, zona.top()), pos2(r.right() - 8.0, abajo - 4.0));
    let q = en(xd, zd);
    let caja = adentro(debajo_de(pos2(q.x + 90.0, q.y - 14.0), 92.0), entre_filas);
    cambio |= Medida::talud("Talud de corte").poner(ui, t, "talud de corte", caja, &mut s.talud_corte);
    let q = en(-xi, zi);
    let caja = adentro(debajo_de(pos2(q.x - 84.0, q.y - ALTO - 16.0), 98.0), entre_filas);
    cambio |= Medida::talud("Talud de relleno").poner(ui, t, "talud de relleno", caja, &mut s.talud_relleno);
    cambio.then_some(s)
}

/// Une un campo corrido con lo que mide.
fn guia(g: &Painter, t: &Tema, a: Pos2, b: Pos2) {
    if (a.x - b.x).abs() > 3.0 {
        g.line_segment([a, b], Stroke::new(0.8, t.borde_fuerte));
    }
}

/// Pinta un tramo entre el terreno y lo construido, con el color de lo que falta sacar o poner.
fn entre(
    g: &Painter,
    t: &Tema,
    w: &[[f64; 2]],
    lado: f64,
    terreno: &impl Fn(f64) -> f64,
    en: &impl Fn(f64, f64) -> Pos2,
) {
    const N: u32 = 24;
    let punto = |i: u32| {
        let f = f64::from(i) / f64::from(N);
        let x = lado * (w[0][0] + f * (w[1][0] - w[0][0]));
        (x, terreno(x), w[0][1] + f * (w[1][1] - w[0][1]))
    };
    // En una sola malla: polígonos sueltos dejan rayitas entre uno y otro.
    let mut malla = Mesh::default();
    for i in 0..N {
        let (a, b) = (punto(i), punto(i + 1));
        let dz = a.2 - a.1 + b.2 - b.1;
        let color = mezcla(t.panel, if dz < 0.0 { t.corte } else { t.relleno }, 0.30);
        let k = malla.vertices.len() as u32;
        for (x, terreno, fin) in [a, b] {
            malla.colored_vertex(en(x, terreno), color);
            malla.colored_vertex(en(x, fin), color);
        }
        malla.add_triangle(k, k + 1, k + 2);
        malla.add_triangle(k + 1, k + 2, k + 3);
    }
    g.add(Shape::mesh(malla));
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn parte(ancho: f64, pendiente: f64, solo_corte: bool) -> Parte {
        Parte {
            nombre: String::new(),
            ancho,
            pendiente,
            paquete: false,
            solo_corte,
            gira: false,
        }
    }

    #[test]
    fn la_cuneta_va_solo_en_corte() {
        // Calzada 3,5 m al 2 %, banquina 1 m al 4 % y cuneta 0,8 m al 50 %: 0,07, 0,11 y 0,51 bajo el eje.
        let v = [
            parte(3.5, -0.02, false),
            parte(1.0, -0.04, false),
            parte(0.8, -0.5, true),
        ];
        let cerca = |v: &[(usize, [f64; 2])], bien: &[[f64; 2]]| {
            assert_eq!(v.len(), bien.len());
            for ((_, a), b) in v.iter().zip(bien) {
                assert!((a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9, "{a:?} {b:?}");
            }
        };
        cerca(&recorrido(&v, true), &[[3.5, -0.07], [4.5, -0.11], [5.3, -0.51]]);
        cerca(&recorrido(&v, false), &[[3.5, -0.07], [4.5, -0.11]]);
    }

    #[test]
    fn el_talud_llega_al_terreno() {
        // A 1 m del terreno que sube 0,25 por metro, un talud 2:1 se le acerca 0,25 por metro: 4 m.
        assert!((pie(1.0, 2.0, 0.25, 50.0) - 4.0).abs() < 1e-9);
        // Uno 5:1 sube menos que el terreno y no lo encuentra nunca.
        assert_eq!(pie(1.0, 5.0, 0.25, 50.0), 50.0);
    }
}

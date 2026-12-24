// SPDX-License-Identifier: GPL-3.0-or-later
//! El terreno coloreado por cota, pendiente u orientación, con su leyenda.

use anahi_geom::{Punto, inclinacion};
use anahi_proyecto::Proyecto;
use eframe::egui::{Align2, Color32, Mesh, Painter, Pos2, Rect, Shape, pos2, vec2};

use crate::estilo::{Tema, letra, num};
use crate::planta::mezcla;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    Ninguno,
    Cota,
    Pendiente,
    Orientacion,
}

impl Color {
    pub const TODOS: [(Self, &'static str); 4] = [
        (Self::Ninguno, "Sin color"),
        (Self::Cota, "Cota"),
        (Self::Pendiente, "Pendiente"),
        (Self::Orientacion, "Orientación"),
    ];
}

const fn c(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// De bajo a alto.
const COTAS: [Color32; 6] = [
    c(0x3E7C74),
    c(0x86AB87),
    c(0xD0CB9A),
    c(0xDDB177),
    c(0xBE7D4F),
    c(0x86492F),
];
/// Hasta qué pendiente llega cada clase, en tanto por uno.
const CORTES: [f64; 5] = [0.02, 0.05, 0.10, 0.20, 0.40];
const PENDIENTES: [Color32; 6] = [
    c(0xF3EBDD),
    c(0xEFD2AE),
    c(0xE6AC7D),
    c(0xD5804F),
    c(0xB0512D),
    c(0x6E2A17),
];
const NOMBRES_PENDIENTE: [&str; 6] = [
    "Hasta 2 %",
    "2 a 5 %",
    "5 a 10 %",
    "10 a 20 %",
    "20 a 40 %",
    "Más de 40 %",
];
/// Los opuestos se distinguen y los vecinos se parecen, como en un círculo. El último es lo horizontal.
const ORIENTACIONES: [(Color32, &str); 9] = [
    (c(0x3F6FA8), "Norte"),
    (c(0x5FA3A6), "Noreste"),
    (c(0x8DBB6E), "Este"),
    (c(0xD6C95A), "Sureste"),
    (c(0xE8A344), "Sur"),
    (c(0xD66A43), "Suroeste"),
    (c(0xB5517A), "Oeste"),
    (c(0x7B5AA0), "Noroeste"),
    (c(0xD8D2CC), "Horizontal"),
];

/// Clase de una pendiente, o de una orientación.
fn clase(que: Color, v: [Punto; 3]) -> Option<usize> {
    let i = inclinacion(v)?;
    Some(if que == Color::Pendiente {
        // El ruido de la cuenta no cambia de clase a un plano que está justo en el límite.
        CORTES
            .iter()
            .position(|c| i.pendiente <= c + 1e-9)
            .unwrap_or(CORTES.len())
    } else {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // de 0 a 8
        i.orientacion.map_or(8, |a| ((a + 22.5) / 45.0) as usize % 8)
    })
}

fn color_cota(z: f64, [a, b]: [f64; 2]) -> Color32 {
    let k = ((z - a) / (b - a).max(1e-6)).clamp(0.0, 1.0) * (COTAS.len() - 1) as f64;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // recién recortado
    let i = (k as usize).min(COTAS.len() - 2);
    mezcla(COTAS[i], COTAS[i + 1], (k - i as f64) as f32)
}

/// Hacia el fondo, para que las cotas y las curvas se lean encima.
fn apagar(t: &Tema, c: Color32) -> Color32 {
    mezcla(c, t.panel, if t.oscuro { 0.5 } else { 0.35 })
}

pub fn pintar(g: &Painter, r: Rect, t: &Tema, p: &Proyecto, que: Color, xy: &impl Fn([f64; 2]) -> Pos2) {
    let mut m = Mesh::default();
    let cotas = [p.cota_min, p.cota_max];
    let tin = p.a_dibujar();
    for cara in &tin.caras {
        let v = cara.map(|i| tin.vertices[i]);
        let q = v.map(|v| xy([v.x, v.y]));
        if !Rect::from_points(&q).intersects(r) {
            continue;
        }
        let colores = match que {
            Color::Cota => v.map(|v| color_cota(v.z, cotas)),
            _ => match clase(que, v) {
                Some(k) if que == Color::Pendiente => [PENDIENTES[k]; 3],
                Some(k) => [ORIENTACIONES[k].0; 3],
                None => continue,
            },
        };
        let n = m.vertices.len() as u32;
        for (q, c) in q.into_iter().zip(colores) {
            m.colored_vertex(q, apagar(t, c));
        }
        m.add_triangle(n, n + 1, n + 2);
    }
    g.add(Shape::mesh(m));
}

/// Cada clase con su color y la parte del terreno que ocupa, si se la puede medir.
pub fn clases(p: &Proyecto, que: Color) -> Vec<(Color32, String, Option<f64>)> {
    if que == Color::Cota {
        let n = COTAS.len() - 1;
        let paso = (p.cota_max - p.cota_min) / n as f64;
        return (0..=n)
            .rev()
            .map(|k| (COTAS[k], format!("{} m", num(p.cota_min + paso * k as f64, 2)), None))
            .collect();
    }
    let mut areas = [0.0; 9];
    let tin = p.a_dibujar();
    for cara in &tin.caras {
        let [a, b, c] = cara.map(|i| tin.vertices[i]);
        if let Some(k) = clase(que, [a, b, c]) {
            areas[k] += ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)).abs() / 2.0;
        }
    }
    let total: f64 = areas.iter().sum::<f64>().max(1e-9);
    let nombres: Vec<(Color32, &str)> = if que == Color::Pendiente {
        PENDIENTES.into_iter().zip(NOMBRES_PENDIENTE).collect()
    } else {
        ORIENTACIONES.to_vec()
    };
    (nombres.into_iter().zip(areas))
        .map(|((c, n), a)| (c, n.to_owned(), Some(a / total)))
        .collect()
}

/// Arriba de las coordenadas del borde, a la izquierda.
pub fn leyenda(g: &Painter, r: Rect, t: &Tema, clases: &[(Color32, String, Option<f64>)]) {
    let alto = 17.0;
    let con_parte = clases.iter().any(|(_, _, a)| a.is_some());
    let tamano = vec2(if con_parte { 168.0 } else { 112.0 }, clases.len() as f32 * alto + 16.0);
    let caja = Rect::from_min_size(pos2(r.left() + 64.0, r.bottom() - 28.0 - tamano.y), tamano);
    crate::planta::marco(g, t, caja);
    for (k, (color, nombre, parte)) in clases.iter().enumerate() {
        let y = caja.top() + 8.0 + alto * (k as f32 + 0.5);
        let muestra = Rect::from_center_size(pos2(caja.left() + 18.0, y), vec2(14.0, 11.0));
        g.rect_filled(muestra, 2.0, apagar(t, *color));
        let x = caja.left() + 32.0;
        g.text(pos2(x, y), Align2::LEFT_CENTER, nombre, letra(11.0), t.texto);
        if let Some(a) = parte {
            let texto = format!("{} %", num(a * 100.0, 1));
            g.text(
                pos2(caja.right() - 10.0, y),
                Align2::RIGHT_CENTER,
                texto,
                letra(11.0),
                t.texto_2,
            );
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn cada_direccion_a_su_clase() {
        // Un plano que baja hacia cada acimut.
        for (k, (_, nombre)) in ORIENTACIONES[..8].iter().enumerate() {
            let (e, n) = (k as f64 * 45.0).to_radians().sin_cos();
            let v = [[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]].map(|[x, y]| Punto {
                x,
                y,
                z: -0.05 * (x * e + y * n),
            });
            assert_eq!(clase(Color::Orientacion, v), Some(k), "{nombre}");
            assert_eq!(clase(Color::Pendiente, v), Some(1), "{nombre}");
        }
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later
//! Recorridos del agua y cuenca que se marcaron en la planta. No se guardan: salen del terreno.

use anahi_geom::{Agua, Cuenca, Fin, Recorrido};
use anahi_proyecto::Proyecto;
use eframe::egui::{Color32, Mesh, Painter, Pos2, RichText, Shape, Stroke, Ui};

use crate::controles::dato;
use crate::estilo::{Tema, num};
use crate::trazo::Que;

#[derive(Default)]
pub struct Marcado {
    /// Versión del terreno con que se calculó.
    version: u64,
    gotas: Vec<Recorrido>,
    cuenca: Option<Cuenca>,
}

fn largo(v: &[anahi_geom::Punto]) -> f64 {
    v.windows(2).map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y)).sum()
}

impl Marcado {
    /// Si el terreno cambió, lo marcado ya no vale.
    pub fn revisar(&mut self, p: &Proyecto) {
        if self.version != p.version {
            *self = Self {
                version: p.version,
                ..Self::default()
            };
        }
    }

    pub fn marcar(&mut self, p: &Proyecto, que: Que, lugar: [f64; 2], radio: f64) -> Result<(), String> {
        let a = Agua::nueva(&p.tin);
        if que == Que::Gota {
            self.gotas.extend(a.gota(lugar));
        } else {
            let c = a.cuenca(lugar, radio).ok_or(
                "Desde ahí el agua sale del terreno sin juntarse en ningún cauce. Tocá más cerca de una vaguada.",
            )?;
            self.cuenca = Some(c);
        }
        Ok(())
    }

    pub fn dibujar(&self, g: &Painter, t: &Tema, xy: &impl Fn([f64; 2]) -> Pos2) {
        let agua = t.relleno;
        if let Some(c) = &self.cuenca {
            let mut m = Mesh::default();
            let [r, v, a, _] = agua.to_array();
            let fondo = Color32::from_rgba_unmultiplied(r, v, a, 60);
            for q in &c.triangulos {
                let n = m.vertices.len() as u32;
                for p in q {
                    m.colored_vertex(xy(*p), fondo);
                }
                m.add_triangle(n, n + 1, n + 2);
            }
            g.add(Shape::mesh(m));
            let cauce = c.cauce.iter().map(|p| xy([p.x, p.y])).collect();
            g.add(Shape::line(cauce, Stroke::new(2.4, agua)));
            g.circle(xy([c.salida.x, c.salida.y]), 6.0, t.panel, Stroke::new(2.4, agua));
        }
        for r in &self.gotas {
            let v: Vec<Pos2> = r.puntos.iter().map(|p| xy([p.x, p.y])).collect();
            if let (Some(a), Some(b)) = (v.first(), v.last()) {
                g.circle_filled(*a, 3.5, agua);
                g.circle_stroke(*b, 5.0, Stroke::new(1.8, agua));
            }
            g.add(Shape::line(v, Stroke::new(2.0, agua)));
        }
    }

    /// Lo que se midió, y si se pidió borrarlo.
    pub fn mostrar(&mut self, ui: &mut Ui, t: &Tema) {
        if let Some(r) = self.gotas.last() {
            let fin = match r.fin {
                Fin::Borde => "Sale del terreno",
                Fin::Pozo => "Queda en un bajo",
                Fin::Llano => "Llega a una parte llana",
            };
            dato(ui, t, "El agua", fin);
            dato(ui, t, "Recorre", &format!("{} m", num(largo(&r.puntos), 1)));
            if let [a, .., b] = &r.puntos[..] {
                dato(ui, t, "Baja", &format!("{} m", num(a.z - b.z, 2)));
            }
        }
        if let Some(c) = &self.cuenca {
            let (l, h) = (largo(&c.cauce), c.cauce.first().map_or(0.0, |p| p.z - c.salida.z));
            dato(ui, t, "Área cuenca", &format!("{} m²", num(c.area, 0)));
            dato(ui, t, "Más largo", &format!("{} m", num(l, 1)));
            dato(ui, t, "Desnivel", &format!("{} m", num(h, 2)));
            if l > 0.0 {
                dato(ui, t, "Pend. media", &format!("{} %", num(100.0 * h / l, 2)));
            }
        }
        if self.gotas.is_empty() && self.cuenca.is_none() {
            return;
        }
        if ui.button("Borrar lo marcado").clicked() {
            (self.gotas, self.cuenca) = Default::default();
        }
        let nota = "Es por dónde va el agua según la forma del terreno. No calcula caudales ni lo que se infiltra.";
        ui.label(RichText::new(nota).color(t.texto_3));
    }
}

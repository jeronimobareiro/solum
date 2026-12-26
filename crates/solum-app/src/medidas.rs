// SPDX-License-Identifier: GPL-3.0-or-later
//! Números que se editan encima de un dibujo, al lado de lo que miden. Son los mismos que están en Propiedades.

use std::ops::RangeInclusive;

use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{Color32, Id, Pos2, Rect, Stroke, Ui, UiBuilder, epaint::TextShape, pos2, vec2};

use crate::estilo::{Tema, letra, num};
use crate::ventana::numero;

/// Alto del campo con su nombre arriba.
pub const ALTO: f32 = 41.0;
const NOMBRE: f32 = 15.0;
/// Entre dos campos vecinos.
pub const AIRE: f32 = 6.0;

pub struct Medida<'a> {
    pub nombre: &'a str,
    pub unidad: &'static str,
    pub rango: RangeInclusive<f64>,
    pub paso: f64,
    pub decimales: usize,
    /// Color con que está pintado en el dibujo, si hace falta para reconocerlo.
    pub color: Option<Color32>,
}

impl<'a> Medida<'a> {
    pub fn metros(nombre: &'a str, rango: RangeInclusive<f64>, paso: f64) -> Self {
        Self {
            nombre,
            unidad: " m",
            rango,
            paso,
            decimales: 2,
            color: None,
        }
    }

    pub fn talud(nombre: &'a str) -> Self {
        Self {
            unidad: " : 1",
            ..Self::metros(nombre, 0.05..=20.0, 0.05)
        }
    }

    pub fn por_ciento(nombre: &'a str, rango: RangeInclusive<f64>, decimales: usize) -> Self {
        Self {
            unidad: " %",
            decimales,
            ..Self::metros(nombre, rango, 0.05)
        }
    }

    /// Lo pone en `r` y dice si cambió.
    ///
    /// La identidad sale de `id` y no del orden: si aparece o se va otro campo, el que se está escribiendo no
    /// pierde lo que lleva. El valor vale recién al terminar de escribir, para que el dibujo no salte con cada tecla.
    pub fn poner(
        self,
        ui: &mut Ui,
        t: &Tema,
        id: impl std::hash::Hash + std::fmt::Debug,
        r: Rect,
        v: &mut f64,
    ) -> bool {
        let chapa = if self.color.is_some() { 12.0 } else { 0.0 };
        let mut texto = LayoutJob::simple_singleline(self.nombre.to_owned(), letra(11.0), t.texto_2);
        texto.wrap = TextWrapping::truncate_at_width(r.width() + 10.0 - chapa);
        let texto = ui.painter().layout_job(texto);
        let ancho = texto.size().x + chapa;
        let lugar = pos2(r.center().x - ancho / 2.0, r.top() + (NOMBRE - texto.size().y) / 2.0);
        let g = ui.painter();
        g.rect_filled(
            Rect::from_min_size(lugar, vec2(ancho, texto.size().y)).expand2(vec2(2.0, 0.0)),
            2.0,
            t.panel,
        );
        if let Some(c) = self.color {
            let caja = Rect::from_min_size(pos2(lugar.x, lugar.y + texto.size().y / 2.0 - 4.0), vec2(8.0, 8.0));
            g.rect_filled(caja, 1.0, c);
        }
        g.add(TextShape::new(lugar + vec2(chapa, 0.0), texto, t.texto_2));
        let caja = Rect::from_min_max(pos2(r.left(), r.top() + NOMBRE), r.max);
        let decimales = self.decimales;
        let base = UiBuilder::new().scope_id(Id::unique(("medida", id))).max_rect(caja);
        ui.scope_builder(base, |ui| {
            let w = &mut ui.visuals_mut().widgets;
            (w.inactive.bg_stroke, w.hovered.bg_stroke) = (Stroke::new(1.0, t.acento), Stroke::new(1.6, t.acento));
            ui.spacing_mut().button_padding = vec2(4.0, 3.0);
            ui.spacing_mut().interact_size = caja.size();
            let campo = numero(v, self.paso)
                .range(self.rango)
                .suffix(self.unidad)
                .update_while_editing(false)
                .custom_formatter(move |n, _| num(n, decimales));
            ui.put(caja, campo)
                .on_hover_text("Arrastrá para cambiarlo, o tocalo y escribí")
                .changed()
        })
        .inner
    }
}

/// Lugar de un campo, por el medio de su borde de arriba.
pub fn debajo_de(q: Pos2, ancho: f32) -> Rect {
    Rect::from_min_size(q - vec2(ancho / 2.0, 0.0), vec2(ancho, ALTO))
}

/// Lugar de un campo, por el medio de su borde de abajo.
pub fn encima_de(q: Pos2, ancho: f32) -> Rect {
    debajo_de(q - vec2(0.0, ALTO), ancho)
}

/// Lo corre lo justo para que quede adentro.
pub fn adentro(r: Rect, de: Rect) -> Rect {
    let falta = |a0: f32, a1: f32, b0: f32, b1: f32| (b0 - a0).max(0.0) + (b1 - a1).min(0.0);
    r.translate(vec2(
        falta(r.left(), r.right(), de.left(), de.right()),
        falta(r.top(), r.bottom(), de.top(), de.bottom()),
    ))
}

/// Un lugar que no pise a los `ocupado`: el pedido, o corrido para un costado. Nada, si no hay.
pub fn libre(r: Rect, ocupado: &[Rect], de: Rect) -> Option<Rect> {
    let paso = r.width() + AIRE;
    [0.0, 1.0, -1.0, 2.0, -2.0]
        .into_iter()
        .map(|k| adentro(r.translate(vec2(k * paso, 0.0)), de))
        .find(|r| !ocupado.iter().any(|o| o.intersects(*r)))
}

/// Centros para campos de ese ancho, cada uno lo más cerca posible de su lugar, en orden y sin pisarse.
///
/// Si no entran todos entre los topes, se van del segundo: nunca se enciman.
pub fn repartir(lugares: &[f32], ancho: f32, [desde, hasta]: [f32; 2]) -> Vec<f32> {
    let cada = ancho + AIRE;
    let mut v: Vec<f32> = Vec::with_capacity(lugares.len());
    for x in lugares {
        let minimo = v.last().map_or(desde + ancho / 2.0, |a| a + cada);
        v.push(x.max(minimo));
    }
    let mut tope = hasta - ancho / 2.0;
    for x in v.iter_mut().rev() {
        *x = x.min(tope);
        tope = *x - cada;
    }
    if v.first().is_some_and(|x| *x < desde + ancho / 2.0) {
        return (0..v.len()).map(|i| desde + ancho / 2.0 + cada * i as f32).collect();
    }
    v
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn los_campos_no_se_pisan_ni_se_van() {
        // De 70 de ancho y 6 de aire: el segundo cae a 20 del primero y pasa a 76.
        assert_eq!(
            repartir(&[100.0, 120.0, 300.0], 70.0, [0.0, 500.0]),
            [100.0, 176.0, 300.0]
        );
        // Contra el tope derecho se empujan para el otro lado: 465, 389 y 313.
        assert_eq!(
            repartir(&[450.0, 460.0, 470.0], 70.0, [0.0, 500.0]),
            [313.0, 389.0, 465.0]
        );
        // Contra el izquierdo.
        assert_eq!(repartir(&[0.0, 10.0], 70.0, [0.0, 500.0]), [35.0, 111.0]);
        // No entran: arrancan del borde y siguen en fila.
        assert_eq!(repartir(&[50.0, 60.0], 70.0, [0.0, 100.0]), [35.0, 111.0]);
        assert!(repartir(&[], 70.0, [0.0, 100.0]).is_empty());
    }

    #[test]
    fn un_campo_que_se_sale_vuelve_adentro() {
        let de = Rect::from_min_max(pos2(0.0, 0.0), pos2(200.0, 100.0));
        let r = adentro(debajo_de(pos2(190.0, 90.0), 80.0), de);
        assert_eq!((r.right(), r.bottom()), (200.0, 100.0));
        assert_eq!(r.size(), vec2(80.0, ALTO));
        let r = adentro(encima_de(pos2(10.0, 10.0), 80.0), de);
        assert_eq!(r.min, pos2(0.0, 0.0));
    }
}

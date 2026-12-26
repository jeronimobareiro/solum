// SPDX-License-Identifier: GPL-3.0-or-later
//! El corte de una plataforma por el medio, con sus medidas editables encima.

use eframe::egui::{Rect, Ui, vec2};

use anahi_geom::Plataforma;
use anahi_proyecto::{Obra, Proyecto, extremos, rectangulo, vertices_de};

use crate::estilo::Tema;
use crate::medidas::{Medida, debajo_de, encima_de, libre};
use crate::seccion::{self, Puntas};

/// De dónde a dónde se corta: a lo largo de la plataforma, con lugar para los taludes. Y cuánto mide adentro.
fn linea(f: &Plataforma) -> ([[f64; 2]; 2], f64, f64) {
    let (c, largo, u) = if let Some((c, largo, _, giro)) = rectangulo(&f.vertices) {
        (c, largo, [giro.cos(), giro.sin()])
    } else {
        let ([x0, y0], [x1, y1]) = extremos(&f.vertices);
        ([f64::midpoint(x0, x1), f64::midpoint(y0, y1)], x1 - x0, [1.0, 0.0])
    };
    let margen = (largo * 0.4).max(10.0);
    let medio = largo / 2.0 + margen;
    let punta = |s: f64| [c[0] + s * u[0], c[1] + s * u[1]];
    ([punta(-medio), punta(medio)], margen, largo)
}

/// Devuelve las plataformas como quedan, si se cambió algo.
pub fn mostrar(ui: &mut Ui, t: &Tema, p: &Proyecto, k: usize) -> Option<Vec<Obra>> {
    let r = ui.available_rect_before_wrap();
    let (corte, margen, largo) = linea(&p.plataformas.get(k)?.forma);
    let m = p.seccion(corte, false);
    let puntas = Puntas {
        nombres: ["", ""],
        desde: -margen,
    };
    let nombres = ["Terreno natural", "Superficie final"];
    let total = largo + 2.0 * margen;
    let d = seccion::mostrar(ui, t, &m, total, true, nombres, &puntas, (p, &[]))?;
    let mut lista = p.plataformas.clone();
    let f = &mut lista[k].forma;
    let zona = Rect::from_min_max(r.min + vec2(66.0, 28.0), r.max - vec2(26.0, 26.0));
    let cerca = |s: f64| m.iter().min_by(|a, b| (a.d - s).abs().total_cmp(&(b.d - s).abs()));
    let mut ocupado = Vec::new();
    let mut lugar = |r: Rect| {
        let r = libre(r, &ocupado, zona)?;
        ocupado.push(r);
        Some(r)
    };
    let mut cambio = false;
    let medio = cerca(total / 2.0)?;
    let piso = d.en(total / 2.0, medio.fin);
    if !f.por_vertice()
        && let Some(r) = lugar(debajo_de(piso + vec2(0.0, 8.0), 88.0))
    {
        let campo = Medida::metros("Cota", p.cota_min - 50.0..=p.cota_max + 50.0, 0.05);
        cambio |= campo.poner(ui, t, "cota de la plataforma", r, &mut f.cota);
    }
    if let Some((c, mut l, ancho, giro)) = rectangulo(&f.vertices) {
        let arriba = d.en(total / 2.0, medio.fin.max(medio.terreno));
        if let Some(r) = lugar(encima_de(arriba - vec2(0.0, 8.0), 88.0)) {
            let campo = Medida::metros("Largo", 1.0..=5000.0, 0.1);
            if campo.poner(ui, t, "largo de la plataforma", r, &mut l) {
                f.vertices = vertices_de(c, l, ancho, giro);
                cambio = true;
            }
        }
    }
    // Cada talud, en la punta donde aparece. El que no aparece se cambia en Propiedades.
    let mut van = [false; 2];
    for (s, lado) in [(margen, -1.0_f32), (margen + largo, 1.0)] {
        let Some(q) = cerca(s - f64::from(lado) * largo * 0.01) else {
            continue;
        };
        let corte = q.fin < q.terreno;
        if std::mem::replace(&mut van[usize::from(corte)], true) {
            continue;
        }
        let q = d.en(s, q.fin) + vec2(lado * 80.0, 0.0);
        let (nombre, id, v, r) = if corte {
            let r = debajo_de(q + vec2(0.0, 6.0), 96.0);
            (
                "Talud de corte",
                "talud de corte de la plataforma",
                &mut f.talud_corte,
                r,
            )
        } else {
            let r = encima_de(q - vec2(0.0, 6.0), 96.0);
            (
                "Talud de relleno",
                "talud de relleno de la plataforma",
                &mut f.talud_relleno,
                r,
            )
        };
        if let Some(r) = lugar(r) {
            let campo = Medida {
                rango: 0.05..=10.0,
                ..Medida::talud(nombre)
            };
            cambio |= campo.poner(ui, t, id, r, v);
        }
    }
    cambio.then_some(lista)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_corte_va_a_lo_largo_y_deja_lugar_para_los_taludes() {
        // 40 × 26 m girada 90°: 40 m de norte a sur, más el 40 % a cada lado, 16 m.
        let f = Plataforma {
            vertices: vertices_de([100.0, 200.0], 40.0, 26.0, std::f64::consts::FRAC_PI_2),
            cota: 0.0,
            caida: None,
            desniveles: Vec::new(),
            talud_corte: 1.0,
            talud_relleno: 1.5,
            franjas: Vec::new(),
            banqueta_corte: None,
            banqueta_relleno: None,
        };
        let ([a, b], margen, largo) = linea(&f);
        assert!((margen - 16.0).abs() < 1e-9 && (largo - 40.0).abs() < 1e-9);
        for (q, bien) in [(a, [100.0, 164.0]), (b, [100.0, 236.0])] {
            assert!((q[0] - bien[0]).abs() < 1e-9 && (q[1] - bien[1]).abs() < 1e-9, "{q:?}");
        }
    }
}

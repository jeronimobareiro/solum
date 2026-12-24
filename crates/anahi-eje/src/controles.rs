// SPDX-License-Identifier: GPL-3.0-or-later
//! Controles de diseño: compara el eje y la rasante con los límites que se le den. No trae valores de ninguna norma.

use crate::{Clase, Eje, Peralte, Rasante};

/// `None` no se controla. Las pendientes son tangentes y los largos van en metros.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Limites {
    pub radio: Option<f64>,
    /// Largo mínimo de la clotoide entre una recta y un arco.
    pub clotoide: Option<f64>,
    /// Parámetro A mínimo, con A² = radio · largo.
    pub clotoide_a: Option<f64>,
    /// A entre R/3 y R, y un retranqueo de medio metro si el radio pasa 1,2 veces el mínimo.
    pub guiado_optico: bool,
    /// Desde este radio la clotoide no hace falta.
    pub radio_sin_clotoide: Option<f64>,
    pub pendiente_maxima: Option<f64>,
    pub pendiente_minima: Option<f64>,
    /// Metros de curva por cada 1 % de cambio de pendiente.
    pub k_convexa: Option<f64>,
    pub k_concava: Option<f64>,
    pub curva_vertical: Option<f64>,
    pub peralte_maximo: Option<f64>,
    /// Pendiente del borde de la calzada respecto del eje, mientras gira.
    pub borde_maximo: Option<f64>,
    /// Largo mínimo con el peralte completo.
    pub completo_minimo: Option<f64>,
    /// Combinación de la pendiente de la rasante con el peralte.
    pub linea_maxima: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Regla {
    Radio,
    Clotoide,
    ParametroMinimo,
    ParametroMaximo,
    PendienteMaxima,
    PendienteMinima,
    KConvexa,
    KConcava,
    CurvaVertical,
    PeralteMinimo,
    PeralteMaximo,
    PeralteCompleto,
    Borde,
    LineaMaxima,
    /// Lugar libre hacia adentro de la curva, para ver a la distancia de frenado.
    Visibilidad,
}

impl Regla {
    /// `true` si el límite es lo más que puede valer, y no lo menos.
    pub fn es_maximo(self) -> bool {
        matches!(
            self,
            Self::PendienteMaxima | Self::ParametroMaximo | Self::PeralteMaximo | Self::Borde | Self::LineaMaxima
        )
    }

    /// `true` si se mide en la rasante, y no en la planta.
    pub fn es_vertical(self) -> bool {
        matches!(
            self,
            Self::PendienteMaxima
                | Self::PendienteMinima
                | Self::KConvexa
                | Self::KConcava
                | Self::CurvaVertical
                | Self::LineaMaxima
        )
    }
}

/// Una comparación, en un tramo del eje.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Control {
    pub regla: Regla,
    pub desde: f64,
    pub hasta: f64,
    pub vale: f64,
    pub limite: f64,
}

impl Control {
    pub fn cumple(&self) -> bool {
        // Lo que se escribe redondeado al límite tiene que cumplirlo.
        let margen = 1e-6 * self.limite.abs().max(1e-3);
        if self.regla.es_maximo() {
            self.vale <= self.limite + margen
        } else {
            self.vale >= self.limite - margen
        }
    }
}

/// Todas las comparaciones, cumplan o no: primero las de la planta, después las de la rasante.
pub fn controlar(eje: &Eje, rasante: Option<&Rasante>, peralte: Option<&Peralte>, l: &Limites) -> Vec<Control> {
    let mut v = Vec::new();
    let mut poner = |regla, [desde, hasta]: [f64; 2], vale, limite: Option<f64>| {
        if let Some(limite) = limite {
            v.push(Control {
                regla,
                desde,
                hasta,
                vale,
                limite,
            });
        }
    };
    let tramos = eje.tramos();
    for (i, t) in tramos.iter().enumerate().filter(|(_, t)| t.clase() == Clase::Arco) {
        let radio = 1.0 / t.curvatura[0].abs();
        let donde = [t.desde, t.desde + t.largo];
        poner(Regla::Radio, donde, radio, l.radio);
        if l.radio_sin_clotoide.is_some_and(|r| radio >= r) {
            continue;
        }
        let a_minimo = [
            l.clotoide_a,
            // Con radios grandes se acepta un ángulo un poco menor.
            l.guiado_optico
                .then_some(if radio > 1000.0 { radio / 3.2 } else { radio / 3.0 }),
            // Es el mismo retranqueo L²/24R ≥ 0,5 m, escrito con A.
            (l.guiado_optico && l.radio.is_some_and(|m| radio >= 1.2 * m)).then(|| (12.0 * radio.powi(3)).powf(0.25)),
        ]
        .into_iter()
        .flatten()
        .reduce(f64::max);
        for (vecino, lugar) in [(i.checked_sub(1), donde[0]), (Some(i + 1), donde[1])] {
            // En la punta del eje no se sabe qué sigue, y entre dos arcos es otra regla.
            let Some(q) = vecino.and_then(|j| tramos.get(j)) else {
                continue;
            };
            match q.clase() {
                Clase::Recta => {
                    poner(Regla::Clotoide, [lugar; 2], 0.0, l.clotoide);
                    poner(Regla::ParametroMinimo, [lugar; 2], 0.0, a_minimo);
                }
                Clase::Clotoide => {
                    let (donde, a) = ([q.desde, q.desde + q.largo], (radio * q.largo).sqrt());
                    poner(Regla::Clotoide, donde, q.largo, l.clotoide);
                    poner(Regla::ParametroMinimo, donde, a, a_minimo);
                    poner(Regla::ParametroMaximo, donde, a, l.guiado_optico.then_some(radio));
                }
                Clase::Arco => {}
            }
        }
    }
    if let Some(p) = peralte {
        for c in &p.curvas {
            let donde = c.completo;
            poner(Regla::PeralteMaximo, donde, c.peralte, l.peralte_maximo);
            poner(Regla::PeralteCompleto, donde, donde[1] - donde[0], l.completo_minimo);
            if let Some(r) = rasante {
                // Donde la rasante es más empinada, con el peralte completo.
                let mayor = (0..=8)
                    .filter_map(|i| r.en(donde[0] + (donde[1] - donde[0]) * f64::from(i) / 8.0))
                    .map(|q| q[1].hypot(c.peralte))
                    .reduce(f64::max);
                if let Some(q) = mayor {
                    poner(Regla::LineaMaxima, donde, q, l.linea_maxima);
                }
            }
        }
        for t in &p.transiciones {
            poner(Regla::Borde, [t.desde, t.hasta], t.borde, l.borde_maximo);
        }
    }
    let Some(r) = rasante else { return v };
    let q = r.quiebres();
    let pendientes: Vec<f64> = (q.windows(2))
        .map(|w| (w[1].cota - w[0].cota) / (w[1].distancia - w[0].distancia))
        .collect();
    for (w, g) in q.windows(2).zip(&pendientes) {
        let donde = [w[0].distancia, w[1].distancia];
        poner(Regla::PendienteMaxima, donde, g.abs(), l.pendiente_maxima);
        poner(Regla::PendienteMinima, donde, g.abs(), l.pendiente_minima);
    }
    for (i, w) in pendientes.windows(2).enumerate() {
        let cambio = w[1] - w[0];
        if cambio.abs() < 1e-6 {
            continue;
        }
        let q = q[i + 1];
        let donde = [q.distancia - q.largo / 2.0, q.distancia + q.largo / 2.0];
        let k = q.largo / (cambio.abs() * 100.0);
        if cambio < 0.0 {
            poner(Regla::KConvexa, donde, k, l.k_convexa);
        } else {
            poner(Regla::KConcava, donde, k, l.k_concava);
        }
        poner(Regla::CurvaVertical, donde, q.largo, l.curva_vertical);
    }
    v
}

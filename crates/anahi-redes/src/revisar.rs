// SPDX-License-Identifier: GPL-3.0-or-later
//! Qué cumple y qué no, tubo por tubo.

use crate::proponer::perfil;
use crate::{Flujo, Red, Terreno, flujo};

/// Dos cotas a menos de esto son la misma: medio milímetro.
const IGUAL: f64 = 5e-4;

/// Lo que no cumple un tubo, con su valor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Falta {
    PocaPendiente(f64),
    MuchaPendiente(f64),
    PocaTapada(f64),
    MuchaTapada(f64),
    /// Va de una cámara a otra que está más lejos que lo permitido.
    MuyLargo(f64),
    /// Llega a la cámara más alto que el que sale: metros de caída.
    Caida(f64),
    /// Llega a la cámara más bajo que el que sale: el agua se queda.
    LlegaBajo(f64),
    /// Es más chico que uno que llega: diferencia de diámetro.
    MasChico(f64),
    MuyLleno(f64),
    MuyLento(f64),
    MuyRapido(f64),
    /// No hay terreno sobre todo el tubo, y la tapada no se controló entera.
    SinTerreno,
    /// Giro en un nudo a presión para el que no hay codo, en grados.
    SinCodo(f64),
    /// Tres o cuatro tubos que no se juntan como una te o una cruz.
    SinTe,
    MuchosTubos(usize),
    /// El eje llega a un nudo a otra altura que los demás: metros de diferencia.
    NoCoincide(f64),
}

impl Falta {
    /// Por qué no se puede armar un nudo a presión.
    pub(crate) fn motivo(&self) -> String {
        match self {
            Self::SinCodo(v) => {
                let hay = crate::piezas::CODOS.map(crate::piezas::grados).join("°, ");
                format!(
                    "el giro es de {}° y no hay codo para eso. Los hay de {hay}°.",
                    v.round()
                )
            }
            Self::SinTe => {
                "los tubos no se juntan como una te ni una cruz: el que se deriva tiene que salir a 90°.".to_owned()
            }
            Self::MuchosTubos(n) => format!("se juntan {n} tubos y no hay pieza para más de cuatro."),
            _ => "no hay con qué armarlo.".to_owned(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tramo {
    pub largo: f64,
    pub pendiente: f64,
    /// La menor y la mayor. Nada, si no hay terreno encima.
    pub tapadas: Option<[f64; 2]>,
    pub caudal: f64,
    /// Nada, sin caudal o sin pendiente.
    pub flujo: Option<Flujo>,
    /// Volumen de la zanja, con paredes verticales hasta el terreno terminado.
    pub zanja: f64,
    pub faltas: Vec<Falta>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Revision {
    /// Uno por tubo.
    pub tramos: Vec<Tramo>,
    /// Profundidad de cada cámara, de la tapa al fondo.
    pub profundidades: Vec<Option<f64>>,
    /// Lo que lleva cada nudo a presión.
    pub piezas: Vec<Vec<String>>,
}

impl Red {
    pub fn revisar(&self, terreno: Terreno) -> Revision {
        let caudales = self.caudales().unwrap_or_else(|_| vec![0.0; self.tubos.len()]);
        let c = &self.criterios;
        let presion = self.clase.a_presion();
        // Lo de un nudo se anota en uno solo de sus tubos: el último que se le unió.
        let mut de_nudos: Vec<Vec<Falta>> = vec![Vec::new(); self.tubos.len()];
        let mut piezas = vec![Vec::new(); self.camaras.len()];
        for (n, suyas) in piezas.iter_mut().enumerate().filter(|_| presion) {
            match self.piezas(n) {
                Ok(v) => *suyas = v,
                Err(f) => {
                    if let Some(i) = self.llegan(n).chain(self.salen(n)).max() {
                        de_nudos[i].push(f);
                    }
                }
            }
        }
        let tramos = (self.tubos.iter().enumerate())
            .map(|(i, t)| {
                let (largo, pendiente, m) = (self.largo(i), self.pendiente(i), t.medida);
                let mut faltas = Vec::new();
                if presion {
                    faltas.append(&mut de_nudos[i]);
                    for (n, z) in [(t.desde, t.cotas[0]), (t.hasta, t.cotas[1])] {
                        let d = (z + m.interior / 2.0 - self.eje(n).unwrap_or(z)).abs();
                        if d > IGUAL {
                            faltas.push(Falta::NoCoincide(d));
                        }
                    }
                } else if pendiente < c.pendiente_minima - 1e-6 {
                    faltas.push(Falta::PocaPendiente(pendiente));
                } else if pendiente > c.pendiente_maxima + 1e-6 {
                    faltas.push(Falta::MuchaPendiente(pendiente));
                }
                if !presion && largo > c.entre_camaras + 1e-3 {
                    faltas.push(Falta::MuyLargo(largo));
                }
                let encima = perfil(self, i, terreno);
                let fondo = |s: f64| t.cotas[0] - pendiente * s;
                let tapada = encima.iter().map(|(s, z)| z - fondo(*s) - m.interior - m.espesor);
                let tapadas = tapada.fold(None, |v: Option<[f64; 2]>, h| {
                    let [a, b] = v.unwrap_or([h, h]);
                    Some([a.min(h), b.max(h)])
                });
                if let Some([a, b]) = tapadas {
                    if a < c.tapada_minima - IGUAL {
                        faltas.push(Falta::PocaTapada(a));
                    }
                    if b > c.tapada_maxima + IGUAL {
                        faltas.push(Falta::MuchaTapada(b));
                    }
                }
                // Cubierto entero, si están las dos puntas y no falta ninguna muestra.
                let paso = encima.windows(2).map(|p| p[1].0 - p[0].0).fold(0.0, f64::max);
                let completo = (encima.first().zip(encima.last()))
                    .is_some_and(|(a, b)| a.0 == 0.0 && (b.0 - largo).abs() < 1e-6 && paso < 1.5);
                if !completo {
                    faltas.push(Falta::SinTerreno);
                }
                let sale = self.salen(t.hasta).filter(|_| !presion).map(|k| &self.tubos[k]);
                if let Some(s) = sale.min_by(|a, b| a.cotas[0].total_cmp(&b.cotas[0])) {
                    let caida = t.cotas[1] - s.cotas[0];
                    if caida > c.caida_maxima + IGUAL {
                        faltas.push(Falta::Caida(caida));
                    } else if caida < -IGUAL {
                        faltas.push(Falta::LlegaBajo(-caida));
                    }
                }
                let mayor = (self
                    .llegan(t.desde)
                    .filter(|_| !presion)
                    .map(|k| self.tubos[k].medida.interior))
                .fold(0.0, f64::max);
                if mayor > m.interior + 1e-6 {
                    faltas.push(Falta::MasChico(mayor - m.interior));
                }
                let q = Some(caudales[i]).filter(|q| *q > 0.0 && !presion);
                let flujo = q.and_then(|q| flujo(q, m.interior, pendiente, c.rugosidad));
                if let Some(f) = flujo {
                    if f.llenado > c.llenado + 1e-6 {
                        faltas.push(Falta::MuyLleno(f.llenado));
                    }
                    if f.velocidad < c.velocidades[0] - 1e-6 {
                        faltas.push(Falta::MuyLento(f.velocidad));
                    } else if f.velocidad > c.velocidades[1] + 1e-6 {
                        faltas.push(Falta::MuyRapido(f.velocidad));
                    }
                }
                let ancho = m.exterior() + 2.0 * c.sobreancho;
                let hondo = |(s, z): (f64, f64)| (z - fondo(s) + m.espesor).max(0.0);
                let zanja = (encima.windows(2))
                    .map(|p| (p[1].0 - p[0].0) * f64::midpoint(hondo(p[0]), hondo(p[1])))
                    .sum::<f64>()
                    * ancho;
                Tramo {
                    largo,
                    pendiente,
                    tapadas,
                    caudal: caudales[i],
                    flujo,
                    zanja,
                    faltas,
                }
            })
            .collect();
        let profundidades = (0..self.camaras.len())
            .map(|k| Some(self.tapa(k, terreno)? - self.fondo(k)?))
            .collect();
        Revision {
            tramos,
            profundidades,
            piezas,
        }
    }
}

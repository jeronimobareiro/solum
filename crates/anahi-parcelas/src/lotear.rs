// SPDX-License-Identifier: GPL-3.0-or-later
//! Loteo de un terreno de frente a una calle.

use crate::{Lugar, MISMO, Red, area, cruz, distancia, entre};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reparto {
    /// Lo que sobra se reparte entre todos.
    Parejo,
    /// Los lotes salen con lo mínimo y el último se queda con lo que sobra.
    AlFinal,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pedido {
    /// Frente mínimo, medido sobre la calle.
    pub frente: f64,
    pub area: f64,
    /// Cuánto entran los lotes. Lo de más atrás queda como un lote aparte.
    pub fondo: Option<f64>,
    /// Ángulo de los linderos con la calle, en radianes. Un cuarto de vuelta es a escuadra.
    pub angulo: f64,
    pub reparto: Reparto,
}

/// La parte del polígono que queda a la izquierda de ir de `a` a `b`.
fn mitad(v: &[Lugar], a: Lugar, b: Lugar) -> Vec<Lugar> {
    let mut salida = Vec::with_capacity(v.len() + 2);
    for (i, p) in v.iter().enumerate() {
        let q = v[(i + 1) % v.len()];
        let (d, e) = (cruz(a, b, *p), cruz(a, b, q));
        if d >= 0.0 {
            salida.push(*p);
        }
        if d * e < 0.0 {
            salida.push(entre(*p, q, d / (d - e)));
        }
    }
    salida
}

/// La franja a lotear: la calle va de `a` a `b` con el terreno a la izquierda.
struct Franja {
    v: Vec<Lugar>,
    a: Lugar,
    calle: [f64; 2],
    /// Dirección de los linderos, hacia adentro.
    adentro: [f64; 2],
    largo: f64,
    total: f64,
}

impl Franja {
    /// Lindero que sale de la calle a `t` metros de su comienzo.
    fn lindero(&self, t: f64) -> [Lugar; 2] {
        let p = [self.a[0] + t * self.calle[0], self.a[1] + t * self.calle[1]];
        [p, [p[0] + self.adentro[0], p[1] + self.adentro[1]]]
    }

    /// Superficie desde el comienzo hasta ese lindero.
    fn hasta(&self, t: f64) -> f64 {
        let [p, q] = self.lindero(t);
        area(&mitad(&self.v, p, q))
    }

    /// Lugares de los linderos si cada lote lleva como mínimo ese frente y esa superficie.
    fn linderos(&self, frente: f64, pedida: f64) -> Vec<f64> {
        let mut v = Vec::new();
        let (mut t, mut antes) = (0.0, 0.0);
        loop {
            let mut fin = t + frente;
            if fin > self.largo - frente + MISMO {
                break;
            }
            if self.hasta(fin) - antes < pedida {
                let (mut a, mut b) = (fin, self.largo);
                for _ in 0..60 {
                    let m = f64::midpoint(a, b);
                    if self.hasta(m) - antes < pedida {
                        a = m;
                    } else {
                        b = m;
                    }
                }
                fin = b;
            }
            let ahora = self.hasta(fin);
            // El último también tiene que cumplir.
            if self.largo - fin < frente - MISMO || self.total - ahora < pedida - 1e-6 {
                break;
            }
            v.push(fin);
            (t, antes) = (fin, ahora);
        }
        v
    }
}

/// Lo que salió de un loteo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loteo {
    /// En orden sobre la calle. El primero ocupa el lugar del lote dividido.
    pub nuevos: Vec<usize>,
    pub fondo: Option<usize>,
}

impl Red {
    /// Divide un lote en otros de frente a su lado `lado`, el lugar que tiene en [`lados`](Self::lados).
    pub fn lotear(&mut self, lote: usize, lado: usize, p: &Pedido) -> Result<Loteo, String> {
        /// Más que esto es un dato mal escrito.
        const LOTES: f64 = 2000.0;
        let sano = p.frente > 0.1 && p.area >= 0.0 && p.fondo.is_none_or(|f| f > 0.1) && p.area.is_finite();
        if !sano || !(0.3..=2.85).contains(&p.angulo) {
            return Err("Las medidas del loteo no sirven.".to_owned());
        }
        self.probar(|r| {
            let Some(calle) = r.lados(lote).get(lado).copied() else {
                return Err("Ese lado no está.".to_owned());
            };
            let largo = calle.largo();
            if largo / p.frente > LOTES {
                return Err("Salen demasiados lotes: revisá el frente.".to_owned());
            }
            let u = [
                (calle.hasta[0] - calle.desde[0]) / largo,
                (calle.hasta[1] - calle.desde[1]) / largo,
            ];
            let (s, c) = p.angulo.sin_cos();
            let adentro = [u[0] * c - u[1] * s, u[0] * s + u[1] * c];
            let mut del_fondo = None;
            if let Some(f) = p.fondo {
                let corrido = |q: Lugar| [q[0] - f * u[1], q[1] + f * u[0]];
                // Si el terreno no llega a ese fondo, no hay nada que separar.
                let (a, b) = (corrido(calle.desde), corrido(calle.hasta));
                if mitad(&r.poligono(lote), a, b).len() > 2 && area(&mitad(&r.poligono(lote), a, b)) > 0.01 {
                    // La izquierda es el fondo: el lote se queda con la calle si se corta al revés.
                    let antes = r.area(lote);
                    let k = r.partir(lote, b, a)?;
                    let atras = area(&mitad(&r.poligono(k), a, b));
                    if (r.area(k) - atras).abs() > 1e-3 || (antes - r.area(lote) - atras).abs() > 1e-3 {
                        return Err("A ese fondo el terreno se parte en más de dos: cortalo antes a mano.".to_owned());
                    }
                    del_fondo = Some(k);
                }
            }
            let v = r.poligono(lote);
            let franja = Franja {
                total: area(&v),
                v,
                a: calle.desde,
                calle: u,
                adentro,
                largo,
            };
            let mut linderos = franja.linderos(p.frente, p.area);
            if linderos.is_empty() && (franja.total < p.area - 1e-6 || largo < p.frente - MISMO) {
                return Err("No entra ni un lote con ese frente y esa superficie.".to_owned());
            }
            if p.reparto == Reparto::Parejo && !linderos.is_empty() {
                // Los mismos lotes con el mayor mínimo que todavía los deja entrar.
                let (mut a, mut b) = (1.0, (largo / p.frente).max(1.0) + 1.0);
                for _ in 0..50 {
                    let m = f64::midpoint(a, b);
                    let otros = franja.linderos(p.frente * m, p.area * m);
                    if otros.len() >= linderos.len() {
                        (a, linderos) = (m, otros);
                    } else {
                        b = m;
                    }
                }
            }
            // Cada corte deja en el lote lo de antes, y lo que sigue pasa a uno nuevo.
            let mut salida = vec![lote];
            let mut resto = lote;
            let mut antes = 0.0;
            for t in linderos {
                let [x, y] = franja.lindero(t);
                // Lo que sigue queda a la derecha del lindero hacia adentro.
                let nuevo = r.partir(resto, x, y)?;
                let ahora = franja.hasta(t);
                if (r.area(resto) - (ahora - antes)).abs() > 1e-3 {
                    return Err(
                        "Con esa forma un lote queda partido: cortá el terreno antes, o cambiá el fondo.".to_owned(),
                    );
                }
                (resto, antes) = (nuevo, ahora);
                salida.push(nuevo);
            }
            Ok(Loteo {
                nuevos: salida,
                fondo: del_fondo,
            })
        })
    }

    /// El lado de un lote más cercano a un lugar.
    pub fn lado_cercano(&self, lote: usize, p: Lugar) -> Option<usize> {
        let lejos = |a: Lugar, b: Lugar| {
            let l = distancia(a, b).max(f64::MIN_POSITIVE);
            let k = ((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / (l * l);
            distancia(p, entre(a, b, k.clamp(0.0, 1.0)))
        };
        (self.lados(lote).iter().enumerate())
            .map(|(i, l)| (lejos(l.desde, l.hasta), i))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, i)| i)
    }
}

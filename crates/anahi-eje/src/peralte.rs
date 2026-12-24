// SPDX-License-Identifier: GPL-3.0-or-later
//! Peralte: cómo gira la calzada alrededor del eje para entrar en cada curva y salir de ella.
//!
//! Las pendientes son tangentes hacia afuera, como en la sección tipo: −0,02 baja 2 % alejándose del eje.

use crate::Eje;

/// Lo que hace falta para armar el diagrama.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Giro {
    /// Pendiente de la calzada en recta, a la izquierda y a la derecha.
    pub recta: [f64; 2],
    /// Del eje al borde que gira.
    pub ancho: f64,
    /// Pendiente del borde respecto del eje mientras gira.
    pub borde: f64,
    /// Parte del peralte que se da antes de la curva cuando no hay clotoide.
    pub en_recta: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurvaPeraltada {
    pub vertice: usize,
    pub radio: f64,
    /// 1 si dobla a la derecha, −1 si a la izquierda.
    pub signo: f64,
    pub peralte: f64,
    /// Clotoide de entrada, arco y clotoide de salida: dónde empieza y termina cada uno.
    pub lugares: [f64; 4],
    /// Dónde el peralte está completo. Si no entra, los dos son el mismo lugar.
    pub completo: [f64; 2],
}

/// Tramo donde la calzada gira, y la pendiente de su borde respecto del eje.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transicion {
    pub desde: f64,
    pub hasta: f64,
    pub borde: f64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Peralte {
    /// Distancia, y pendiente a la izquierda y a la derecha. Entre dos, varía parejo.
    puntos: Vec<(f64, [f64; 2])>,
    pub curvas: Vec<CurvaPeraltada>,
    pub transiciones: Vec<Transicion>,
}

/// La calzada con el lado de afuera de la curva a pendiente `q`: el de adentro acompaña cuando ya bajaba menos.
fn plano(recta: [f64; 2], signo: f64, q: f64) -> [f64; 2] {
    if signo > 0.0 {
        [recta[0].max(q), recta[1].min(-q)]
    } else {
        [recta[0].min(-q), recta[1].max(q)]
    }
}

/// Entrada a una curva: distancia y pendiente del lado de afuera. `clotoide` termina en `arco`.
fn entrada(g: &Giro, e: f64, arco: f64, clotoide: f64, bombeo: f64) -> Vec<(f64, f64)> {
    let l0 = g.ancho * bombeo / g.borde;
    if clotoide > 0.0 {
        let inicio = arco - clotoide;
        // En recta se aplana, y al entrar sigue igual hasta que la calzada es un solo plano.
        if l0 < clotoide && e > bombeo {
            return vec![(inicio - l0, -bombeo), (inicio, 0.0), (inicio + l0, bombeo), (arco, e)];
        }
        let corta = clotoide * bombeo / e;
        let mut v = vec![(inicio - corta, -bombeo), (inicio, 0.0)];
        if e > bombeo {
            v.push((inicio + corta, bombeo));
        }
        v.push((arco, e));
        return v;
    }
    let largo = |q: f64| g.ancho * q / g.borde;
    let cero = arco - largo(g.en_recta * e);
    let mut v = vec![(cero - l0, -bombeo), (cero, 0.0)];
    if e > bombeo {
        v.push((cero + l0, bombeo));
    }
    v.push((cero + largo(e), e));
    v
}

/// Todas las curvas del eje, todavía sin peralte.
pub(crate) fn curvas(eje: &Eje) -> Vec<CurvaPeraltada> {
    let mut curvas: Vec<CurvaPeraltada> = Vec::new();
    for t in eje.tramos().iter().filter(|t| t.curvatura != [0.0; 2]) {
        let k = if t.curvatura[0] == 0.0 {
            t.curvatura[1]
        } else {
            t.curvatura[0]
        };
        if curvas.last().is_none_or(|c| c.vertice != t.vertice) {
            curvas.push(CurvaPeraltada {
                vertice: t.vertice,
                radio: 1.0 / k.abs(),
                signo: k.signum(),
                peralte: 0.0,
                lugares: [t.desde; 4],
                completo: [0.0; 2],
            });
        }
        if let Some(c) = curvas.last_mut() {
            let hasta = t.hasta();
            // Cada tramo corre su final y los que siguen.
            let desde = if t.curvatura[0] == 0.0 {
                1
            } else if t.curvatura[1] == 0.0 {
                3
            } else {
                2
            };
            c.lugares[desde..].fill(hasta);
        }
    }
    curvas
}

impl Peralte {
    /// `pedido` da el peralte de cada curva según su vértice y su radio; `None` la deja como la recta.
    pub fn nuevo(eje: &Eje, g: &Giro, pedido: impl Fn(usize, f64) -> Option<f64>) -> Self {
        let mut curvas = curvas(eje);
        curvas.retain_mut(|c| {
            let e = pedido(c.vertice, c.radio).filter(|e| *e > 0.0);
            c.peralte = e.unwrap_or(0.0);
            e.is_some()
        });
        let mut s = Self::default();
        if curvas.is_empty() || !(g.ancho > 0.0 && g.borde > 0.0) {
            return s;
        }
        let bombeo = g.recta[0].abs().max(g.recta[1].abs());
        type Rampa = Vec<(f64, f64)>;
        let mut rampas: Vec<[Rampa; 2]> = Vec::new();
        for c in &mut curvas {
            let [a, b, d, f] = c.lugares;
            let entra = entrada(g, c.peralte, b, b - a, bombeo);
            let mut sale = entrada(g, c.peralte, -d, f - d, bombeo);
            for q in &mut sale {
                q.0 = -q.0;
            }
            sale.reverse();
            let mut rampa = [entra, sale];
            let [fin, inicio] = [rampa[0][rampa[0].len() - 1].0, rampa[1][0].0];
            c.completo = [fin, inicio];
            if fin > inicio {
                // La curva es corta: el peralte llega justo en el medio, y ahí mismo empieza a irse.
                let medio = f64::midpoint(b, d);
                c.completo = [medio; 2];
                rampa[0].retain(|q| q.0 < medio - 1e-3);
                rampa[0].push((medio, c.peralte));
                rampa[1].retain(|q| q.0 > medio + 1e-3);
                rampa[1].insert(0, (medio, c.peralte));
            }
            rampas.push(rampa);
        }
        let en_plano = |c: &CurvaPeraltada, r: &[(f64, f64)]| -> Vec<(f64, [f64; 2])> {
            r.iter().map(|(s, q)| (*s, plano(g.recta, c.signo, *q))).collect()
        };
        s.puntos.extend(en_plano(&curvas[0], &rampas[0][0]));
        for (i, w) in curvas.windows(2).enumerate() {
            let (sale, entra) = (&rampas[i][1], &rampas[i + 1][0]);
            if sale[sale.len() - 1].0 <= entra[0].0 {
                s.puntos.extend(en_plano(&w[0], sale));
                s.puntos.extend(en_plano(&w[1], entra));
                continue;
            }
            // No hay lugar para volver al bombeo: se pasa directo de una curva a la otra.
            let [a, b] = [w[0].lugares[3], w[1].lugares[0]];
            s.puntos.extend(en_plano(&w[0], &sale[..1]));
            if w[0].signo != w[1].signo {
                // Entre dos curvas opuestas la calzada queda horizontal un instante.
                s.puntos.push((f64::midpoint(a, b), [0.0; 2]));
            } else if b - a > 0.01 {
                let plana = bombeo.min(w[0].peralte).min(w[1].peralte);
                s.puntos.extend(en_plano(&w[0], &[(a, plana), (b, plana)]));
            }
            s.puntos.extend(en_plano(&w[1], &entra[entra.len() - 1..]));
        }
        let n = curvas.len() - 1;
        s.puntos.extend(en_plano(&curvas[n], &rampas[n][1]));
        // Dos lugares iguales no dan pendiente: queda uno.
        s.puntos.sort_by(|a, b| a.0.total_cmp(&b.0));
        s.puntos.dedup_by(|b, a| b.0 - a.0 < 1e-6);
        for w in s.puntos.windows(2) {
            let cambio = (0..2).map(|i| (w[1].1[i] - w[0].1[i]).abs()).fold(0.0, f64::max);
            if cambio > 1e-9 {
                s.transiciones.push(Transicion {
                    desde: w[0].0,
                    hasta: w[1].0,
                    borde: g.ancho * cambio / (w[1].0 - w[0].0),
                });
            }
        }
        s.curvas = curvas;
        s
    }

    /// Pendiente de la calzada a la izquierda y a la derecha. `None` si ninguna curva se peralta.
    pub fn en(&self, s: f64) -> Option<[f64; 2]> {
        let (a, b) = (self.puntos.first()?, self.puntos.last()?);
        if s <= a.0 {
            return Some(a.1);
        }
        if s >= b.0 {
            return Some(b.1);
        }
        let i = self
            .puntos
            .partition_point(|q| q.0 <= s)
            .clamp(1, self.puntos.len() - 1);
        let (p, q) = (&self.puntos[i - 1], &self.puntos[i]);
        let k = (s - p.0) / (q.0 - p.0);
        Some([0, 1].map(|i| p.1[i] + k * (q.1[i] - p.1[i])))
    }

    /// Los quiebres del diagrama.
    pub fn puntos(&self) -> &[(f64, [f64; 2])] {
        &self.puntos
    }
}

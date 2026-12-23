// SPDX-License-Identifier: GPL-3.0-or-later
//! Por dónde baja el agua sobre los triángulos, y qué parte del terreno junta un lugar.

use std::collections::HashMap;

use crate::{Punto, Tin};

/// Por qué termina un recorrido.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fin {
    /// Sale del terreno medido.
    Borde,
    /// Llega a un bajo del que no sale.
    Pozo,
    /// Llega a una parte horizontal: no se sabe hacia dónde sigue.
    Llano,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Recorrido {
    pub puntos: Vec<Punto>,
    pub fin: Fin,
}

/// Terreno que desagua por un lugar.
#[derive(Clone, Debug, PartialEq)]
pub struct Cuenca {
    /// Vértice por donde pasa toda el agua.
    pub salida: Punto,
    pub area: f64,
    pub triangulos: Vec<[[f64; 2]; 3]>,
    /// El camino más largo hasta la salida.
    pub cauce: Vec<Punto>,
}

/// Lo que hace falta para seguir el agua en un terreno.
pub struct Agua<'a> {
    v: &'a [Punto],
    /// En sentido antihorario.
    caras: Vec<[usize; 3]>,
    /// Cara del otro lado de cada lado, que va de la esquina `k` a la que sigue.
    vecinas: Vec<[Option<usize>; 3]>,
    /// Caras de cada vértice.
    de: Vec<Vec<usize>>,
    /// Hacia dónde baja cada cara: el largo es la pendiente.
    baja: Vec<[f64; 2]>,
    borde: Vec<bool>,
}

#[derive(Clone, Copy, Debug)]
enum Lugar {
    Cara(usize, Punto),
    Vertice(usize),
    Fin(Fin, Option<Punto>),
}

/// Pendiente por debajo de la cual una cara es horizontal.
const HORIZONTAL: f64 = 1e-7;
/// Veces que se parte en cuatro un triángulo que queda repartido entre dos cuencas.
const PARTICIONES: u32 = 4;

fn cruz(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn hasta(a: Punto, b: Punto) -> [f64; 2] {
    [b.x - a.x, b.y - a.y]
}

fn entre(a: Punto, b: Punto, t: f64) -> Punto {
    Punto {
        x: a.x + t * (b.x - a.x),
        y: a.y + t * (b.y - a.y),
        z: a.z + t * (b.z - a.z),
    }
}

impl<'a> Agua<'a> {
    pub fn nueva(tin: &'a Tin) -> Self {
        let v = &tin.vertices[..];
        let mut caras = Vec::with_capacity(tin.caras.len());
        let mut baja = Vec::with_capacity(tin.caras.len());
        for c in &tin.caras {
            let [a, b, d] = c.map(|i| v[i]);
            let (p, q) = (hasta(a, b), hasta(a, d));
            let det = cruz(p, q);
            if det == 0.0 {
                continue;
            }
            let (h, k) = (b.z - a.z, d.z - a.z);
            baja.push([-(h * q[1] - k * p[1]) / det, -(p[0] * k - q[0] * h) / det]);
            caras.push(if det > 0.0 { *c } else { [c[0], c[2], c[1]] });
        }
        let mut lados: HashMap<(usize, usize), usize> = HashMap::with_capacity(3 * caras.len());
        let mut de = vec![Vec::new(); v.len()];
        for (f, c) in caras.iter().enumerate() {
            for k in 0..3 {
                lados.insert((c[k], c[(k + 1) % 3]), f);
                de[c[k]].push(f);
            }
        }
        let mut borde = vec![false; v.len()];
        let vecinas = (caras.iter())
            .map(|c| {
                [0, 1, 2].map(|k| {
                    let (a, b) = (c[k], c[(k + 1) % 3]);
                    let otra = lados.get(&(b, a)).copied();
                    if otra.is_none() {
                        (borde[a], borde[b]) = (true, true);
                    }
                    otra
                })
            })
            .collect();
        Self {
            v,
            caras,
            vecinas,
            de,
            baja,
            borde,
        }
    }

    fn cara_en(&self, [x, y]: [f64; 2]) -> Option<(usize, Punto)> {
        self.caras.iter().enumerate().find_map(|(f, c)| {
            let [a, b, d] = c.map(|i| self.v[i]);
            let p = Punto { x, y, z: 0.0 };
            let total = cruz(hasta(a, b), hasta(a, d));
            let w = [(b, d), (d, a), (a, b)].map(|(p1, p2)| cruz(hasta(p, p1), hasta(p, p2)) / total);
            (w.iter().all(|w| *w >= -1e-12)).then(|| {
                let z = w[0] * a.z + w[1] * b.z + w[2] * d.z;
                (f, Punto { x, y, z })
            })
        })
    }

    fn seguir(&self, l: Lugar) -> Lugar {
        match l {
            Lugar::Cara(f, p) => self.cruzar(f, p),
            Lugar::Vertice(v) => self.desde_vertice(v),
            Lugar::Fin(..) => l,
        }
    }

    /// Baja por una cara hasta el lado por donde sale.
    fn cruzar(&self, f: usize, p: Punto) -> Lugar {
        let d = self.baja[f];
        if d[0].hypot(d[1]) < HORIZONTAL {
            return Lugar::Fin(Fin::Llano, None);
        }
        let c = self.caras[f];
        let mut sale: Option<(f64, usize)> = None;
        for k in 0..3 {
            let (a, b) = (self.v[c[k]], self.v[c[(k + 1) % 3]]);
            let lado = hasta(a, b);
            // Positivo si va hacia afuera, porque la cara está a la izquierda del lado.
            let afuera = -cruz(lado, d);
            if afuera > 0.0 {
                let t = (cruz(lado, hasta(a, p)) / afuera).max(0.0);
                if sale.is_none_or(|(m, _)| t < m) {
                    sale = Some((t, k));
                }
            }
        }
        let Some((t, k)) = sale else {
            return Lugar::Fin(Fin::Llano, None);
        };
        let (i, j) = (c[k], c[(k + 1) % 3]);
        let (a, b) = (self.v[i], self.v[j]);
        let q = [p.x + t * d[0] - a.x, p.y + t * d[1] - a.y];
        let lado = hasta(a, b);
        let s = ((q[0] * lado[0] + q[1] * lado[1]) / (lado[0].powi(2) + lado[1].powi(2))).clamp(0.0, 1.0);
        if s < 1e-9 {
            return Lugar::Vertice(i);
        }
        if s > 1.0 - 1e-9 {
            return Lugar::Vertice(j);
        }
        let q = entre(a, b, s);
        let Some(g) = self.vecinas[f][k] else {
            return Lugar::Fin(Fin::Borde, Some(q));
        };
        if -cruz(lado, self.baja[g]) > 0.0 {
            return Lugar::Cara(g, q);
        }
        // Las dos caras bajan hacia el lado: el agua corre por él.
        if a.z == b.z {
            Lugar::Fin(Fin::Llano, Some(q))
        } else {
            Lugar::Vertice(if a.z < b.z { i } else { j })
        }
    }

    /// Desde un vértice va por donde más baja: una cara o un lado.
    fn desde_vertice(&self, v: usize) -> Lugar {
        let p = self.v[v];
        let mut mejor: Option<(f64, Lugar)> = None;
        let mut probar = |s: f64, l: Lugar| {
            if s > HORIZONTAL && mejor.is_none_or(|(m, _)| s > m) {
                mejor = Some((s, l));
            }
        };
        let mut llano = false;
        for f in &self.de[v] {
            let c = self.caras[*f];
            let k = c.iter().position(|i| *i == v).unwrap_or(0);
            let (i, j) = (c[(k + 1) % 3], c[(k + 2) % 3]);
            for w in [i, j] {
                let q = self.v[w];
                probar((p.z - q.z) / (q.x - p.x).hypot(q.y - p.y), Lugar::Vertice(w));
            }
            let d = self.baja[*f];
            let s = d[0].hypot(d[1]);
            llano |= s < HORIZONTAL;
            if cruz(hasta(p, self.v[i]), d) > 0.0 && cruz(d, hasta(p, self.v[j])) > 0.0 {
                probar(s, Lugar::Cara(*f, p));
            }
        }
        match mejor {
            Some((_, l)) => l,
            None if self.borde[v] => Lugar::Fin(Fin::Borde, None),
            None if llano => Lugar::Fin(Fin::Llano, None),
            None => Lugar::Fin(Fin::Pozo, None),
        }
    }

    fn recorrer(&self, mut l: Lugar) -> (Recorrido, Option<usize>) {
        let mut puntos: Vec<Punto> = Vec::new();
        let mut primero = None;
        // Siempre baja, así que no vuelve; el tope es por si el redondeo dice otra cosa.
        for _ in 0..4 * self.caras.len() + 4 {
            let p = match l {
                Lugar::Cara(_, p) => Some(p),
                Lugar::Vertice(v) => {
                    primero = primero.or(Some(v));
                    Some(self.v[v])
                }
                Lugar::Fin(fin, p) => {
                    puntos.extend(p);
                    return (Recorrido { puntos, fin }, primero);
                }
            };
            puntos.extend(p.filter(|p| puntos.last() != Some(p)));
            l = self.seguir(l);
        }
        (
            Recorrido {
                puntos,
                fin: Fin::Llano,
            },
            primero,
        )
    }

    /// El camino de una gota que cae en un lugar. `None` si cae afuera del terreno.
    pub fn gota(&self, lugar: [f64; 2]) -> Option<Recorrido> {
        let (f, p) = self.cara_en(lugar)?;
        Some(self.recorrer(Lugar::Cara(f, p)).0)
    }

    /// El terreno que desagua por el cauce que más agua junta a menos de `radio` de un lugar.
    ///
    /// Si no hay vértices tan cerca, toma el primer cauce al que llega el agua desde ahí.
    /// `None` si desde ahí el agua sale del terreno sin juntarse con otra.
    pub fn cuenca(&self, lugar: [f64; 2], radio: f64) -> Option<Cuenca> {
        let (f, p) = self.cara_en(lugar)?;
        let salida = match self.cauce_cerca(p, radio) {
            Some(v) => v,
            None => self.recorrer(Lugar::Cara(f, p)).1?,
        };
        let mut sabido: Vec<Option<Option<f64>>> = vec![None; self.v.len()];
        sabido[salida] = Some(Some(0.0));
        let mut c = Cuenca {
            salida: self.v[salida],
            area: 0.0,
            triangulos: Vec::new(),
            cauce: Vec::new(),
        };
        let mut lejos = (0.0, None);
        for f in 0..self.caras.len() {
            let t = self.caras[f].map(|i| self.v[i]);
            self.repartir(f, t, PARTICIONES, &mut sabido, &mut c, &mut lejos);
        }
        if let Some((f, p)) = lejos.1 {
            let mut v = self.recorrer(Lugar::Cara(f, p)).0.puntos;
            if let Some(k) = v.iter().position(|q| *q == c.salida) {
                v.truncate(k + 1);
            }
            c.cauce = v;
        }
        Some(c)
    }

    fn cauce_cerca(&self, p: Punto, radio: f64) -> Option<usize> {
        let cerca = |v: &usize| (self.v[*v].x - p.x).hypot(self.v[*v].y - p.y) <= radio;
        let cerca: Vec<usize> = (0..self.v.len()).filter(cerca).collect();
        if cerca.is_empty() {
            return None;
        }
        let junta = self.junta();
        (cerca.into_iter())
            .filter(|v| junta[*v] > 0.0)
            .max_by(|a, b| junta[*a].total_cmp(&junta[*b]))
    }

    /// Área que pasa por cada vértice, tomando cada cara entera por donde va su centro.
    fn junta(&self) -> Vec<f64> {
        let mut junta = vec![0.0; self.v.len()];
        for (f, c) in self.caras.iter().enumerate() {
            let [a, b, d] = c.map(|i| self.v[i]);
            if let Some(v) = self.vertice_que_sigue(Lugar::Cara(f, entre(entre(a, b, 0.5), d, 1.0 / 3.0))) {
                junta[v] += cruz(hasta(a, b), hasta(a, d)) / 2.0;
            }
        }
        // De arriba hacia abajo, cada vértice ya tiene todo lo suyo cuando lo pasa al que sigue.
        let mut orden: Vec<usize> = (0..self.v.len()).collect();
        orden.sort_by(|a, b| self.v[*b].z.total_cmp(&self.v[*a].z));
        for v in orden {
            if junta[v] > 0.0
                && let Some(w) = self.vertice_que_sigue(self.desde_vertice(v))
            {
                junta[w] += junta[v];
            }
        }
        junta
    }

    fn vertice_que_sigue(&self, mut l: Lugar) -> Option<usize> {
        for _ in 0..4 * self.caras.len() + 4 {
            match l {
                Lugar::Cara(f, p) => l = self.cruzar(f, p),
                Lugar::Vertice(v) => return Some(v),
                Lugar::Fin(..) => return None,
            }
        }
        None
    }

    fn repartir(
        &self,
        f: usize,
        t: [Punto; 3],
        quedan: u32,
        sabido: &mut [Option<Option<f64>>],
        c: &mut Cuenca,
        lejos: &mut (f64, Option<(usize, Punto)>),
    ) {
        let centro = entre(entre(t[0], t[1], 0.5), t[2], 1.0 / 3.0);
        // Un poco hacia adentro: en la esquina misma se decide por otra cara.
        let muestras = [
            centro,
            entre(t[0], centro, 0.02),
            entre(t[1], centro, 0.02),
            entre(t[2], centro, 0.02),
        ];
        let d = muestras.map(|p| self.distancia(f, p, sabido));
        let adentro = d.iter().filter(|d| d.is_some()).count();
        if adentro == 0 {
            return;
        }
        if adentro < 4 && quedan > 0 {
            let [a, b, e] = t;
            let (ab, be, ea) = (entre(a, b, 0.5), entre(b, e, 0.5), entre(e, a, 0.5));
            for s in [[a, ab, ea], [ab, b, be], [ea, be, e], [ab, be, ea]] {
                self.repartir(f, s, quedan - 1, sabido, c, lejos);
            }
            return;
        }
        if d[0].is_none() {
            return;
        }
        c.area += cruz(hasta(t[0], t[1]), hasta(t[0], t[2])) / 2.0;
        c.triangulos.push(t.map(|p| [p.x, p.y]));
        for (p, d) in muestras.iter().zip(d) {
            if let Some(d) = d.filter(|d| *d > lejos.0) {
                *lejos = (d, Some((f, *p)));
            }
        }
    }

    /// Cuánto recorre el agua desde un lugar hasta la salida, o `None` si no pasa por ella.
    fn distancia(&self, f: usize, p: Punto, sabido: &mut [Option<Option<f64>>]) -> Option<f64> {
        let mut l = Lugar::Cara(f, p);
        let (mut antes, mut largo) = (p, 0.0);
        // Vértices del camino y lo recorrido hasta cada uno: lo que se averigua sirve para todos.
        let mut camino: Vec<(usize, f64)> = Vec::new();
        let mut total = None;
        for _ in 0..4 * self.caras.len() + 4 {
            let q = match l {
                Lugar::Cara(_, q) => q,
                Lugar::Vertice(v) => self.v[v],
                Lugar::Fin(..) => break,
            };
            largo += (q.x - antes.x).hypot(q.y - antes.y);
            antes = q;
            if let Lugar::Vertice(v) = l {
                if let Some(s) = sabido[v] {
                    total = s.map(|s| largo + s);
                    break;
                }
                camino.push((v, largo));
            }
            l = self.seguir(l);
        }
        for (v, hecho) in camino {
            sabido[v] = Some(total.map(|t| t - hecho));
        }
        total
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later
//! Distancia en inglete a un polígono: la zona exterior repartida entre sus lados.
//!
//! Cada lado avanza hacia afuera a 1 m por metro y barre un trapecio. El reparto cambia cuando un
//! lado se agota o cuando una esquina alcanza a otro lado (esqueleto recto exterior). Con pocos
//! lados alcanza con buscar el próximo suceso entre todos.

use std::collections::BTreeSet;

use spade::handles::FixedVertexHandle;
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};

use crate::dentro;
use crate::recortes::{Lugar, caja, dividir, doble_area, en_convexo, se_tocan, vacia};

/// Zona convexa, en sentido antihorario, donde la distancia es un solo plano. `lado` falta adentro.
pub(crate) struct Celda {
    pub poligono: Vec<Lugar>,
    pub caja: [f64; 4],
    /// Distancia `a·x + b·y + c`.
    pub distancia: [f64; 3],
    pub lado: Option<usize>,
    /// Lo que la obra se aparta ahí de su cota, también `a·x + b·y + c`.
    pub desvio: [f64; 3],
    /// Distancia y desvío de otros lados que se encuentran con este en un rincón: manda el que
    /// deja el talud de corte más bajo o el de relleno más alto. Solo hay si cada vértice tiene su cota.
    pub otras: Vec<(usize, [f64; 3], [f64; 3])>,
}

fn plano_en(p: &[f64; 3], x: f64, y: f64) -> f64 {
    p[0] * x + p[1] * y + p[2]
}

impl Celda {
    pub fn desvio_en(&self, x: f64, y: f64) -> f64 {
        plano_en(&self.desvio, x, y)
    }

    /// Los otros lados del rincón, cada uno como si fuera el dueño de esta zona.
    pub fn vecinas(&self) -> impl Iterator<Item = Self> {
        self.otras.iter().map(|(lado, distancia, desvio)| Self {
            poligono: self.poligono.clone(),
            caja: self.caja,
            distancia: *distancia,
            lado: Some(*lado),
            desvio: *desvio,
            otras: Vec::new(),
        })
    }

    pub fn en(&self, x: f64, y: f64) -> f64 {
        (self.distancia[0] * x + self.distancia[1] * y + self.distancia[2]).max(0.0)
    }
}

/// Un lado del frente que avanza, desde la última vez que cambió.
#[derive(Clone, Copy)]
struct Tramo {
    lado: usize,
    desde: f64,
    /// Extremos en ese momento.
    puntas: [Lugar; 2],
    /// Velocidad del extremo inicial; la del final es la del tramo siguiente.
    velocidad: Lugar,
}

struct Frente {
    /// Normal hacia afuera y término independiente de cada recta.
    rectas: Vec<[f64; 3]>,
    celdas: Vec<(usize, Vec<Lugar>)>,
    /// Lados que en algún momento forman un rincón.
    rincones: BTreeSet<[usize; 2]>,
}

fn suma(p: Lugar, v: Lugar, k: f64) -> Lugar {
    [p[0] + k * v[0], p[1] + k * v[1]]
}

fn punto(a: Lugar, b: Lugar) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn casi_iguales(a: Lugar, b: Lugar) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9
}

enum Suceso {
    SeAgota(usize),
    /// La esquina inicial de un tramo alcanza a otro.
    Alcanza(usize, usize),
}

impl Frente {
    fn normal(&self, i: usize) -> Lugar {
        [self.rectas[i][0], self.rectas[i][1]]
    }

    /// Velocidad de la esquina entre dos rectas. Falla si se enfrentan.
    fn velocidad(&self, i: usize, j: usize) -> Option<Lugar> {
        let (n, m) = (self.normal(i), self.normal(j));
        let det = n[0] * m[1] - n[1] * m[0];
        if det.abs() < 1e-11 {
            return (punto(n, m) > 0.0).then_some(n);
        }
        Some([(m[1] - n[1]) / det, (n[0] - m[0]) / det])
    }

    fn anotar_rincones(&mut self, lazo: &[Tramo]) {
        for k in 0..lazo.len() {
            let (i, j) = (lazo[(k + lazo.len() - 1) % lazo.len()].lado, lazo[k].lado);
            let (n, m) = (self.normal(i), self.normal(j));
            if n[0] * m[1] - n[1] * m[0] < -1e-11 {
                self.rincones.insert([i.min(j), i.max(j)]);
            }
        }
    }

    fn cerrar(&mut self, t: &Tramo, siguiente: Lugar, hasta: f64) -> [Lugar; 2] {
        let dt = hasta - t.desde;
        let fin = [suma(t.puntas[0], t.velocidad, dt), suma(t.puntas[1], siguiente, dt)];
        let v = vec![t.puntas[1], t.puntas[0], fin[0], fin[1]];
        if dt > 0.0 && !vacia(&v) {
            self.celdas.push((t.lado, v));
        }
        fin
    }

    fn avanzar(&mut self, inicial: Vec<Tramo>, limite: f64) -> Option<()> {
        let mut lazos = vec![(0.0, inicial)];
        let mut pasos = 0;
        while let Some((ahora, lazo)) = lazos.pop() {
            pasos += 1;
            let n = lazo.len();
            if n < 3 {
                continue;
            }
            self.anotar_rincones(&lazo);
            if pasos > 20 * self.rectas.len() + 100 {
                return None;
            }
            let (cuando, que) = self.proximo(&lazo, ahora, limite);
            let vel = |k: usize| lazo[k % n].velocidad;
            let Some(que) = que else {
                for (k, t) in lazo.iter().enumerate() {
                    self.cerrar(t, vel(k + 1), limite);
                }
                continue;
            };
            // Todos los tramos se cierran acá; cortarlos de más no cambia la distancia.
            let mut nuevo: Vec<Tramo> = Vec::with_capacity(n);
            for (k, t) in lazo.iter().enumerate() {
                let puntas = self.cerrar(t, vel(k + 1), cuando);
                nuevo.push(Tramo {
                    puntas,
                    desde: cuando,
                    ..*t
                });
            }
            let mut partes = match que {
                Suceso::SeAgota(k) => {
                    nuevo.remove(k);
                    vec![nuevo]
                }
                Suceso::Alcanza(k, m) => {
                    let p = nuevo[k].puntas[0];
                    // De la esquina al lado alcanzado, y del lado a la esquina.
                    let gira = |desde: usize, hasta: usize| {
                        let largo = (hasta + n - desde) % n + 1;
                        (0..largo).map(|i| nuevo[(desde + i) % n]).collect::<Vec<_>>()
                    };
                    let (mut uno, mut otro) = (gira(k, m), gira(m, (k + n - 1) % n));
                    uno.last_mut()?.puntas[1] = p;
                    otro.first_mut()?.puntas[0] = p;
                    vec![uno, otro]
                }
            };
            for l in &mut partes {
                let n = l.len();
                if n < 3 {
                    continue;
                }
                for k in 0..n {
                    l[k].velocidad = self.velocidad(l[(k + n - 1) % n].lado, l[k].lado)?;
                }
            }
            lazos.extend(partes.into_iter().map(|l| (cuando, l)));
        }
        Some(())
    }

    fn proximo(&self, lazo: &[Tramo], ahora: f64, limite: f64) -> (f64, Option<Suceso>) {
        let n = lazo.len();
        let mut mejor = (limite, None);
        for k in 0..n {
            let (t, otra) = (&lazo[k], lazo[(k + 1) % n].velocidad);
            let normal = self.normal(t.lado);
            let largo_en = [-normal[1], normal[0]];
            let largo = punto(
                [t.puntas[1][0] - t.puntas[0][0], t.puntas[1][1] - t.puntas[0][1]],
                largo_en,
            );
            let crece = punto([otra[0] - t.velocidad[0], otra[1] - t.velocidad[1]], largo_en);
            if crece < 0.0 {
                let cuando = ahora + largo.max(0.0) / -crece;
                if cuando < mejor.0 {
                    mejor = (cuando, Some(Suceso::SeAgota(k)));
                }
            }
            let anterior = self.normal(lazo[(k + n - 1) % n].lado);
            // Solo las esquinas salientes pueden chocar con un lado que no es vecino.
            if anterior[0] * normal[1] - anterior[1] * normal[0] <= 1e-11 {
                continue;
            }
            for m in 2..n - 1 {
                let m = (k + m) % n;
                let (l, fin) = (&lazo[m], lazo[(m + 1) % n].velocidad);
                let nm = self.normal(l.lado);
                let separados = punto(nm, t.puntas[0]) + self.rectas[l.lado][2] - ahora;
                let acerca = 1.0 - punto(nm, t.velocidad);
                if separados < -1e-9 || acerca <= 0.0 {
                    continue;
                }
                let dt = separados.max(0.0) / acerca;
                if ahora + dt >= mejor.0 {
                    continue;
                }
                let p = suma(t.puntas[0], t.velocidad, dt);
                let (a, b) = (suma(l.puntas[0], l.velocidad, dt), suma(l.puntas[1], fin, dt));
                let eje = [-nm[1], nm[0]];
                let (s, sa, sb) = (punto(p, eje), punto(a, eje), punto(b, eje));
                if s >= sa - 1e-9 && s <= sb + 1e-9 {
                    mejor = (ahora + dt, Some(Suceso::Alcanza(k, m)));
                }
            }
        }
        mejor
    }
}

/// Reparto de una zona entre un polígono y el talud de cada uno de sus lados.
pub struct Distancias {
    pub(crate) celdas: Vec<Celda>,
    rectas: Vec<[f64; 3]>,
    rincones: BTreeSet<[usize; 2]>,
    /// Entre cuánto y cuánto se aparta la obra de su cota, si cada vértice tiene la suya.
    pub(crate) rango: Option<[f64; 2]>,
}

impl Distancias {
    /// `v`: polígono simple antihorario, sin vértices de más. Falla si la forma es degenerada.
    pub(crate) fn nuevas(v: &[Lugar], zona: [f64; 4]) -> Option<Self> {
        // Lados enfrentados justo en paralelo se tocan enteros al mismo tiempo. Girarlos apenas
        // ordena esos sucesos; el error queda muy por debajo del milímetro.
        [0.0, 1e-9, 1e-8, 1e-7, 1e-6]
            .into_iter()
            .find_map(|giro| Self::intentar(v, zona, giro))
    }

    fn intentar(v: &[Lugar], zona: [f64; 4], giro: f64) -> Option<Self> {
        let n = v.len();
        let mut todo = v.to_vec();
        todo.extend([[zona[0], zona[1]], [zona[2], zona[3]]]);
        let c = caja(&todo);
        let limite = (c[2] - c[0]).hypot(c[3] - c[1]) + 1.0;
        // Dos lados seguidos en línea son la misma recta, desde donde empieza hasta donde termina.
        let sigue = |i: usize| {
            let (a, b, c) = (v[(i + n - 1) % n], v[i % n], v[(i + 1) % n]);
            let largo = (c[0] - a[0]).hypot(c[1] - a[1]);
            doble_area(&[a, b, c]).abs() <= 1e-9 * largo.max(1.0)
        };
        let comienzo = |i: usize| (0..n).map(|k| (i + n - k) % n).find(|k| !sigue(*k)).unwrap_or(i);
        let rectas: Vec<[f64; 3]> = (0..n)
            .map(|i| {
                let fin = (1..=n).map(|k| (i + k) % n).find(|k| !sigue(*k)).unwrap_or(i);
                let i = comienzo(i);
                let (a, b) = (v[i], v[fin]);
                let l = (b[0] - a[0]).hypot(b[1] - a[1]);
                // Un giro distinto para cada lado, siempre el mismo.
                let g = giro * (((i as f64 + 1.0) * 0.618_033_988_75).fract() - 0.5);
                let (x, y) = ((b[1] - a[1]) / l, (a[0] - b[0]) / l);
                let (x, y) = (x - g * y, y + g * x);
                let medio = [f64::midpoint(a[0], b[0]), f64::midpoint(a[1], b[1])];
                [x, y, -x * medio[0] - y * medio[1]]
            })
            .collect();
        let mut f = Frente {
            rectas,
            celdas: Vec::new(),
            rincones: BTreeSet::new(),
        };
        let esquina = |i: usize| -> Option<Lugar> {
            if giro == 0.0 {
                return Some(v[i % n]);
            }
            if sigue(i) {
                let (p, r) = (v[i % n], f.rectas[i % n]);
                return Some(suma(p, [r[0], r[1]], -plano_en(&r, p[0], p[1])));
            }
            let (p, q) = (f.rectas[(i + n - 1) % n], f.rectas[i % n]);
            let det = p[0] * q[1] - p[1] * q[0];
            (det.abs() > 1e-11).then(|| [(p[1] * q[2] - q[1] * p[2]) / det, (q[0] * p[2] - p[0] * q[2]) / det])
        };
        let inicial = (0..n)
            .map(|i| {
                Some(Tramo {
                    lado: i,
                    desde: 0.0,
                    puntas: [esquina(i)?, esquina(i + 1)?],
                    velocidad: f.velocidad((i + n - 1) % n, i)?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        f.avanzar(inicial, limite)?;

        let marco = [
            [zona[0], zona[1]],
            [zona[2], zona[1]],
            [zona[2], zona[3]],
            [zona[0], zona[3]],
        ];
        let mut celdas: Vec<Celda> = Vec::new();
        let mut area = 0.0;
        let afuera = f.celdas.iter().map(|(i, v)| (v.clone(), f.rectas[*i], Some(*i)));
        let adentro = interior(v).into_iter().map(|v| (v, [0.0; 3], None));
        for (poligono, distancia, lado) in afuera.chain(adentro) {
            if doble_area(&poligono) < -1e-6 {
                return None;
            }
            let mut poligono = en_convexo(&poligono, &marco);
            // Un lado que se agota deja dos vértices casi iguales, y entre ellos una recta sin rumbo.
            poligono.dedup_by(|a, b| casi_iguales(*a, *b));
            while poligono.len() > 1 && casi_iguales(poligono[0], poligono[poligono.len() - 1]) {
                poligono.pop();
            }
            if vacia(&poligono) {
                continue;
            }
            area += doble_area(&poligono) / 2.0;
            celdas.push(Celda {
                caja: caja(&poligono),
                poligono,
                distancia,
                lado,
                desvio: [0.0; 3],
                otras: Vec::new(),
            });
        }
        // La comprobación que vale para cualquier forma: cubrir todo, una sola vez.
        let zona = (zona[2] - zona[0]) * (zona[3] - zona[1]);
        ((area - zona).abs() < 1e-6 * zona.max(1.0)).then_some(Self {
            celdas,
            rectas: f.rectas,
            rincones: f.rincones,
            rango: None,
        })
    }

    /// Toda la obra sigue un plano, que dice cuánto se aparta de su cota.
    pub(crate) fn inclinar(&mut self, plano: [f64; 3]) {
        for c in &mut self.celdas {
            c.desvio = plano;
        }
    }

    /// Cada vértice de `v` se aparta lo que dice `z`.
    ///
    /// Adentro la obra va por triángulos. Afuera cada talud sale a escuadra de su lado con la altura
    /// que tiene ahí, y en las puntas gira con la del vértice.
    pub(crate) fn por_vertice(&mut self, v: &[Lugar], z: &[f64]) {
        let n = v.len();
        let mas_cerca = |p: Lugar| {
            let d = |i: &usize| (v[*i][0] - p[0]).hypot(v[*i][1] - p[1]);
            (0..n).min_by(|a, b| d(a).total_cmp(&d(b))).unwrap_or(0)
        };
        // Los tres pedazos de un lado: antes de su comienzo, enfrente y después de su final.
        let por_lado = |i: usize, poligono: &[Lugar]| -> Vec<(Vec<Lugar>, [f64; 3])> {
            let j = (i + 1) % n;
            let (a, b, r) = (v[i], v[j], self.rectas[i]);
            let eje = [-r[1], r[0]];
            let (sa, sb) = (punto(a, eje), punto(b, eje));
            let g = (z[j] - z[i]) / (sb - sa);
            let [resto, antes] = dividir(poligono, |p| punto([p[0], p[1]], eje) - sa);
            let [frente, despues] = dividir(&resto, |p| sb - punto([p[0], p[1]], eje));
            [
                (antes, [0.0, 0.0, z[i]]),
                (frente, [g * eje[0], g * eje[1], z[i] - g * sa]),
                (despues, [0.0, 0.0, z[j]]),
            ]
            .into_iter()
            .filter(|(v, _)| !vacia(v))
            .collect()
        };
        let mut celdas = Vec::new();
        for c in &self.celdas {
            let Some(i) = c.lado else {
                let t: Vec<[f64; 3]> = (c.poligono.iter()).map(|p| [p[0], p[1], z[mas_cerca(*p)]]).collect();
                celdas.push(Celda {
                    desvio: por_tres(&t),
                    poligono: c.poligono.clone(),
                    otras: Vec::new(),
                    ..*c
                });
                continue;
            };
            let vecinos: Vec<usize> = (self.rincones.iter())
                .filter_map(|[a, b]| (*a == i).then_some(*b).or((*b == i).then_some(*a)))
                .collect();
            for (poligono, desvio) in por_lado(i, &c.poligono) {
                let mut partes = vec![(poligono, Vec::new())];
                for j in &vecinos {
                    let mut nuevas = Vec::new();
                    let (d, e) = (c.distancia, self.rectas[*j]);
                    for (p, otras) in partes {
                        // Más cerca que el dueño de la zona, el otro lado ya no está enfrente.
                        let [vale, no] = dividir(&p, |q| plano_en(&e, q[0], q[1]) - plano_en(&d, q[0], q[1]));
                        if !vacia(&no) {
                            nuevas.push((no, otras.clone()));
                        }
                        if vacia(&vale) {
                            continue;
                        }
                        for (p, desvio) in por_lado(*j, &vale) {
                            let mut otras: Vec<_> = otras.clone();
                            otras.push((*j, e, desvio));
                            nuevas.push((p, otras));
                        }
                    }
                    partes = nuevas;
                }
                celdas.extend(partes.into_iter().map(|(poligono, otras)| Celda {
                    caja: caja(&poligono),
                    poligono,
                    desvio,
                    otras,
                    ..*c
                }));
            }
        }
        self.celdas = celdas;
        self.rango = Some(z.iter().fold([f64::MAX, f64::MIN], |[a, b], z| [a.min(*z), b.max(*z)]));
    }

    /// Donde cambia la pendiente adentro de una plataforma con una cota por vértice.
    pub(crate) fn quiebres(&self) -> Vec<[Lugar; 2]> {
        let adentro: Vec<&Celda> = self.celdas.iter().filter(|c| c.lado.is_none()).collect();
        let mut salida = Vec::new();
        for (i, a) in adentro.iter().enumerate().filter(|_| self.rango.is_some()) {
            for k in 0..a.poligono.len() {
                let (p, q) = (a.poligono[k], a.poligono[(k + 1) % a.poligono.len()]);
                let toca = |c: &&&Celda| [p, q].iter().all(|v| c.poligono.iter().any(|u| casi_iguales(*u, *v)));
                let vecina = adentro[i + 1..].iter().find(toca);
                let gira = |c: &Celda| (0..2).any(|k| (c.desvio[k] - a.desvio[k]).abs() > 1e-6);
                if vecina.is_some_and(|c| gira(c)) {
                    salida.push([p, q]);
                }
            }
        }
        salida
    }

    /// Distancia en inglete; 0 adentro. `None` fuera de la zona.
    pub fn en(&self, p: Lugar) -> Option<f64> {
        self.celda(p).map(|c| c.en(p[0], p[1]))
    }

    pub(crate) fn celda(&self, p: Lugar) -> Option<&Celda> {
        let q = [p[0], p[1], p[0], p[1]];
        self.celdas.iter().filter(|c| se_tocan(&c.caja, &q)).find(|c| {
            let v = &c.poligono;
            (0..v.len()).all(|i| {
                let (a, b) = (v[i], v[(i + 1) % v.len()]);
                let l = (b[0] - a[0]).hypot(b[1] - a[1]);
                (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) >= -1e-7 * l
            })
        })
    }
}

/// Plano que pasa por los tres primeros puntos.
fn por_tres(t: &[[f64; 3]]) -> [f64; 3] {
    let [a, b, c, ..] = t else { return [0.0; 3] };
    let (u, w) = (
        [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
        [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
    );
    let det = u[0] * w[1] - u[1] * w[0];
    if det == 0.0 {
        return [0.0, 0.0, a[2]];
    }
    let (gx, gy) = ((u[2] * w[1] - u[1] * w[2]) / det, (u[0] * w[2] - u[2] * w[0]) / det);
    [gx, gy, a[2] - gx * a[0] - gy * a[1]]
}

/// Triángulos del polígono.
pub(crate) fn interior(v: &[Lugar]) -> Vec<Vec<Lugar>> {
    let mut malla = ConstrainedDelaunayTriangulation::<Point2<f64>>::new();
    let nudos: Vec<FixedVertexHandle> = v
        .iter()
        .filter_map(|p| malla.insert(Point2::new(p[0], p[1])).ok())
        .collect();
    for i in 0..nudos.len() {
        let (a, b) = (nudos[i], nudos[(i + 1) % nudos.len()]);
        if a != b && malla.can_add_constraint(a, b) {
            malla.add_constraint(a, b);
        }
    }
    malla
        .inner_faces()
        .filter(|f| {
            let c = f.center();
            dentro(v, [c.x, c.y])
        })
        .map(|f| f.positions().map(|p| [p.x, p.y]).to_vec())
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    /// Estrellas al azar, con y sin giro de los lados: todo punto cae en alguna celda.
    #[test]
    fn no_quedan_huecos() {
        for s in 0..200_u64 {
            let mut e = s * 7919 + 13;
            let mut azar = || {
                e = e
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                (e >> 40) as f64 / f64::from(1_u32 << 24)
            };
            let n = 5 + s as i32 % 8;
            let v: Vec<Lugar> = (0..n)
                .map(|k| {
                    let g = (f64::from(k) + 0.6 * azar()) / f64::from(n) * std::f64::consts::TAU;
                    let r = 8.0 + 22.0 * azar();
                    [r * g.cos(), r * g.sin()]
                })
                .collect();
            for giro in [0.0, 1e-6] {
                let d = Distancias::intentar(&v, [-101.0, -101.0, 101.0, 101.0], giro).unwrap();
                for i in 0..2500 {
                    let p = [f64::from(i / 50) * 4.0 - 99.03, f64::from(i % 50) * 4.0 - 99.07];
                    assert!(d.en(p).is_some(), "{s} {giro} {p:?}");
                }
            }
        }
    }
}

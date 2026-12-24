// SPDX-License-Identifier: GPL-3.0-or-later
//! Lotes que comparten sus linderos.
//!
//! Los lotes no guardan coordenadas sino vértices de una lista común. Un lindero es el mismo para los dos
//! vecinos: moverlo cambia a los dos y la suma de las superficies no se altera nunca.
//! `x = este`, `y = norte`, en metros.
#![forbid(unsafe_code)]

mod lotear;

pub use lotear::{Loteo, Pedido, Reparto};

pub type Lugar = [f64; 2];

/// Más cerca que esto, dos vértices son el mismo: medio milímetro.
const MISMO: f64 = 5e-4;
/// Seno del giro que todavía se toma como seguir derecho.
const DERECHO: f64 = 1e-6;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Red {
    pub vertices: Vec<Lugar>,
    /// Cada uno en sentido contrario al reloj, sin repetir el primero.
    pub lotes: Vec<Vec<usize>>,
}

/// Un lado recto de un lote, con el mismo vecino en todo su largo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lado {
    pub desde: Lugar,
    pub hasta: Lugar,
    /// Lugares de las dos puntas en la lista de vértices.
    pub vertices: [usize; 2],
    /// Lote con el que linda. Nada, si da para afuera.
    pub vecino: Option<usize>,
}

impl Lado {
    pub fn largo(&self) -> f64 {
        distancia(self.desde, self.hasta)
    }
}

/// Fuera del rectángulo que ocupa el lindero: descarta sin hacer cuentas.
fn lejos(a: Lugar, b: Lugar, p: Lugar, cerca: f64) -> bool {
    (0..2).any(|k| p[k] < a[k].min(b[k]) - cerca || p[k] > a[k].max(b[k]) + cerca)
}

fn distancia(a: Lugar, b: Lugar) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// Doble del área del triángulo: positiva si `c` queda a la izquierda de ir de `a` a `b`.
fn cruz(a: Lugar, b: Lugar, c: Lugar) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Cuánto se aparta `c` de la recta de `a` a `b`, hacia la izquierda.
fn desvio(a: Lugar, b: Lugar, c: Lugar) -> f64 {
    cruz(a, b, c) / distancia(a, b).max(f64::MIN_POSITIVE)
}

fn entre(a: Lugar, b: Lugar, k: f64) -> Lugar {
    [a[0] + k * (b[0] - a[0]), a[1] + k * (b[1] - a[1])]
}

/// Área con signo, positiva en sentido contrario al reloj.
pub fn area(v: &[Lugar]) -> f64 {
    let Some(o) = v.first() else { return 0.0 };
    // Desde un vértice y no desde el origen: con coordenadas grandes se perderían cifras.
    v.windows(2).map(|w| cruz(*o, w[0], w[1])).sum::<f64>() / 2.0
}

/// Dos segmentos que se cortan por dentro. Tocarse en una punta no cuenta.
fn se_cortan(a: Lugar, b: Lugar, c: Lugar, d: Lugar) -> bool {
    let lejos = |v: f64| if v.abs() < MISMO { 0.0 } else { v };
    let (p, q) = (lejos(desvio(a, b, c)), lejos(desvio(a, b, d)));
    let (r, s) = (lejos(desvio(c, d, a)), lejos(desvio(c, d, b)));
    p * q < 0.0 && r * s < 0.0
}

/// Si el lugar está adentro, sin contar el borde.
fn adentro(v: &[Lugar], p: Lugar) -> bool {
    let mut si = false;
    for (i, b) in v.iter().enumerate() {
        let a = v[(i + v.len() - 1) % v.len()];
        let k = (p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1]);
        let largo = distancia(a, *b).max(f64::MIN_POSITIVE);
        if desvio(a, *b, p).abs() < MISMO && k > -MISMO * largo && k < largo * (largo + MISMO) {
            return false;
        }
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
            si = !si;
        }
    }
    si
}

/// Un lugar adentro del polígono, lejos del borde.
pub fn centro(v: &[Lugar]) -> Lugar {
    let n = v.len();
    let mut mejor = (0.0, v.first().copied().unwrap_or_default());
    let mut probar = |p: Lugar| {
        if adentro(v, p) {
            let borde = |i: usize| {
                let (a, b) = (v[i], v[(i + 1) % n]);
                let l = distancia(a, b).max(f64::MIN_POSITIVE);
                let k = ((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / (l * l);
                distancia(p, entre(a, b, k.clamp(0.0, 1.0)))
            };
            let d = (0..n).map(borde).fold(f64::MAX, f64::min);
            // El baricentro va primero: otro lugar tiene que ser bastante mejor.
            if d > mejor.0 * 1.2 {
                mejor = (d, p);
            }
        }
    };
    let a = area(v);
    if a.abs() > 0.0 {
        let o = v[0];
        let mut c = [0.0; 2];
        for w in v.windows(2) {
            let k = cruz(o, w[0], w[1]) / (6.0 * a);
            for (i, c) in c.iter_mut().enumerate() {
                *c += k * (w[0][i] + w[1][i] - 2.0 * o[i]);
            }
        }
        probar([o[0] + c[0], o[1] + c[1]]);
    }
    let caja = |i: usize| (v.iter()).fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q[i]), b.max(q[i])));
    let ((x0, x1), (y0, y1)) = (caja(0), caja(1));
    for i in 1..12 {
        for j in 1..12 {
            let k = |n: i32| f64::from(n) / 12.0;
            probar([x0 + (x1 - x0) * k(i), y0 + (y1 - y0) * k(j)]);
        }
    }
    mejor.1
}

/// El polígono en triángulos, cortando orejas. Para dibujarlo relleno.
pub fn triangulos(v: &[Lugar]) -> Vec<[Lugar; 3]> {
    let mut v = v.to_vec();
    if area(&v) < 0.0 {
        v.reverse();
    }
    let mut salida = Vec::with_capacity(v.len());
    while v.len() > 3 {
        let n = v.len();
        let esquina = |i: usize| [v[(i + n - 1) % n], v[i], v[(i + 1) % n]];
        let oreja = (0..n).find(|i| {
            let [a, b, c] = esquina(*i);
            cruz(a, b, c) > 0.0 && !v.iter().any(|q| adentro(&[a, b, c], *q))
        });
        let recto = || (0..n).find(|i| matches!(esquina(*i), [a, b, c] if cruz(a, b, c).abs() < 1e-9));
        let Some(i) = oreja.or_else(recto) else { return salida };
        salida.push(esquina(i));
        v.remove(i);
    }
    salida.extend(v.first_chunk::<3>().copied());
    salida
}

impl Red {
    pub fn poligono(&self, lote: usize) -> Vec<Lugar> {
        self.lotes.get(lote).map_or_else(Vec::new, |l| {
            l.iter().filter_map(|i| self.vertices.get(*i).copied()).collect()
        })
    }

    pub fn area(&self, lote: usize) -> f64 {
        area(&self.poligono(lote))
    }

    /// El lote que tiene adentro ese lugar.
    pub fn en(&self, p: Lugar) -> Option<usize> {
        (0..self.lotes.len()).find(|i| adentro(&self.poligono(*i), p))
    }

    pub fn total(&self) -> f64 {
        (0..self.lotes.len()).map(|i| self.area(i)).sum()
    }

    pub fn perimetro(&self, lote: usize) -> f64 {
        let v = self.poligono(lote);
        (0..v.len()).map(|i| distancia(v[i], v[(i + 1) % v.len()])).sum()
    }

    /// Lote del otro lado de un lindero. El vecino lo recorre al revés.
    fn vecino(&self, a: usize, b: usize) -> Option<usize> {
        (self.lotes.iter()).position(|l| (0..l.len()).any(|i| l[i] == b && l[(i + 1) % l.len()] == a))
    }

    /// Los lados, uniendo los tramos que siguen derecho y tienen el mismo vecino.
    pub fn lados(&self, lote: usize) -> Vec<Lado> {
        let Some(l) = self.lotes.get(lote) else {
            return Vec::new();
        };
        let mut v: Vec<Lado> = Vec::with_capacity(l.len());
        let sigue = |a: &Lado, b: &Lado| {
            a.vecino == b.vecino && desvio(a.desde, a.hasta, b.hasta).abs() < MISMO.max(DERECHO * b.largo())
        };
        for (i, a) in l.iter().enumerate() {
            let b = l[(i + 1) % l.len()];
            let lado = Lado {
                desde: self.vertices[*a],
                hasta: self.vertices[b],
                vertices: [*a, b],
                vecino: self.vecino(*a, b),
            };
            match v.last_mut() {
                Some(u) if sigue(u, &lado) => (u.hasta, u.vertices[1]) = (lado.hasta, b),
                _ => v.push(lado),
            }
        }
        if v.len() > 3
            && let (Some(ultimo), Some(primero)) = (v.last().copied(), v.first().copied())
            && sigue(&ultimo, &primero)
        {
            (v[0].desde, v[0].vertices[0]) = (ultimo.desde, ultimo.vertices[0]);
            v.pop();
        }
        v
    }

    /// Linderos y bordes, cada uno una sola vez.
    pub fn bordes(&self) -> Vec<[usize; 2]> {
        let mut v: Vec<[usize; 2]> = (self.lotes.iter())
            .flat_map(|l| (0..l.len()).map(|i| [l[i], l[(i + 1) % l.len()]]))
            .map(|[a, b]| [a.min(b), a.max(b)])
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Que cada lote sea un polígono sano y que ninguno pise a otro. Hace falta al abrir un archivo.
    pub fn revisar(&self) -> Result<(), String> {
        if !self.vertices.iter().flatten().all(|c| c.is_finite()) {
            return Err("Un lote tiene una coordenada que no sirve.".to_owned());
        }
        for (i, l) in self.lotes.iter().enumerate() {
            let mut unicos = l.clone();
            unicos.sort_unstable();
            unicos.dedup();
            if l.len() < 3 || unicos.len() != l.len() || l.iter().any(|v| *v >= self.vertices.len()) {
                return Err(format!("El lote {} no es un polígono.", i + 1));
            }
            if self.area(i) < 0.01 {
                return Err("Un lote se queda sin superficie.".to_owned());
            }
        }
        let bordes = self.bordes();
        for (i, [a, b]) in bordes.iter().enumerate() {
            let [a, b] = [*a, *b].map(|k| self.vertices[k]);
            if distancia(a, b) < MISMO {
                return Err("Dos vértices de un lote están en el mismo lugar.".to_owned());
            }
            for [c, d] in &bordes[..i] {
                let [c, d] = [*c, *d].map(|k| self.vertices[k]);
                let aparte = (0..2).any(|k| a[k].max(b[k]) < c[k].min(d[k]) || c[k].max(d[k]) < a[k].min(b[k]));
                if !aparte && se_cortan(a, b, c, d) {
                    return Err("Los linderos se cruzan.".to_owned());
                }
            }
        }
        // Sin cruces, dos lotes se pisan solo si uno tiene adentro un vértice, o el centro, del otro.
        let poligonos: Vec<Vec<Lugar>> = (0..self.lotes.len()).map(|i| self.poligono(i)).collect();
        let centros: Vec<Lugar> = poligonos.iter().map(|p| centro(p)).collect();
        let caja = |p: &Vec<Lugar>| {
            p.iter().fold([[f64::MAX; 2], [f64::MIN; 2]], |[a, b], q| {
                [[a[0].min(q[0]), a[1].min(q[1])], [b[0].max(q[0]), b[1].max(q[1])]]
            })
        };
        let cajas: Vec<[Lugar; 2]> = poligonos.iter().map(caja).collect();
        let aparte = |i: usize, j: usize| {
            let ([a, b], [c, d]) = (cajas[i], cajas[j]);
            (0..2).any(|k| b[k] < c[k] || d[k] < a[k])
        };
        for (i, p) in poligonos.iter().enumerate() {
            let pisa = (0..poligonos.len()).any(|j| {
                j != i && !aparte(i, j) && (adentro(p, centros[j]) || poligonos[j].iter().any(|q| adentro(p, *q)))
            });
            if pisa {
                return Err("Dos lotes se superponen.".to_owned());
            }
        }
        Ok(())
    }

    /// Hace el cambio en una copia y lo acepta solo si queda todo sano.
    fn probar<T>(&mut self, cambio: impl FnOnce(&mut Self) -> Result<T, String>) -> Result<T, String> {
        let mut r = self.clone();
        let salida = cambio(&mut r)?;
        r.revisar()?;
        *self = r;
        Ok(salida)
    }

    /// Terreno nuevo. Los vértices que caen sobre otro ya cargado lo comparten.
    pub fn agregar(&mut self, v: &[Lugar]) -> Result<usize, String> {
        self.probar(|r| Ok(r.sumar(v, MISMO)))
    }

    /// Muchos terrenos que vienen de otro programa. Los que se cruzan o se pisan con los anteriores quedan afuera.
    ///
    /// `cerca` es la distancia a la que dos vértices son el mismo. Devuelve cuáles entraron, en orden.
    pub fn agregar_todos(&mut self, v: &[Vec<Lugar>], cerca: f64) -> Vec<usize> {
        // Probar de a uno sería revisar todo cada vez: se prueban juntos y, si algo falla, por mitades.
        let mut entraron = Vec::new();
        let mut pila = Vec::from([(0, v.len())]);
        // Si casi todos se pisan, no son lotes: no vale la pena seguir probando.
        for _ in 0..300 {
            let Some((a, b)) = pila.pop().filter(|(a, b)| a < b) else {
                break;
            };
            let todos = self.probar(|red| {
                for p in &v[a..b] {
                    red.sumar(p, cerca.max(MISMO));
                }
                Ok(())
            });
            if todos.is_ok() {
                entraron.extend(a..b);
            } else if b - a > 1 {
                let medio = usize::midpoint(a, b);
                pila.extend([(medio, b), (a, medio)]);
            }
        }
        entraron
    }

    fn sumar(&mut self, v: &[Lugar], cerca: f64) -> usize {
        let mut lote: Vec<usize> = Vec::with_capacity(v.len());
        for p in v {
            let i = self.vertice_en(*p, cerca);
            if lote.last() != Some(&i) {
                lote.push(i);
            }
        }
        if lote.len() > 1 && lote.first() == lote.last() {
            lote.pop();
        }
        if area(v) < 0.0 {
            lote.reverse();
        }
        self.lotes.push(lote);
        // Un vecino que ya estaba puede tener vértices sobre el borde del nuevo.
        let k = self.lotes.len() - 1;
        let mut i = 0;
        while i < self.lotes[k].len() {
            let l = &self.lotes[k];
            let (a, b) = (l[i], l[(i + 1) % l.len()]);
            match self.sobre(a, b, cerca) {
                Some(m) if !l.contains(&m) => self.lotes[k].insert(i + 1, m),
                _ => i += 1,
            }
        }
        k
    }

    /// Un vértice que está sobre el lindero, el más cercano a su comienzo.
    fn sobre(&self, a: usize, b: usize, cerca: f64) -> Option<usize> {
        let (p, q) = (self.vertices[a], self.vertices[b]);
        let largo = distancia(p, q);
        (self.vertices.iter().enumerate())
            .filter(|(i, v)| *i != a && *i != b && !lejos(p, q, **v, cerca) && desvio(p, q, **v).abs() < cerca)
            .map(|(i, v)| {
                let k = ((v[0] - p[0]) * (q[0] - p[0]) + (v[1] - p[1]) * (q[1] - p[1])) / largo;
                (k, i)
            })
            .filter(|(k, _)| *k > cerca && *k < largo - cerca)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, i)| i)
    }

    /// El vértice de ese lugar: uno que ya está, o uno nuevo, metido en los linderos por donde pasa.
    fn vertice_en(&mut self, p: Lugar, cerca: f64) -> usize {
        if let Some(i) = self.vertices.iter().position(|v| distancia(*v, p) < cerca) {
            return i;
        }
        let nuevo = self.vertices.len();
        self.vertices.push(p);
        for l in &mut self.lotes {
            let toca = (0..l.len()).find(|i| {
                let (a, b) = (self.vertices[l[*i]], self.vertices[l[(i + 1) % l.len()]]);
                if lejos(a, b, p, cerca) {
                    return false;
                }
                let largo = distancia(a, b);
                let k = ((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / largo;
                desvio(a, b, p).abs() < cerca && k > 0.0 && k < largo
            });
            if let Some(i) = toca {
                l.insert(i + 1, nuevo);
            }
        }
        nuevo
    }

    /// Divide un lote por la recta que pasa por `a` y `b`. Si la recta lo atraviesa más de una vez, corta donde pasa
    /// el segmento. El lote conserva lo que queda a la izquierda, y lo demás es un lote nuevo, el último.
    pub fn cortar(&mut self, lote: usize, a: Lugar, b: Lugar) -> Result<usize, String> {
        self.probar(|r| r.partir(lote, a, b))
    }

    fn partir(&mut self, lote: usize, a: Lugar, b: Lugar) -> Result<usize, String> {
        let v = self.poligono(lote);
        let largo = distancia(a, b);
        if v.len() < 3 || largo < MISMO {
            return Err("La línea de corte no tiene largo.".to_owned());
        }
        // Dónde corta la recta al borde, medido desde `a`.
        let mut pasa: Vec<(f64, Lugar)> = Vec::new();
        for (i, p) in v.iter().enumerate() {
            let q = v[(i + 1) % v.len()];
            let [d, e] = [desvio(a, b, *p), desvio(a, b, q)].map(|d| if d.abs() < MISMO { 0.0 } else { d });
            let lugar = if d == 0.0 {
                *p
            } else if d * e < 0.0 {
                entre(*p, q, d / (d - e))
            } else {
                continue;
            };
            let k = ((lugar[0] - a[0]) * (b[0] - a[0]) + (lugar[1] - a[1]) * (b[1] - a[1])) / largo;
            pasa.push((k, lugar));
        }
        pasa.sort_by(|a, b| a.0.total_cmp(&b.0));
        // De los pedazos que van por adentro, el que más comparte con el segmento, o el más cercano.
        let comun = |w: &[(f64, Lugar)]| w[1].0.min(largo) - w[0].0.max(0.0);
        let tramo = (pasa.windows(2))
            .filter(|w| w[1].0 - w[0].0 > MISMO && adentro(&v, entre(w[0].1, w[1].1, 0.5)))
            .max_by(|p, q| comun(p).total_cmp(&comun(q)));
        let Some(&[(_, p), (_, q)]) = tramo.and_then(|w| w.first_chunk::<2>()) else {
            return Err("La línea no atraviesa el lote.".to_owned());
        };
        let (i, j) = (self.vertice_en(p, MISMO), self.vertice_en(q, MISMO));
        let l = &self.lotes[lote];
        let (Some(i), Some(j)) = (l.iter().position(|v| *v == i), l.iter().position(|v| *v == j)) else {
            return Err("La línea no atraviesa el lote.".to_owned());
        };
        let camino = |desde: usize, hasta: usize| -> Vec<usize> {
            let n = (hasta + l.len() - desde) % l.len();
            (0..=n).map(|k| l[(desde + k) % l.len()]).collect()
        };
        // Yendo de `p` a `q` por el corte, a la izquierda queda lo que vuelve de `q` a `p` por el borde.
        let (izquierda, derecha) = (camino(j, i), camino(i, j));
        self.lotes[lote] = izquierda;
        self.lotes.push(derecha);
        Ok(self.lotes.len() - 1)
    }

    /// Une dos lotes vecinos. Queda el primero; el segundo se va de la lista.
    pub fn unir(&mut self, a: usize, b: usize) -> Result<(), String> {
        self.probar(|r| {
            let (Some(p), Some(q)) = (r.lotes.get(a).cloned(), r.lotes.get(b).cloned()) else {
                return Err("Ese lote no está.".to_owned());
            };
            let comun = |i: usize| {
                let (u, v) = (p[i % p.len()], p[(i + 1) % p.len()]);
                (0..q.len()).any(|j| q[j] == v && q[(j + 1) % q.len()] == u)
            };
            // Donde empieza y termina lo que comparten.
            let empieza: Vec<usize> = (0..p.len()).filter(|i| comun(*i) && !comun(i + p.len() - 1)).collect();
            let [desde] = empieza[..] else {
                return Err(if a == b || empieza.is_empty() {
                    "Los dos lotes no son vecinos.".to_owned()
                } else {
                    "Los dos lotes encierran a otro entre ellos.".to_owned()
                });
            };
            let n = (0..p.len()).take_while(|k| comun(desde + k)).count();
            let mut nuevo: Vec<usize> = (n..=p.len()).map(|k| p[(desde + k) % p.len()]).collect();
            let Some(i) = q.iter().position(|v| *v == p[desde]) else {
                return Err("Los dos lotes no son vecinos.".to_owned());
            };
            nuevo.extend((1..q.len() - n).map(|k| q[(i + k) % q.len()]));
            r.lotes[a] = nuevo;
            r.lotes.remove(b);
            r.limpiar();
            Ok(())
        })
    }

    pub fn borrar(&mut self, lote: usize) {
        if lote < self.lotes.len() {
            self.lotes.remove(lote);
            self.limpiar();
        }
    }

    /// Vértices vecinos de uno, por cualquier lindero.
    fn alrededor(&self, i: usize) -> Vec<usize> {
        let mut v: Vec<usize> = (self.bordes().into_iter())
            .filter_map(|[a, b]| (a == i).then_some(b).or((b == i).then_some(a)))
            .collect();
        v.sort_unstable();
        v
    }

    /// Saca los vértices que ya no usa nadie y los que quedaron en medio de un lado recto.
    fn limpiar(&mut self) {
        for i in 0..self.vertices.len() {
            if let [a, b] = self.alrededor(i)[..]
                && desvio(self.vertices[a], self.vertices[b], self.vertices[i]).abs() < MISMO
                && self.lotes.iter().all(|l| l.len() > 3 || !l.contains(&i))
            {
                self.lotes.iter_mut().for_each(|l| l.retain(|v| *v != i));
            }
        }
        let mut lugar = vec![usize::MAX; self.vertices.len()];
        let mut quedan = Vec::new();
        for v in self.lotes.iter_mut().flatten() {
            if lugar[*v] == usize::MAX {
                lugar[*v] = quedan.len();
                quedan.push(self.vertices[*v]);
            }
            *v = lugar[*v];
        }
        self.vertices = quedan;
    }

    /// Mueve un vértice, y con él a todos los lotes que lo usan.
    pub fn mover(&mut self, vertice: usize, a: Lugar) -> Result<(), String> {
        self.probar(|r| {
            *r.vertices.get_mut(vertice).ok_or("Ese vértice no está.")? = a;
            Ok(())
        })
    }

    /// Agrega un vértice en el medio de un lindero y lo lleva a ese lugar.
    pub fn quebrar(&mut self, [a, b]: [usize; 2], hasta: Lugar) -> Result<(), String> {
        self.probar(|r| {
            let nuevo = r.vertices.len();
            r.vertices.push(hasta);
            for l in &mut r.lotes {
                let n = l.len();
                let par = |i: &usize| [l[*i], l[(i + 1) % n]];
                if let Some(i) = (0..n).find(|i| par(i) == [a, b] || par(i) == [b, a]) {
                    l.insert(i + 1, nuevo);
                }
            }
            Ok(())
        })
    }

    /// Saca un vértice donde no llega ningún otro lindero: el lado pasa a ser recto.
    pub fn quitar(&mut self, vertice: usize) -> Result<(), String> {
        if self.alrededor(vertice).len() != 2 {
            return Err("En ese vértice se juntan varios linderos: no se puede sacar.".to_owned());
        }
        self.probar(|r| {
            r.lotes.iter_mut().for_each(|l| l.retain(|v| *v != vertice));
            r.limpiar();
            Ok(())
        })
    }

    /// Hasta dónde puede correr la punta `i` de un lindero: por el lado recto que sigue en cada uno de sus dos lotes.
    /// No la frenan los linderos que llegan del otro lado de esa recta.
    fn guia(&self, i: usize, otra: usize) -> Result<[Lugar; 2], String> {
        let mut puntas = Vec::new();
        for l in &self.lotes {
            let n = l.len();
            let Some(k) = l.iter().position(|v| *v == i) else {
                continue;
            };
            // Alejándose del lindero.
            let paso = if l[(k + 1) % n] == otra {
                n - 1
            } else if l[(k + n - 1) % n] == otra {
                1
            } else {
                continue;
            };
            let en = |j: usize| self.vertices[l[(k + j * paso) % n]];
            let (p, primero) = (en(0), en(1));
            let siguen = (2..n).take_while(|j| {
                desvio(p, primero, en(*j)).abs() < MISMO && distancia(p, en(*j)) > distancia(p, en(j - 1))
            });
            puntas.push(en(siguen.last().unwrap_or(1)));
        }
        let p = self.vertices[i];
        match puntas[..] {
            [a, b]
                if desvio(a, b, p).abs() < MISMO
                    && (a[0] - p[0]) * (b[0] - p[0]) + (a[1] - p[1]) * (b[1] - p[1]) < 0.0 =>
            {
                Ok([a, b])
            }
            _ => Err(
                "Ese lindero no se puede correr derecho: en una punta hay una esquina. Mové sus vértices.".to_owned(),
            ),
        }
    }

    /// Los dos extremos de un lindero corrido `d` metros hacia su izquierda, sin salir de los lados donde se apoya.
    fn corrido(&self, [a, b]: [usize; 2], d: f64) -> Result<[Lugar; 2], String> {
        let (p, q) = (self.vertices[a], self.vertices[b]);
        let en = |[g, h]: [Lugar; 2]| {
            let (u, v) = (desvio(p, q, g) - d, desvio(p, q, h) - d);
            // Se deja lugar para que el lado que queda exista.
            let k = u / (u - v);
            let margen = 2.0 * MISMO / distancia(g, h);
            (k > margen && k < 1.0 - margen)
                .then(|| entre(g, h, k))
                .ok_or("El lindero no puede correrse tanto.")
        };
        Ok([en(self.guia(a, b)?)?, en(self.guia(b, a)?)?])
    }

    /// Corre un lindero paralelo a sí mismo, hacia la izquierda de ir de `a` a `b`.
    pub fn correr(&mut self, lindero: [usize; 2], d: f64) -> Result<(), String> {
        self.probar(|r| {
            let [a, b] = lindero;
            let lugares = r.corrido(lindero, d)?;
            let habia = r.vertices.len();
            let mut puntas = [a, b];
            for (k, lugar) in lugares.into_iter().enumerate() {
                let (i, otra) = (puntas[k], puntas[1 - k]);
                let mut costados = r.alrededor(i);
                costados.retain(|k| *k != otra);
                // Si no llega nadie más y no pasa a ningún otro vértice, alcanza con moverlo.
                if let [g, h] = costados[..]
                    && distancia(r.vertices[g], lugar).max(distancia(r.vertices[h], lugar)) + MISMO
                        < distancia(r.vertices[g], r.vertices[h])
                {
                    r.vertices[i] = lugar;
                } else if distancia(r.vertices[i], lugar) >= MISMO {
                    puntas[k] = r.separar(i, otra, lugar);
                }
            }
            if r.vertices.len() > habia {
                r.limpiar();
            }
            Ok(())
        })
    }

    /// Lleva la punta `i` de un lindero a otro lugar de la recta donde se apoya, sin mover a los demás que llegan ahí.
    /// Devuelve el vértice en que termina ahora.
    fn separar(&mut self, i: usize, otra: usize, lugar: Lugar) -> usize {
        let nuevo = self.vertice_en(lugar, MISMO);
        // Los dos lotes del lindero, primero el que se achica: es el que ya pasaba por ese lugar.
        let mut suyos: Vec<&mut Vec<usize>> = (self.lotes.iter_mut())
            .filter(|l| {
                let n = l.len();
                (0..n).any(|k| [[i, otra], [otra, i]].contains(&[l[k], l[(k + 1) % n]]))
            })
            .collect();
        suyos.sort_by_key(|l| !l.contains(&nuevo));
        let [chico, grande] = &mut suyos[..] else { return nuevo };
        // Los vértices que cambian de lote, desde la punta vieja hacia la nueva.
        let mut pasan = Vec::new();
        let n = chico.len();
        let Some(k) = chico.iter().position(|v| *v == i) else {
            return nuevo;
        };
        let paso = if chico[(k + 1) % n] == otra { n - 1 } else { 1 };
        pasan.extend((0..n).map(|j| chico[(k + j * paso) % n]).take_while(|v| *v != nuevo));
        chico.retain(|v| !pasan.contains(v));
        let Some(k) = grande.iter().position(|v| *v == i) else {
            return nuevo;
        };
        pasan.push(nuevo);
        if grande[(k + 1) % grande.len()] == otra {
            grande.splice(k + 1..=k, pasan.into_iter().skip(1));
        } else {
            grande.splice(k..k, pasan.into_iter().skip(1).rev());
        }
        nuevo
    }

    /// Corre un lindero de un lote hasta que el lote mida esa superficie.
    pub fn llevar_a(&mut self, lote: usize, lindero: [usize; 2], pedida: f64) -> Result<(), String> {
        let l = self.lotes.get(lote).ok_or("Ese lote no está.")?;
        let [mut a, mut b] = lindero;
        // Con el lote a la izquierda, correr hacia la derecha lo agranda.
        if (0..l.len()).any(|i| l[i] == b && l[(i + 1) % l.len()] == a) {
            (a, b) = (b, a);
        }
        if !(0..l.len()).any(|i| l[i] == a && l[(i + 1) % l.len()] == b) {
            return Err("Ese lindero no es del lote.".to_owned());
        }
        let ahora = self.area(lote);
        let medir = |d: f64| -> Result<f64, String> {
            // Las dos puntas se mueven solas, aunque ahí lleguen otros linderos.
            let [p, q] = self.corrido([a, b], d)?;
            let franja = area(&[self.vertices[b], self.vertices[a], p, q]);
            Ok(ahora + franja)
        };
        let crece = pedida > medir(0.0)?;
        // Se abre de a poco hasta pasarse, y después se cierra.
        let signo = if crece { -1.0 } else { 1.0 };
        let pasado = |d: f64| medir(signo * d).map(|m| (m > pedida) == crece);
        let (mut menos, mut mas) = (0.0, 0.01);
        loop {
            match pasado(mas) {
                Ok(true) => break,
                Ok(false) => (menos, mas) = (mas, mas * 1.5),
                // Se acabó el lado: puede faltar un pelo o no alcanzar.
                Err(_) if mas - menos > 1e-4 => mas = f64::midpoint(menos, mas),
                Err(_) => {
                    let tope = medir(signo * menos)?;
                    return Err(format!(
                        "Corriendo ese lindero el lote llega a {} m² y no a los pedidos.",
                        format!("{tope:.2}").replace('.', ",")
                    ));
                }
            }
        }
        for _ in 0..60 {
            let d = f64::midpoint(menos, mas);
            if pasado(d)? {
                mas = d;
            } else {
                menos = d;
            }
        }
        self.correr([a, b], signo * mas)
    }
}

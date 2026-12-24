// SPDX-License-Identifier: GPL-3.0-or-later
//! Plataformas poligonales con taludes en inglete, y la superficie final que dejan (ADR 4).
//!
//! La distancia en inglete a un polígono es plana por zonas, una por lado. Cortando cada
//! triángulo del terreno por esas zonas, el terreno y la superficie final son planos en cada
//! pieza: el pie de talud y los volúmenes salen exactos, sin grilla.

use std::collections::HashMap;

use crate::inglete::{Celda, Distancias};
use crate::perfil::{Banqueta, Caida, Franja, Perfil, con_caida, nudos, plano};
use crate::recortes::{Lugar, caja, dividir, doble_area, en_convexo, se_tocan, vacia};
use crate::{Punto, Tin, dentro};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plataforma {
    /// Polígono simple, en cualquier sentido. El último vértice se une con el primero.
    pub vertices: Vec<Lugar>,
    /// Si tiene caída, la del centro.
    pub cota: f64,
    pub caida: Option<Caida>,
    /// Lo que cada vértice está por encima de `cota`. Vacío si no lleva cada uno la suya; entonces vale la caída.
    pub desniveles: Vec<f64>,
    /// Talud horizontal:vertical de corte y de relleno.
    pub talud_corte: f64,
    pub talud_relleno: f64,
    /// Obra que la rodea antes de los taludes, de adentro hacia afuera.
    pub franjas: Vec<Franja>,
    pub banqueta_corte: Option<Banqueta>,
    pub banqueta_relleno: Option<Banqueta>,
}

impl Plataforma {
    pub fn rectangulo(centro: Lugar, largo: f64, ancho: f64) -> Vec<Lugar> {
        let (a, b) = (largo / 2.0, ancho / 2.0);
        [[-a, -b], [a, -b], [a, b], [-a, b]]
            .map(|[x, y]| [centro[0] + x, centro[1] + y])
            .to_vec()
    }

    pub fn area(&self) -> f64 {
        doble_area(&self.vertices).abs() / 2.0
    }

    /// Centro del área, donde la plataforma tiene su cota.
    pub fn centro(&self) -> Lugar {
        let v = &self.vertices;
        let Some(o) = v.first().copied() else { return [0.0; 2] };
        let (mut a, mut c) = (0.0, [0.0; 2]);
        for w in v.windows(2) {
            let t = doble_area(&[o, w[0], w[1]]);
            a += t;
            for k in 0..2 {
                c[k] += t * (w[0][k] + w[1][k] - 2.0 * o[k]) / 3.0;
            }
        }
        if a == 0.0 {
            return o;
        }
        [o[0] + c[0] / a, o[1] + c[1] / a]
    }

    /// Cota de la plataforma en un lugar.
    pub fn cota_en(&self, [x, y]: Lugar) -> f64 {
        if self.por_vertice() {
            return self.cota + self.desnivel_en([x, y]);
        }
        let p = plano(self);
        self.cota + p[0] * x + p[1] * y + p[2]
    }

    /// Si cada vértice tiene su cota.
    pub fn por_vertice(&self) -> bool {
        self.desniveles.len() == self.vertices.len() && !self.vertices.is_empty()
    }

    fn desnivel_en(&self, p: Lugar) -> f64 {
        let lejos = |v: &Lugar| (v[0] - p[0]).hypot(v[1] - p[1]);
        let cerca = (self.vertices.iter().map(lejos).zip(&self.desniveles)).min_by(|a, b| a.0.total_cmp(&b.0));
        let Some((d, z)) = cerca else { return 0.0 };
        if d < 1e-6 {
            return *z;
        }
        // Una zona que alcanza justo para lo de adentro.
        let c = caja(&self.vertices);
        let celdas = self.distancias([c[0] - 0.1, c[1] - 0.1, c[2] + 0.1, c[3] + 0.1]);
        celdas
            .and_then(|c| Some(c.celda(p)?.desvio_en(p[0], p[1])))
            .unwrap_or(*z)
    }

    /// La cota más baja y la más alta de los vértices.
    pub fn cotas_de_vertices(&self) -> [f64; 2] {
        let z = self.vertices.iter().map(|v| self.cota_en(*v));
        z.fold([f64::MAX, f64::MIN], |[a, b], z| [a.min(z), b.max(z)])
    }

    /// ¿Tiene algún rincón, donde dos lados se miran?
    pub fn con_rincones(&self) -> bool {
        let (v, _) = self.esquinas();
        let n = v.len();
        (0..n).any(|k| doble_area(&[v[(k + n - 1) % n], v[k], v[(k + 1) % n]]) < 0.0)
    }

    /// Agrega un vértice en ese lugar de la lista, a la cota que ahí tiene el lado.
    pub fn insertar(&mut self, i: usize, p: Lugar) {
        if self.por_vertice() {
            let n = self.vertices.len();
            let (a, b) = ((i + n - 1) % n, i % n);
            let (d, e) = [a, b]
                .map(|k| (self.vertices[k][0] - p[0]).hypot(self.vertices[k][1] - p[1]))
                .into();
            let k = if d + e > 0.0 { d / (d + e) } else { 0.0 };
            let z = self.desniveles[a] + k * (self.desniveles[b] - self.desniveles[a]);
            self.desniveles.insert(i, z);
        }
        self.vertices.insert(i, p);
    }

    pub fn quitar(&mut self, i: usize) {
        if self.por_vertice() {
            self.desniveles.remove(i);
        }
        self.vertices.remove(i);
    }

    /// Distancia al borde y cota donde empieza la primera franja y donde termina cada una.
    pub fn perfil(&self) -> Vec<[f64; 2]> {
        nudos(self)
    }

    /// Lo que se aleja del borde la última franja, medido sobre un lado, y su cota.
    pub fn contorno(&self) -> [f64; 2] {
        nudos(self).last().copied().unwrap_or([0.0, self.cota])
    }

    /// Cotas más baja y más alta de la plataforma y sus franjas.
    pub fn cotas(&self) -> [f64; 2] {
        let z = nudos(self).into_iter().map(|n| n[1]);
        z.fold([f64::MAX, f64::MIN], |[a, b], z| [a.min(z), b.max(z)])
    }

    pub fn contiene(&self, p: Lugar) -> bool {
        dentro(&self.vertices, p)
    }

    /// Vértices en sentido antihorario y su desnivel, sin repetidos ni los que están en medio de un lado recto
    /// y a la altura que ahí tiene ese lado.
    fn esquinas(&self) -> (Vec<Lugar>, Vec<f64>) {
        let mut v = self.vertices.clone();
        let mut z = if self.por_vertice() {
            self.desniveles.clone()
        } else {
            vec![0.0; v.len()]
        };
        if doble_area(&v) < 0.0 {
            v.reverse();
            z.reverse();
        }
        let mut k = 0;
        while v.len() > 3 && k < v.len() {
            let n = v.len();
            let (a, b, c) = (v[(k + n - 1) % n], v[k], v[(k + 1) % n]);
            let largo = (c[0] - a[0]).hypot(c[1] - a[1]);
            let recta = doble_area(&[a, b, c]).abs() <= 1e-9 * largo.max(1.0);
            let hasta = (b[0] - a[0]).hypot(b[1] - a[1]);
            let (za, zc) = (z[(k + n - 1) % n], z[(k + 1) % n]);
            let pareja = hasta < 1e-9 || (za + (zc - za) * hasta / largo.max(1e-9) - z[k]).abs() < 1e-6;
            if recta && pareja {
                v.remove(k);
                z.remove(k);
                // Al sacar uno, el anterior puede haber quedado en línea.
                k = k.saturating_sub(1);
            } else {
                k += 1;
            }
        }
        (v, z)
    }

    /// Cuánto más ancho es el talud en la esquina más aguda que sobre un lado; 1,41 a 90°.
    pub fn punta(&self) -> f64 {
        let (v, _) = self.esquinas();
        let n = v.len();
        (0..n)
            .map(|k| {
                let (a, b, c) = (v[(k + n - 1) % n], v[k], v[(k + 1) % n]);
                let (d, e) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
                let giro = (d[0] * e[1] - d[1] * e[0]).atan2(d[0] * e[0] + d[1] * e[1]);
                1.0 / (giro.max(0.0) / 2.0).cos().max(1e-6)
            })
            .fold(1.0, f64::max)
    }

    /// Distancia en inglete en la zona `[x0, y0, x1, y1]`. Falla si el polígono se cruza.
    pub fn distancias(&self, zona: [f64; 4]) -> Option<Distancias> {
        let (v, z) = self.esquinas();
        if v.len() < 3 || self.area() <= 1e-6 {
            return None;
        }
        let mut d = Distancias::nuevas(&v, zona)?;
        if self.por_vertice() {
            d.por_vertice(&v, &z);
        } else {
            d.inclinar(plano(self));
        }
        Some(d)
    }
}

/// Qué le pasa al terreno en un lugar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Suelo {
    Natural,
    Corte,
    Relleno,
}

/// Polígono convexo donde el terreno y la superficie final son planos.
#[derive(Clone, Debug)]
pub struct Pieza {
    /// x, y, cota del terreno y cota final.
    pub vertices: Vec<[f64; 4]>,
    pub suelo: Suelo,
    /// Plataforma que manda ahí y el lado de su talud; sin lado, es la plataforma misma.
    pub plataforma: usize,
    pub lado: Option<usize>,
    /// Es la plataforma o una de sus franjas, y no un talud que busca el terreno.
    pub obra: bool,
    pub banqueta: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Volumen {
    pub corte: f64,
    pub relleno: f64,
}

/// Tramo del borde del terreno donde un talud no llega a cerrar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Abierto {
    pub plataforma: usize,
    pub tramo: [Lugar; 2],
}

/// Línea de máxima pendiente de un talud, para dibujarlo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Talud {
    pub plataforma: usize,
    pub borde: Lugar,
    /// Donde llega al terreno, a otro talud o al borde de lo medido.
    pub pie: Lugar,
    pub corte: bool,
}

/// Superficie final con todas las plataformas.
#[derive(Default)]
pub struct Explanacion {
    /// Solo los triángulos que alguna plataforma puede tocar, ya cortados.
    pub piezas: Vec<Pieza>,
    /// Caras del terreno que quedan enteras.
    pub intactas: Vec<usize>,
    /// Uno por plataforma. La tierra de una zona común cuenta en una sola.
    pub volumenes: Vec<Volumen>,
    pub abiertos: Vec<Abierto>,
    /// Pares tan cerca que entre las dos no entra el talud: queda un escalón.
    pub apretadas: Vec<(usize, usize)>,
    /// Bordes de las banquetas y de las franjas.
    pub bordes: Vec<[Lugar; 2]>,
    indice: Indice,
}

/// Grilla para encontrar la pieza de un lugar.
#[derive(Default)]
struct Indice {
    caja: [f64; 4],
    lado: f64,
    columnas: usize,
    casillas: Vec<Vec<usize>>,
}

/// Pieza a medio armar: x, y, terreno, techo y piso, con el dueño de cada uno.
#[derive(Clone)]
struct Parcial {
    v: Vec<[f64; 5]>,
    techo: Option<Autor>,
    piso: Option<Autor>,
    /// De qué plataforma o franja es, y entonces el techo es su cota.
    adentro: Option<Autor>,
}

/// Quién pone una cota.
#[derive(Clone, Copy, PartialEq)]
struct Autor {
    plataforma: usize,
    lado: Option<usize>,
    banqueta: bool,
}

/// Una plataforma con lo que se calcula una sola vez.
type Armada<'a> = (&'a Plataforma, Distancias, Perfil);

fn indice_en(v: f64, n: usize) -> usize {
    // Acotado a la grilla en la misma línea.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let k = v.max(0.0) as usize;
    k.min(n.saturating_sub(1))
}

impl Indice {
    fn nuevo(piezas: &[Pieza]) -> Self {
        let tocadas = || piezas.iter().enumerate().filter(|(_, p)| p.suelo != Suelo::Natural);
        let caja = tocadas()
            .map(|(_, p)| caja(&p.vertices))
            .reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]);
        let Some(c) = caja else { return Self::default() };
        let (dx, dy) = (c[2] - c[0], c[3] - c[1]);
        let lado = (dx * dy / tocadas().count() as f64)
            .sqrt()
            .max(dx.max(dy) / 1000.0)
            .max(0.01);
        let (columnas, filas) = (indice_en(dx / lado, 1002) + 1, indice_en(dy / lado, 1002) + 1);
        let mut s = Self {
            caja: c,
            lado,
            columnas,
            casillas: vec![Vec::new(); columnas * filas],
        };
        for (i, p) in tocadas() {
            let b = self::caja(&p.vertices);
            let ([x0, y0], [x1, y1]) = (s.casilla([b[0], b[1]]), s.casilla([b[2], b[3]]));
            for y in y0..=y1 {
                for x in x0..=x1 {
                    s.casillas[y * columnas + x].push(i);
                }
            }
        }
        s
    }

    fn casilla(&self, p: Lugar) -> [usize; 2] {
        let filas = self.casillas.len() / self.columnas.max(1);
        [
            indice_en((p[0] - self.caja[0]) / self.lado, self.columnas),
            indice_en((p[1] - self.caja[1]) / self.lado, filas),
        ]
    }
}

/// ¿Alguna plataforma puede cambiar este triángulo?
fn alcanza(t: &[Punto; 3], c: &[f64; 4], plataformas: &[Armada]) -> bool {
    plataformas.iter().any(|(_, d, perfil)| {
        let rango = d.rango;
        d.celdas.iter().filter(|k| se_tocan(&k.caja, c)).any(|k| {
            // Con una cota por vértice, lo peor que pueda pasar en toda la obra.
            let desvios = |p: &Punto| rango.unwrap_or([k.desvio_en(p.x, p.y); 2]);
            let (z0, z1) = (t.iter().map(|p| (p.z, desvios(p)))).fold((f64::MAX, f64::MIN), |(a, b), (z, [e0, e1])| {
                (a.min(z - e1), b.max(z - e0))
            });
            // La distancia es un plano: su mínimo en el triángulo está en un vértice.
            let d = t
                .iter()
                .map(|p| k.distancia[0] * p.x + k.distancia[1] * p.y + k.distancia[2])
                .fold(f64::INFINITY, f64::min)
                .max(0.0);
            let (techo, piso) = perfil.taludes(d);
            let cambia = d < perfil.fin()[0] || z1 > techo || z0 < piso;
            // Las cajas se tocan más que las zonas: antes de aceptarlo, se corta de verdad.
            cambia && {
                let v: Vec<Lugar> = t.iter().map(|p| [p.x, p.y]).collect();
                !vacia(&en_convexo(&v, &k.poligono))
            }
        })
    })
}

/// Suma una plataforma a una pieza: el techo es el más bajo y el piso, el más alto.
fn sumar(k: usize, (f, d, perfil): &Armada, q: Parcial, salida: &mut Vec<Parcial>) {
    if q.adentro.is_some() {
        salida.push(q);
        return;
    }
    let c = caja(&q.v);
    for celda in d.celdas.iter().filter(|x| se_tocan(&x.caja, &c)) {
        let mut resto = en_convexo(&q.v, &celda.poligono);
        if vacia(&resto) {
            continue;
        }
        if celda.lado.is_none() {
            for p in &mut resto {
                p[3] = f.cota + celda.desvio_en(p[0], p[1]);
            }
            let adentro = Some(Autor {
                plataforma: k,
                lado: None,
                banqueta: false,
            });
            salida.push(Parcial {
                v: resto,
                adentro,
                ..q.clone()
            });
            continue;
        }
        if celda.otras.is_empty() {
            por_tramos(k, celda, perfil, &q, resto, salida);
            continue;
        }
        let mut partes = Vec::new();
        por_tramos(k, celda, perfil, &q, resto, &mut partes);
        for otra in celda.vecinas() {
            let mut nuevas = Vec::new();
            for q in partes {
                if q.adentro.is_some() {
                    nuevas.push(q);
                } else {
                    por_tramos(k, &otra, perfil, &q, q.v.clone(), &mut nuevas);
                }
            }
            partes = nuevas;
        }
        salida.extend(partes);
    }
}

/// Suma lo que un lado de la plataforma `k` hace en una zona donde su distancia es un plano.
fn por_tramos(
    k: usize,
    celda: &Celda,
    perfil: &Perfil,
    q: &Parcial,
    mut resto: Vec<[f64; 5]>,
    salida: &mut Vec<Parcial>,
) {
    {
        let d = |p: &[f64; 5]| celda.en(p[0], p[1]);
        // Entre un quiebre y el que sigue, la obra y los taludes son planos.
        let (d0, d1) = (resto.iter().map(d)).fold((f64::MAX, f64::MIN), |(a, b), d| (a.min(d), b.max(d)));
        let cortes = perfil.quiebres(d0, d1);
        let mut desde = d0;
        for hasta in cortes.into_iter().chain([d1]) {
            let v = if hasta < d1 {
                let [v, lejos] = dividir(&resto, |p| hasta - d(p));
                resto = lejos;
                v
            } else {
                std::mem::take(&mut resto)
            };
            let medio = f64::midpoint(desde, hasta);
            desde = hasta;
            if !vacia(&v) {
                sumar_tramo(k, celda, perfil, medio, q, v, salida);
            }
        }
    }
}

/// Parte de una pieza donde la pendiente de la plataforma `k` no cambia. `medio` es su distancia al borde.
fn sumar_tramo(
    k: usize,
    celda: &Celda,
    perfil: &Perfil,
    medio: f64,
    q: &Parcial,
    mut v: Vec<[f64; 5]>,
    salida: &mut Vec<Parcial>,
) {
    let d = |p: &[f64; 5]| celda.en(p[0], p[1]);
    let autor = |banqueta| {
        Some(Autor {
            plataforma: k,
            lado: celda.lado,
            banqueta,
        })
    };
    if let Some(t) = perfil.franja(medio) {
        for p in &mut v {
            p[3] = t.en(d(p)) + celda.desvio_en(p[0], p[1]);
        }
        salida.push(Parcial {
            v,
            adentro: autor(false),
            ..q.clone()
        });
        return;
    }
    let [fin, z] = perfil.fin();
    let (sube, baja) = (perfil.corte.tramo(medio - fin), perfil.relleno.tramo(medio - fin));
    let techo = |p: &[f64; 5]| z + sube.en(d(p) - fin) + celda.desvio_en(p[0], p[1]);
    let piso = |p: &[f64; 5]| z - baja.en(d(p) - fin) + celda.desvio_en(p[0], p[1]);
    let (del_techo, del_piso) = (autor(sube.es_banqueta()), autor(baja.es_banqueta()));
    let con_techo = if q.techo.is_none() {
        vec![(v, true)]
    } else {
        let [menos, queda] = dividir(&v, |p| p[3] - techo(p));
        vec![(menos, true), (queda, false)]
    };
    for (mut v, propio) in con_techo {
        if propio {
            for p in &mut v {
                p[3] = techo(p);
            }
        }
        let de_techo = if propio { del_techo } else { q.techo };
        let con_piso = if q.piso.is_none() {
            vec![(v, true)]
        } else {
            let [mas, queda] = dividir(&v, |p| piso(p) - p[4]);
            vec![(mas, true), (queda, false)]
        };
        for (mut v, propio) in con_piso {
            if propio {
                for p in &mut v {
                    p[4] = piso(p);
                }
            }
            if !vacia(&v) {
                salida.push(Parcial {
                    v,
                    techo: de_techo,
                    piso: if propio { del_piso } else { q.piso },
                    adentro: None,
                });
            }
        }
    }
}

/// Lados que separan una banqueta o una franja de lo que tienen al lado.
fn bordes_de(piezas: &[Pieza]) -> Vec<[Lugar; 2]> {
    type Clave = [(i64, i64); 2];
    let mut lados: HashMap<Clave, (usize, [Lugar; 2])> = HashMap::new();
    #[allow(clippy::cast_possible_truncation)] // coordenadas locales, a la centésima de milímetro
    let nudo = |v: &[f64; 4]| ((v[0] * 1e5).round() as i64, (v[1] * 1e5).round() as i64);
    let grupos = [|p: &Pieza| p.banqueta, |p: &Pieza| p.obra && p.lado.is_some()];
    let mut salida = Vec::new();
    for grupo in grupos {
        lados.clear();
        for p in piezas.iter().filter(|p| p.suelo != Suelo::Natural && grupo(p)) {
            for i in 0..p.vertices.len() {
                let (a, b) = (&p.vertices[i], &p.vertices[(i + 1) % p.vertices.len()]);
                let (na, nb) = (nudo(a), nudo(b));
                if na != nb {
                    let e = lados.entry([na.min(nb), na.max(nb)]);
                    e.or_insert((0, [[a[0], a[1]], [b[0], b[1]]])).0 += 1;
                }
            }
        }
        // Un lado entre dos piezas del grupo es solo un corte del cálculo.
        salida.extend(lados.values().filter(|(n, _)| *n == 1).map(|(_, l)| *l));
    }
    salida.sort_by(|a, b| {
        a.as_flattened()
            .partial_cmp(b.as_flattened())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    salida
}

/// Decide la cota final de una pieza y la reparte entre corte, relleno y terreno natural.
fn cerrar(q: &Parcial, salida: &mut Vec<Pieza>) {
    let mut poner = |v: Vec<[f64; 5]>, suelo, quien: Option<Autor>, fin: &dyn Fn(&[f64; 5]) -> f64| {
        if !vacia(&v) {
            let natural = Autor {
                plataforma: 0,
                lado: None,
                banqueta: false,
            };
            let a = quien.unwrap_or(natural);
            salida.push(Pieza {
                vertices: v.iter().map(|p| [p[0], p[1], p[2], fin(p)]).collect(),
                suelo,
                plataforma: a.plataforma,
                lado: a.lado,
                obra: q.adentro.is_some(),
                banqueta: a.banqueta,
            });
        }
    };
    if q.adentro.is_some() {
        let [sobra, falta] = dividir(&q.v, |p| p[2] - p[3]);
        poner(sobra, Suelo::Corte, q.adentro, &|p| p[3]);
        poner(falta, Suelo::Relleno, q.adentro, &|p| p[3]);
        return;
    }
    let [sobra, resto] = dividir(&q.v, |p| p[2] - p[3]);
    let [falta, natural] = dividir(&resto, |p| p[4] - p[2]);
    // El talud de corte de una plataforma vecina también limita un relleno.
    let [trunco, lleno] = dividir(&falta, |p| p[4] - p[3]);
    poner(sobra, Suelo::Corte, q.techo, &|p| p[3]);
    poner(lleno, Suelo::Relleno, q.piso, &|p| p[4]);
    poner(trunco, Suelo::Relleno, q.piso, &|p| p[3]);
    poner(natural, Suelo::Natural, q.techo, &|p| p[2]);
}

/// Deja como terreno natural lo que un talud volvería a cortar lejos, sin contacto con la obra.
fn solo_conectadas(piezas: &mut [Pieza]) {
    fn raiz(padres: &mut [usize], mut i: usize) -> usize {
        while padres[i] != i {
            padres[i] = padres[padres[i]];
            i = padres[i];
        }
        i
    }
    // El 0 es la obra; cada pieza, su número más uno.
    let mut padres: Vec<usize> = (0..=piezas.len()).collect();
    let mut nudos: HashMap<(i64, i64), usize> = HashMap::new();
    for (i, p) in piezas.iter().enumerate() {
        if p.obra && p.suelo != Suelo::Natural {
            let r = raiz(&mut padres, 0);
            padres[i + 1] = r;
        }
        for v in &p.vertices {
            // Tocarse donde el talud ya llegó al terreno no es estar unidas.
            if p.suelo == Suelo::Natural || (!p.obra && (v[3] - v[2]).abs() < 1e-7) {
                continue;
            }
            #[allow(clippy::cast_possible_truncation)] // coordenadas locales, a la centésima de milímetro
            let clave = ((v[0] * 1e5).round() as i64, (v[1] * 1e5).round() as i64);
            let otra = *nudos.entry(clave).or_insert(i + 1);
            let (a, b) = (raiz(&mut padres, i + 1), raiz(&mut padres, otra));
            padres[a.max(b)] = a.min(b);
        }
    }
    for (i, p) in piezas.iter_mut().enumerate() {
        if p.suelo != Suelo::Natural && raiz(&mut padres, i + 1) != 0 {
            p.suelo = Suelo::Natural;
            for v in &mut p.vertices {
                v[3] = v[2];
            }
        }
    }
}

/// Calcula la superficie final de un terreno con sus plataformas.
///
/// Con varias, manda el techo de corte más bajo y el piso de relleno más alto; si se
/// contradicen, el corte. Adentro de cada una siempre queda su cota.
///
/// Falla si el polígono de alguna no es válido: devuelve cuál.
pub fn explanar(tin: &Tin, plataformas: &[Plataforma]) -> Result<Explanacion, usize> {
    let mut s = Explanacion {
        volumenes: vec![Volumen::default(); plataformas.len()],
        ..Explanacion::default()
    };
    if plataformas.is_empty() || tin.caras.is_empty() {
        s.intactas = (0..tin.caras.len()).collect();
        return Ok(s);
    }
    let puntos: Vec<Lugar> = tin
        .caras
        .iter()
        .flatten()
        .map(|i| [tin.vertices[*i].x, tin.vertices[*i].y])
        .collect();
    let todo = caja(&puntos);
    let zona = [todo[0] - 1.0, todo[1] - 1.0, todo[2] + 1.0, todo[3] + 1.0];
    let en_uso = tin.caras.iter().flatten().map(|i| [tin.vertices[*i].z; 2]);
    let cotas = en_uso
        .chain(plataformas.iter().map(Plataforma::cotas))
        .fold([f64::MAX, f64::MIN], |[a, b], [c, d]| [a.min(c), b.max(d)]);
    let cotas = con_caida(cotas, plataformas, zona);
    let con_celdas = plataformas
        .iter()
        .enumerate()
        .map(|(k, f)| Ok((f, f.distancias(zona).ok_or(k)?, Perfil::nuevo(f, cotas))))
        .collect::<Result<Vec<_>, usize>>()?;
    let mut bordes = Vec::new();
    for (i, cara) in tin.caras.iter().enumerate() {
        let t = cara.map(|i| tin.vertices[i]);
        let v: Vec<[f64; 5]> = t.iter().map(|p| [p.x, p.y, p.z, 0.0, 0.0]).collect();
        if !alcanza(&t, &caja(&v), &con_celdas) {
            s.intactas.push(i);
            continue;
        }
        let desde = s.piezas.len();
        let mut partes = vec![Parcial {
            v,
            techo: None,
            piso: None,
            adentro: None,
        }];
        for (k, armada) in con_celdas.iter().enumerate() {
            let mut nuevas = Vec::new();
            for q in partes {
                sumar(k, armada, q, &mut nuevas);
            }
            partes = nuevas;
        }
        for q in &partes {
            cerrar(q, &mut s.piezas);
        }
        for k in 0..3 {
            let (a, b) = (cara[k], cara[(k + 1) % 3]);
            if tin.es_borde(a, b) {
                bordes.push((desde..s.piezas.len(), [t[k], t[(k + 1) % 3]]));
            }
        }
    }
    solo_conectadas(&mut s.piezas);
    for p in s.piezas.iter().filter(|p| p.suelo != Suelo::Natural) {
        let o = p.vertices[0];
        for w in p.vertices[1..].windows(2) {
            let area = doble_area(&[o, w[0], w[1]]).abs() / 2.0;
            let dz = [o, w[0], w[1]].iter().map(|q| q[3] - q[2]).sum::<f64>() / 3.0;
            let v = &mut s.volumenes[p.plataforma];
            if p.suelo == Suelo::Corte {
                v.corte -= area * dz;
            } else {
                v.relleno += area * dz;
            }
        }
    }
    for (cuales, [a, b]) in bordes {
        let l = (b.x - a.x).hypot(b.y - a.y);
        let sobre = |p: &[f64; 4]| ((b.x - a.x) * (p[1] - a.y) - (b.y - a.y) * (p[0] - a.x)).abs() / l < 1e-7;
        for p in s.piezas[cuales].iter().filter(|p| p.suelo != Suelo::Natural) {
            for i in 0..p.vertices.len() {
                let (c, d) = (p.vertices[i], p.vertices[(i + 1) % p.vertices.len()]);
                let cambia = [c, d].iter().any(|q| (q[3] - q[2]).abs() > 1e-6);
                if cambia && sobre(&c) && sobre(&d) && (c[0] - d[0]).hypot(c[1] - d[1]) > 1e-6 {
                    s.abiertos.push(Abierto {
                        plataforma: p.plataforma,
                        tramo: [[c[0], c[1]], [d[0], d[1]]],
                    });
                }
            }
        }
    }
    s.apretadas = apretadas(&con_celdas);
    s.bordes = bordes_de(&s.piezas);
    for (_, d, _) in &con_celdas {
        s.bordes.extend(d.quiebres());
    }
    s.indice = Indice::nuevo(&s.piezas);
    Ok(s)
}

/// Plataformas donde el talud de corte de la más baja no llega a la altura de la más alta.
fn apretadas(plataformas: &[Armada]) -> Vec<(usize, usize)> {
    let mut salida = Vec::new();
    for (i, (baja, d, perfil)) in plataformas.iter().enumerate() {
        for (j, (alta, ..)) in plataformas.iter().enumerate() {
            if alta.cotas_de_vertices()[1] <= baja.cotas_de_vertices()[0] {
                continue;
            }
            let v = &alta.vertices;
            let cerca = (0..v.len()).any(|k| {
                let (a, b) = (v[k], v[(k + 1) % v.len()]);
                (0..32).any(|m| {
                    let t = f64::from(m) / 32.0;
                    let p = [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
                    let (za, zb) = (alta.cota_en(a), alta.cota_en(b));
                    d.celda(p).is_some_and(|c| {
                        let hace_falta = perfil.llega(za + t * (zb - za) - c.desvio_en(p[0], p[1]));
                        c.en(p[0], p[1]) < hace_falta - 1e-6
                    })
                })
            });
            if cerca {
                salida.push((i.min(j), i.max(j)));
            }
        }
    }
    salida
}

impl Explanacion {
    /// Pieza de corte o de relleno en un lugar, y la diferencia de cota.
    pub fn en(&self, x: f64, y: f64) -> Option<(&Pieza, f64)> {
        let c = &self.indice.caja;
        if self.indice.casillas.is_empty() || x < c[0] || y < c[1] || x > c[2] || y > c[3] {
            return None;
        }
        let [i, j] = self.indice.casilla([x, y]);
        self.indice.casillas[j * self.indice.columnas + i].iter().find_map(|k| {
            let p = &self.piezas[*k];
            let o = p.vertices[0];
            p.vertices[1..].windows(2).find_map(|w| {
                let total = doble_area(&[o, w[0], w[1]]);
                if total.abs() < 1e-12 {
                    return None;
                }
                let q = [x, y, 0.0, 0.0];
                let k = [[q, w[0], w[1]], [o, q, w[1]], [o, w[0], q]].map(|t| doble_area(&t) / total);
                let dz = |v: &[f64; 4]| v[3] - v[2];
                k.iter()
                    .all(|k| *k >= -1e-9)
                    .then(|| (p, k[0] * dz(&o) + k[1] * dz(&w[0]) + k[2] * dz(&w[1])))
            })
        })
    }

    /// Una línea cada `paso` metros desde el borde de cada plataforma hasta su pie de talud.
    pub fn taludes(&self, plataformas: &[Plataforma], paso: f64) -> Vec<Talud> {
        let mut salida = Vec::new();
        for (k, f) in plataformas.iter().enumerate() {
            let (v, _) = f.esquinas();
            for i in 0..v.len() {
                let (a, b) = (v[i], v[(i + 1) % v.len()]);
                let largo = (b[0] - a[0]).hypot(b[1] - a[1]);
                let normal = [(b[1] - a[1]) / largo, (a[0] - b[0]) / largo];
                let n = indice_en((largo / paso).round(), 10_000).max(1);
                for m in 0..n {
                    let t = (m as f64 + 0.5) / n as f64;
                    let borde = [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
                    let en_d = |d: f64| [borde[0] + d * normal[0], borde[1] + d * normal[1]];
                    let sigue = |d: f64| {
                        let [x, y] = en_d(d);
                        self.en(x, y)
                            .filter(|(p, _)| p.plataforma == k && p.lado == Some(i))
                            .map(|(p, _)| p.suelo)
                    };
                    let Some(suelo) = sigue(1e-6) else { continue };
                    let (mut d0, mut d1) = (0.0, 0.25);
                    while sigue(d1) == Some(suelo) {
                        (d0, d1) = (d1, d1 + 0.25);
                    }
                    for _ in 0..30 {
                        let m = f64::midpoint(d0, d1);
                        if sigue(m) == Some(suelo) { d0 = m } else { d1 = m }
                    }
                    salida.push(Talud {
                        plataforma: k,
                        borde,
                        pie: en_d(d0),
                        corte: suelo == Suelo::Corte,
                    });
                }
            }
        }
        salida
    }
}

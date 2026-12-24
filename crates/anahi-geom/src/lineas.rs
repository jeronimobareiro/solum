// SPDX-License-Identifier: GPL-3.0-or-later
//! Líneas que condicionan la triangulación: breaklines que se cruzan (ADR 1) y recorte por
//! contornos y huecos.

use std::collections::BTreeSet;

use spade::handles::FixedVertexHandle;
use spade::{
    ConstrainedDelaunayTriangulation, FloatTriangulation as _, HierarchyHintGenerator, InsertionError, Intersection,
    LineIntersectionIterator, Point2, PositionInTriangulation, Triangulation,
};

use crate::Punto;

// La jerarquía encuentra el lugar de cada punto sin recorrer la malla: una nube viene en cualquier orden.
pub(crate) type Malla = ConstrainedDelaunayTriangulation<Punto, (), (), (), HierarchyHintGenerator<f64>>;

/// Dos breaklines que se cruzan con cotas más distintas que esto se avisan.
pub const TOLERANCIA_CRUCE: f64 = 0.05;

/// Cruce de dos breaklines con cotas distintas. La superficie pasa por el promedio.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cruce {
    pub lugar: [f64; 2],
    /// Metros entre las cotas de una línea y la otra.
    pub diferencia: f64,
}

/// Cota sobre el segmento `a`-`b` en el punto más cercano a `p`, y su distancia al cuadrado.
fn sobre(a: Punto, b: Punto, p: Point2<f64>) -> (f64, f64) {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l2 = dx * dx + dy * dy;
    let k = if l2 > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (ex, ey) = (a.x + k * dx - p.x, a.y + k * dy - p.y);
    (a.z + k * (b.z - a.z), ex * ex + ey * ey)
}

/// Une dos vértices con una restricción. Donde cruza otra, inserta un vértice en las dos y le da
/// la cota que devuelve `cota(lugar, cota en esta línea, cota en la otra)`. Devuelve por qué vértices pasa.
fn unir(
    m: &mut Malla,
    desde: FixedVertexHandle,
    hasta: FixedVertexHandle,
    cota: &mut impl FnMut([f64; 2], f64, f64) -> f64,
) -> Vec<FixedVertexHandle> {
    // Los vértices que ya están justo sobre la línea la parten: su cota manda.
    let paradas: Vec<FixedVertexHandle> = LineIntersectionIterator::new_from_handles(m, desde, hasta)
        .filter_map(|i| match i {
            Intersection::VertexIntersection(v) => Some(v.fix()),
            _ => None,
        })
        .filter(|v| *v != desde && *v != hasta)
        .chain([hasta])
        .collect();
    let mut a = desde;
    let mut pasa = vec![desde];
    for b in paradas {
        if a == b {
            continue;
        }
        let (pa, pb) = (*m.vertex(a).data(), *m.vertex(b).data());
        let otras: Vec<[Punto; 2]> = m
            .get_conflicting_edges_between_vertices(a, b)
            .map(|e| e.vertices().map(|v| *v.data()))
            .collect();
        let antes = m.num_vertices();
        m.add_constraint_and_split(a, b, |p| Punto {
            x: p.x,
            y: p.y,
            z: f64::NAN,
        });
        for k in antes..m.num_vertices() {
            let v = FixedVertexHandle::from_index(k);
            let p = m.vertex(v).position();
            let (propia, _) = sobre(pa, pb, p);
            let otra = otras
                .iter()
                .map(|[c, d]| sobre(*c, *d, p))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map_or(propia, |(z, _)| z);
            m.vertex_data_mut(v).z = cota([p.x, p.y], propia, otra);
        }
        let mut nuevos: Vec<_> = (antes..m.num_vertices()).map(FixedVertexHandle::from_index).collect();
        let lejos = |v: &FixedVertexHandle| m.vertex(*v).position().distance_2(Point2::new(pa.x, pa.y));
        nuevos.sort_by(|a, b| lejos(a).total_cmp(&lejos(b)));
        pasa.extend(nuevos);
        pasa.push(b);
        a = b;
    }
    pasa
}

/// Inserta las breaklines. Todas quedan como cadenas de aristas, aunque se crucen.
pub(crate) fn breaklines(m: &mut Malla, lineas: &[Vec<Punto>]) -> Result<Vec<Cruce>, InsertionError> {
    let mut cruces = Vec::new();
    for linea in lineas {
        let v = linea.iter().map(|p| m.insert(*p)).collect::<Result<Vec<_>, _>>()?;
        for w in v.windows(2) {
            unir(m, w[0], w[1], &mut |lugar, a, b| {
                if (a - b).abs() > TOLERANCIA_CRUCE {
                    cruces.push(Cruce {
                        lugar,
                        diferencia: (a - b).abs(),
                    });
                }
                f64::midpoint(a, b)
            });
        }
    }
    Ok(cruces)
}

/// Triángulo de una superficie recortada y la cara de la malla original de la que salió.
pub(crate) type Pieza = ([usize; 3], usize);

/// Polígonos que dicen hasta dónde llega la superficie: contornos y huecos.
pub(crate) type Zona = (Vec<Vec<[f64; 2]>>, Vec<Vec<[f64; 2]>>);

/// Fija los triángulos por donde pasan esos segmentos, para que cortarlos no les cambie la forma.
fn fijar_debajo(base: &Malla, m: &mut Malla, segmentos: impl Iterator<Item = [Point2<f64>; 2]>) {
    let mut caras = BTreeSet::new();
    for [p, q] in segmentos {
        if let PositionInTriangulation::OnFace(f) = base.locate(p) {
            caras.insert(f);
        }
        for i in LineIntersectionIterator::new(base, p, q) {
            match i {
                Intersection::EdgeIntersection(e) | Intersection::EdgeOverlap(e) => {
                    caras.extend(
                        [e.face(), e.rev().face()]
                            .iter()
                            .filter_map(|f| Some(f.as_inner()?.fix())),
                    );
                }
                Intersection::VertexIntersection(v) => {
                    caras.extend(v.out_edges().filter_map(|e| Some(e.face().as_inner()?.fix())));
                }
            }
        }
    }
    for e in caras.into_iter().flat_map(|f| base.face(f).adjacent_edges()) {
        let [a, b] = e.vertices().map(|v| v.fix());
        m.add_constraint(a, b);
    }
}

/// Cara de la malla original donde está el centro de una cara de la malla cortada.
fn cara_de(base: &Malla, v: [usize; 3], c: Point2<f64>) -> Option<usize> {
    // Los vértices de la malla original conservan su índice: buscar desde uno es inmediato.
    let cerca = v.into_iter().min().filter(|i| *i < base.num_vertices());
    let lugar = match cerca {
        Some(i) => base.locate_with_hint(c, FixedVertexHandle::from_index(i)),
        None => base.locate(c),
    };
    match lugar {
        PositionInTriangulation::OnFace(f) => Some(f.index()),
        PositionInTriangulation::OnEdge(e) => {
            let e = base.directed_edge(e);
            Some(e.face().as_inner().or(e.rev().face().as_inner())?.fix().index())
        }
        _ => None,
    }
}

/// Lo que cambia en la malla al apoyarle líneas.
pub(crate) struct Apoyada {
    pub malla: Malla,
    /// Lados por donde pasan las líneas.
    pub lados: Vec<(usize, usize)>,
    /// Cara de la malla anterior de la que sale cada una de las nuevas.
    pub de: Vec<Option<usize>>,
}

/// Inserta líneas con la cota que la superficie ya tiene, sin cambiarle la forma. Lo que queda afuera
/// de la malla no se inserta.
pub(crate) fn apoyar(base: &Malla, lineas: &[Vec<[f64; 2]>]) -> Result<Apoyada, InsertionError> {
    let mut malla = base.clone();
    let mut lados = Vec::new();
    let punto = |p: &[f64; 2]| Point2::new(p[0], p[1]);
    let segmentos = lineas
        .iter()
        .flat_map(|l| l.windows(2).map(|w| [punto(&w[0]), punto(&w[1])]));
    fijar_debajo(base, &mut malla, segmentos);
    for l in lineas {
        let mut anterior = None;
        for p in l {
            let Some(z) = base.barycentric().interpolate(|v| v.data().z, punto(p)) else {
                anterior = None;
                continue;
            };
            let v = malla.insert(Punto { x: p[0], y: p[1], z })?;
            if let Some(a) = anterior.filter(|a| *a != v) {
                let pasa = unir(&mut malla, a, v, &mut |_, _, otra| otra);
                lados.extend(pasa.windows(2).map(|w| (w[0].index(), w[1].index())));
            }
            anterior = Some(v);
        }
    }
    let de = (malla.inner_faces())
        .map(|f| cara_de(base, f.vertices().map(|v| v.index()), f.center()))
        .collect();
    Ok(Apoyada { malla, lados, de })
}

/// Línea paralela a `d` metros, hacia la izquierda si es positivo, y `sube` metros más arriba.
pub fn paralela(linea: &[Punto], d: f64, sube: f64) -> Vec<Punto> {
    let n = linea.len();
    let cerrada = n > 3 && linea[0] == linea[n - 1];
    let normal = |a: Punto, b: Punto| {
        let l = (b.x - a.x).hypot(b.y - a.y);
        [-(b.y - a.y) / l, (b.x - a.x) / l]
    };
    (0..n)
        .map(|i| {
            let antes = if i > 0 { Some(i - 1) } else { cerrada.then(|| n - 2) };
            let despues = if i + 1 < n { Some(i + 1) } else { cerrada.then_some(1) };
            let p = linea[i];
            let u = antes.map(|k| normal(linea[k], p));
            let v = despues.map(|k| normal(p, linea[k]));
            let (u, v) = match (u, v) {
                (Some(u), Some(v)) => (u, v),
                (Some(u), None) | (None, Some(u)) => (u, u),
                (None, None) => return p,
            };
            // En un vértice las dos paralelas se cortan en la bisectriz; una punta aguda se limita.
            let k = d / (1.0 + u[0] * v[0] + u[1] * v[1]).max(0.2);
            Punto {
                x: p.x + k * (u[0] + v[0]),
                y: p.y + k * (u[1] + v[1]),
                z: p.z + sube,
            }
        })
        .collect()
}

/// Corta la malla por los polígonos y deja lo que está adentro de todas las zonas: en cada una, adentro
/// de algún contorno y de ningún hueco.
///
/// No cambia la superficie: las caras que toca un polígono se fijan antes de cortarlas, y cada
/// vértice nuevo toma la cota que la superficie ya tenía ahí.
pub(crate) fn recortar(base: &Malla, zonas: &[&Zona]) -> Result<(Vec<Punto>, Vec<Pieza>), InsertionError> {
    let mut m = base.clone();
    let poligonos = || {
        zonas
            .iter()
            .flat_map(|(contornos, huecos)| contornos.iter().chain(huecos))
    };
    let segmentos = poligonos()
        .flat_map(|p| (0..p.len()).map(move |i| [p[i], p[(i + 1) % p.len()]].map(|q| Point2::new(q[0], q[1]))));
    fijar_debajo(base, &mut m, segmentos);
    for e in base.convex_hull() {
        let [a, b] = e.vertices().map(|v| v.fix());
        m.add_constraint(a, b);
    }
    for poligono in poligonos() {
        let v = poligono
            .iter()
            .map(|p| {
                let q = Point2::new(p[0], p[1]);
                m.insert(Punto {
                    x: p[0],
                    y: p[1],
                    // Afuera de lo medido no hay cota: esas caras se descartan más abajo.
                    z: base.barycentric().interpolate(|v| v.data().z, q).unwrap_or(f64::NAN),
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        for i in 0..v.len() {
            unir(&mut m, v[i], v[(i + 1) % v.len()], &mut |_, _, otra| otra);
        }
    }
    let piezas = m
        .inner_faces()
        .filter_map(|f| {
            let v = f.vertices();
            let c = f.center();
            let adentro = zonas.iter().all(|z| en_zona(z, [c.x, c.y])) && v.iter().all(|v| v.data().z.is_finite());
            let de = cara_de(base, v.map(|v| v.index()), c)?;
            adentro.then(|| (v.map(|v| v.index()), de))
        })
        .collect();
    Ok((m.vertices().map(|v| *v.data()).collect(), piezas))
}

/// ¿El punto está adentro del polígono? El último vértice se une con el primero.
pub fn dentro(poligono: &[[f64; 2]], [x, y]: [f64; 2]) -> bool {
    let n = poligono.len();
    let mut si = false;
    for i in 0..n {
        let ([ax, ay], [bx, by]) = (poligono[i], poligono[(i + 1) % n]);
        if (ay > y) != (by > y) && x < ax + (y - ay) / (by - ay) * (bx - ax) {
            si = !si;
        }
    }
    si
}

/// Adentro de algún contorno, o de cualquier lado si no hay, y de ningún hueco.
pub(crate) fn en_zona((contornos, huecos): &Zona, p: [f64; 2]) -> bool {
    (contornos.is_empty() || contornos.iter().any(|c| dentro(c, p))) && !huecos.iter().any(|h| dentro(h, p))
}

/// Lugar donde un polígono se cruza o se toca a sí mismo: así no encierra un área clara.
pub fn cruce_propio(poligono: &[[f64; 2]]) -> Option<[f64; 2]> {
    let n = poligono.len();
    let lado = |i: usize| (poligono[i], poligono[(i + 1) % n]);
    let giro = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let en_caja =
        |a: [f64; 2], b: [f64; 2], p: [f64; 2]| (0..2).all(|k| p[k] >= a[k].min(b[k]) && p[k] <= a[k].max(b[k]));
    for i in 0..n {
        let (a, b) = lado(i);
        // Con el lado siguiente se comparte un vértice: solo falla si vuelve sobre sí mismo.
        let (_, c) = lado((i + 1) % n);
        let vuelve = (a[0] - b[0]) * (c[0] - b[0]) + (a[1] - b[1]) * (c[1] - b[1]) > 0.0;
        if a == b || (giro(a, b, c) == 0.0 && vuelve) {
            return Some(b);
        }
        for j in i + 2..n {
            if (j + 1) % n == i {
                continue;
            }
            let (c, d) = lado(j);
            let (g1, g2, g3, g4) = (giro(a, b, c), giro(a, b, d), giro(c, d, a), giro(c, d, b));
            if g1 * g2 < 0.0 && g3 * g4 < 0.0 {
                let k = g3 / (g3 - g4);
                return Some([a[0] + k * (b[0] - a[0]), a[1] + k * (b[1] - a[1])]);
            }
            let toca = [(g1, a, b, c), (g2, a, b, d), (g3, c, d, a), (g4, c, d, b)];
            if let Some(t) = toca.iter().find(|(g, p, q, r)| *g == 0.0 && en_caja(*p, *q, *r)) {
                return Some(t.3);
            }
        }
    }
    None
}

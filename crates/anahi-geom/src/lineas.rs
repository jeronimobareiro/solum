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
/// la cota que devuelve `cota(lugar, cota en esta línea, cota en la otra)`.
fn unir(
    m: &mut Malla,
    desde: FixedVertexHandle,
    hasta: FixedVertexHandle,
    cota: &mut impl FnMut([f64; 2], f64, f64) -> f64,
) {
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
        a = b;
    }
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

/// Corta la malla por los polígonos y deja lo de adentro de algún contorno y de ningún hueco.
///
/// No cambia la superficie: las caras que toca un polígono se fijan antes de cortarlas, y cada
/// vértice nuevo toma la cota que la superficie ya tenía ahí.
pub(crate) fn recortar(
    base: &Malla,
    contornos: &[Vec<[f64; 2]>],
    huecos: &[Vec<[f64; 2]>],
) -> Result<(Vec<Punto>, Vec<Pieza>), InsertionError> {
    let mut m = base.clone();
    let mut caras = BTreeSet::new();
    let lados = |p: &[[f64; 2]]| -> Vec<[Point2<f64>; 2]> {
        (0..p.len())
            .map(|i| [p[i], p[(i + 1) % p.len()]].map(|q| Point2::new(q[0], q[1])))
            .collect()
    };
    for poligono in contornos.iter().chain(huecos) {
        for [p, q] in lados(poligono) {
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
    }
    let fijas = caras.into_iter().flat_map(|f| base.face(f).adjacent_edges());
    for e in fijas.chain(base.convex_hull()) {
        let [a, b] = e.vertices().map(|v| v.fix());
        m.add_constraint(a, b);
    }
    for poligono in contornos.iter().chain(huecos) {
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
            let adentro = en_zona(contornos, huecos, [c.x, c.y]) && v.iter().all(|v| v.data().z.is_finite());
            // Los vértices de la malla original conservan su índice: buscar desde uno es inmediato.
            let cerca = v.iter().map(|v| v.index()).min().filter(|i| *i < base.num_vertices());
            let lugar = match cerca {
                Some(i) => base.locate_with_hint(c, FixedVertexHandle::from_index(i)),
                None => base.locate(c),
            };
            let de = match lugar {
                PositionInTriangulation::OnFace(f) => f.index(),
                PositionInTriangulation::OnEdge(e) => {
                    let e = base.directed_edge(e);
                    e.face().as_inner().or(e.rev().face().as_inner())?.fix().index()
                }
                _ => return None,
            };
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
pub(crate) fn en_zona(contornos: &[Vec<[f64; 2]>], huecos: &[Vec<[f64; 2]>], p: [f64; 2]) -> bool {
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

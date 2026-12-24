// SPDX-License-Identifier: GPL-3.0-or-later
//! Geometría de Solum: TIN con breaklines y contornos, curvas de nivel y explanaciones.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

mod agua;
mod balance;
mod comparacion;
mod corte;
mod explanacion;
mod inclinacion;
mod inglete;
mod lineas;
mod perfil;
mod recortes;
mod restar;
mod simplificar;
mod suavizar;

pub use agua::{Agua, Cuenca, Fin, Recorrido};
pub use balance::{control, equilibrio, se_superponen};
pub use comparacion::{Comparacion, comparar};
pub use corte::{Cortador, Corte};
pub use explanacion::{Abierto, Explanacion, Pieza, Plataforma, Suelo, Talud, Volumen, explanar};
pub use inclinacion::{Inclinacion, inclinacion, redondear};
pub use inglete::Distancias;
pub use lineas::{Cruce, TOLERANCIA_CRUCE, cruce_propio, dentro, paralela};
pub use perfil::{Banqueta, Caida, Franja};
pub use restar::restar;
pub use simplificar::simplificar;
pub use suavizar::suavizar;

use lineas::{Malla, Pieza as Recorte, Zona};
use spade::handles::FixedVertexHandle;
use spade::{
    FloatTriangulation as _, HasPosition, HierarchyHintGenerator, InsertionError, Point2, PositionInTriangulation,
    Triangulation,
};

/// Punto en coordenadas locales (metros, relativas al origen del proyecto).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Punto {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl HasPosition for Punto {
    type Scalar = f64;
    fn position(&self) -> Point2<f64> {
        Point2::new(self.x, self.y)
    }
}

/// Superficie de triángulos irregulares.
#[derive(Clone)]
pub struct Tin {
    /// Puntos y breaklines, sin recortar.
    malla: Malla,
    zona: Zona,
    /// Triángulos después del recorte, antes de limitar el lado.
    piezas: Vec<Recorte>,
    /// Vértices de `caras`. Los que un polígono pone fuera de lo medido no tienen cota (`NaN`)
    /// ni los usa ninguna cara.
    pub vertices: Vec<Punto>,
    /// Triángulos que forman la superficie, sin los que quitó [`Tin::limitar`].
    pub caras: Vec<[usize; 3]>,
    quitadas: BTreeSet<usize>,
    /// Caras de la malla fuera de una superficie que vino con sus triángulos.
    ajenas: BTreeSet<usize>,
    /// Lados que son de una breakline.
    duros: HashSet<(usize, usize)>,
    /// Lados con una sola cara.
    borde: HashSet<(usize, usize)>,
}

/// Un lado que se puede voltear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Volteo {
    pub actual: [[f64; 2]; 2],
    pub nuevo: [[f64; 2]; 2],
    /// Desde el lugar que se pidió hasta el lado.
    pub distancia: f64,
}

/// Resumen de la superficie. Las pendientes son tangentes: 0,05 es 5 %.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Estadisticas {
    /// Área en planta y área siguiendo el terreno.
    pub area: f64,
    pub area_real: f64,
    /// Promedio de los triángulos según su área en planta.
    pub pendiente_media: f64,
    pub pendiente_maxima: f64,
    pub cota_min: f64,
    pub cota_max: f64,
}

impl Tin {
    /// Triangula los puntos e inserta las breaklines (listas de puntos con cota).
    ///
    /// Donde dos breaklines se cruzan, las dos pasan por el mismo vértice con la cota promedio
    /// (ADR 1). Devuelve los cruces donde esas cotas difieren más que [`TOLERANCIA_CRUCE`].
    pub fn nuevo(puntos: &[Punto], breaklines: &[Vec<Punto>]) -> Result<(Self, Vec<Cruce>), InsertionError> {
        let mut malla = Malla::new();
        for p in puntos {
            malla.insert(*p)?;
        }
        let cruces = lineas::breaklines(&mut malla, breaklines)?;
        let mut tin = Self {
            malla,
            zona: Zona::default(),
            piezas: Vec::new(),
            vertices: Vec::new(),
            caras: Vec::new(),
            quitadas: BTreeSet::new(),
            ajenas: BTreeSet::new(),
            duros: HashSet::new(),
            borde: HashSet::new(),
        };
        tin.duros = (tin.malla.undirected_edges())
            .filter(|e| e.is_constraint_edge())
            .map(|e| e.vertices().map(|v| v.index()))
            .map(|[a, b]| (a.min(b), a.max(b)))
            .collect();
        tin.recortar(Vec::new(), Vec::new())?;
        Ok((tin, cruces))
    }

    /// Hace que cada lado sea parte de un triángulo. Los que ya no se pueden, porque cruzan una breakline
    /// o falta una punta, no se fijan. Devuelve cuántos quedaron. Va antes que [`Tin::respetar`].
    pub fn fijar(&mut self, lados: &[[[f64; 2]; 2]]) -> Result<usize, InsertionError> {
        let nudo = |m: &Malla, p: [f64; 2]| match m.locate(Point2::new(p[0], p[1])) {
            PositionInTriangulation::OnVertex(v) => Some(v),
            _ => None,
        };
        let mut quedan = 0;
        for l in lados {
            let [Some(a), Some(b)] = l.map(|p| nudo(&self.malla, p)) else {
                continue;
            };
            if a != b && self.malla.can_add_constraint(a, b) {
                self.malla.add_constraint(a, b);
                quedan += 1;
            }
        }
        if quedan > 0 {
            self.recortar(Vec::new(), Vec::new())?;
        }
        Ok(quedan)
    }

    /// El lado de triángulo más cercano a un lugar y el que lo reemplaza si se lo voltea.
    ///
    /// `None` afuera del terreno, en una breakline, en el borde, o si las dos caras no forman un
    /// cuadrilátero convexo.
    pub fn volteo(&self, [x, y]: [f64; 2]) -> Option<Volteo> {
        self.cota(x, y)?;
        let p = Point2::new(x, y);
        let f = match self.malla.locate(p) {
            PositionInTriangulation::OnFace(f) => self.malla.face(f),
            PositionInTriangulation::OnEdge(e) => self.malla.directed_edge(e).face().as_inner()?,
            _ => return None,
        };
        let e = (f.adjacent_edges().into_iter()).min_by(|a, b| a.distance_2(p).total_cmp(&b.distance_2(p)))?;
        let [a, b] = e.vertices().map(|v| *v.data());
        let [i, j] = e.vertices().map(|v| v.index());
        let otra = e.rev().face().as_inner()?;
        let fuera = |f: usize| self.quitadas.contains(&f);
        if self.duros.contains(&(i.min(j), i.max(j))) || fuera(f.fix().index()) || fuera(otra.fix().index()) {
            return None;
        }
        let (c, d) = (*e.opposite_vertex()?.data(), *e.rev().opposite_vertex()?.data());
        let lado = |p: Punto, q: Punto, r: Punto| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
        // Convexo de verdad: las puntas del lado viejo quedan una a cada lado del nuevo.
        let (s, t) = (lado(c, d, a), lado(c, d, b));
        let minimo = 1e-9 * ((c.x - d.x).powi(2) + (c.y - d.y).powi(2));
        (s * t < 0.0 && s.abs().min(t.abs()) > minimo).then(|| Volteo {
            actual: [a, b].map(|v| [v.x, v.y]),
            nuevo: [c, d].map(|v| [v.x, v.y]),
            distancia: e.distance_2(p).sqrt(),
        })
    }

    /// Vértices que son la punta de un lado de breakline.
    pub fn en_breakline(&self) -> HashSet<usize> {
        self.duros.iter().flat_map(|(a, b)| [*a, *b]).collect()
    }

    /// Usa los triángulos de una superficie ya hecha, donde los puntos y las breaklines lo permitan.
    ///
    /// Los lados se fijan en la malla y lo que esa superficie no cubría queda afuera. Si después se
    /// quita un punto, su hueco se cierra con los vecinos.
    pub fn respetar(&mut self, caras: &[[[f64; 2]; 3]]) -> Result<(), InsertionError> {
        let mut cerca = FixedVertexHandle::from_index(0);
        let mut nudo = |m: &Malla, p: [f64; 2]| match m.locate_with_hint(Point2::new(p[0], p[1]), cerca) {
            PositionInTriangulation::OnVertex(v) => {
                cerca = v;
                Some(v)
            }
            _ => None,
        };
        for c in caras {
            let v = c.map(|p| nudo(&self.malla, p));
            for k in 0..3 {
                if let (Some(a), Some(b)) = (v[k], v[(k + 1) % 3])
                    && a != b
                    && self.malla.can_add_constraint(a, b)
                {
                    self.malla.add_constraint(a, b);
                }
            }
        }
        let cajas: Vec<[f64; 4]> = caras.iter().map(|c| recortes::caja(c)).collect();
        let casillas = recortes::Casillas::nuevas(&cajas);
        self.ajenas = self
            .malla
            .inner_faces()
            .filter(|f| {
                let c = f.center();
                let c = [c.x, c.y];
                !casillas.cerca(&[c[0], c[1], c[0], c[1]]).any(|i| dentro(&caras[i], c))
            })
            .map(|f| f.fix().index())
            .collect();
        self.recortar(Vec::new(), Vec::new())
    }

    /// Deja la superficie dentro de los contornos y fuera de los huecos, sin cambiarle la forma.
    /// Sin contornos llega hasta donde haya puntos. Los polígonos no pueden cruzarse a sí mismos.
    pub fn recortar(
        &mut self,
        contornos: Vec<Vec<[f64; 2]>>,
        huecos: Vec<Vec<[f64; 2]>>,
    ) -> Result<(), InsertionError> {
        let zona = (contornos, huecos);
        (self.vertices, self.piezas) = if zona.0.is_empty() && zona.1.is_empty() {
            (
                self.malla.vertices().map(|v| *v.data()).collect(),
                self.malla
                    .inner_faces()
                    .map(|f| (f.vertices().map(|v| v.index()), f.fix().index()))
                    .collect(),
            )
        } else {
            lineas::recortar(&self.malla, &[&zona])?
        };
        self.zona = zona;
        self.limitar(None);
        Ok(())
    }

    /// La misma superficie con otros contornos y huecos además de los suyos. Hay que volver a limitarla.
    pub fn recortada(&self, contornos: Vec<Vec<[f64; 2]>>, huecos: Vec<Vec<[f64; 2]>>) -> Result<Self, InsertionError> {
        let mut nueva = self.clone();
        (nueva.vertices, nueva.piezas) = lineas::recortar(&self.malla, &[&self.zona, &(contornos, huecos)])?;
        nueva.limitar(None);
        Ok(nueva)
    }

    /// Agrega líneas que siguen la superficie tal como está, sin cambiarle la forma. Va antes que
    /// [`Tin::recortar`]. Lo que queda afuera de los puntos no se agrega.
    pub fn apoyar(&mut self, lineas: &[Vec<[f64; 2]>]) -> Result<(), InsertionError> {
        let a = lineas::apoyar(&self.malla, lineas)?;
        let par = |a: usize, b: usize| (a.min(b), a.max(b));
        let lugar = |i: usize| a.malla.vertex(FixedVertexHandle::from_index(i)).position();
        // Una breakline que estas líneas cruzan queda partida: sus pedazos siguen siendo breakline.
        let nuevos: Vec<usize> = (self.malla.num_vertices()..a.malla.num_vertices()).collect();
        let mut duros = HashSet::new();
        for (i, j) in &self.duros {
            let [p, q] = [*i, *j].map(FixedVertexHandle::from_index);
            if a.malla.get_edge_from_neighbors(p, q).is_some() {
                duros.insert((*i, *j));
                continue;
            }
            let (p, q) = (lugar(*i), lugar(*j));
            let (d, l2) = (Point2::new(q.x - p.x, q.y - p.y), p.distance_2(q));
            let mut pasa: Vec<(f64, usize)> = (nuevos.iter())
                .map(|k| (*k, lugar(*k)))
                .map(|(k, r)| (k, Point2::new(r.x - p.x, r.y - p.y)))
                .filter(|(_, r)| (r.x * d.y - r.y * d.x).abs() < 1e-7 * l2.sqrt())
                .map(|(k, r)| ((r.x * d.x + r.y * d.y) / l2, k))
                .filter(|(t, _)| (0.0..=1.0).contains(t))
                .chain([(0.0, *i), (1.0, *j)])
                .collect();
            pasa.sort_by(|a, b| a.0.total_cmp(&b.0));
            duros.extend(pasa.windows(2).map(|w| par(w[0].1, w[1].1)));
        }
        duros.extend(a.lados.iter().map(|(i, j)| par(*i, *j)));
        self.duros = duros;
        self.ajenas = (a.de.iter().zip(a.malla.inner_faces()))
            .filter(|(de, _)| de.is_some_and(|f| self.ajenas.contains(&f)))
            .map(|(_, f)| f.fix().index())
            .collect();
        self.malla = a.malla;
        self.recortar(Vec::new(), Vec::new())
    }

    /// Quita desde el borde los triángulos cuyo lado exterior pasa de `lado` metros.
    ///
    /// La triangulación cierra siempre un contorno convexo; en un levantamiento con entrantes
    /// eso inventa terreno donde nadie midió. Un lado que es breakline no se quita.
    pub fn limitar(&mut self, lado: Option<f64>) {
        let caras: Vec<(usize, [usize; 3])> = self
            .malla
            .inner_faces()
            .map(|f| (f.fix().index(), f.vertices().map(|v| v.index())))
            .collect();
        let par = |a: usize, b: usize| (a.min(b), a.max(b));
        let mut quitada: Vec<bool> = caras.iter().map(|(i, _)| self.ajenas.contains(i)).collect();
        if let Some(lado) = lado {
            let mut vecinas: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
            for (i, (_, c)) in caras.iter().enumerate() {
                for k in 0..3 {
                    vecinas.entry(par(c[k], c[(k + 1) % 3])).or_default().push(i);
                }
            }
            let sale = |(a, b): (usize, usize)| {
                let [p, q] = [a, b].map(|i| self.malla.vertex(FixedVertexHandle::from_index(i)).position());
                (p.x - q.x).hypot(p.y - q.y) > lado && !self.duros.contains(&(a, b))
            };
            let queda = |v: &[usize]| v.iter().filter(|i| !quitada[**i]).count();
            let mut borde: Vec<_> = vecinas.iter().filter(|(_, v)| queda(v) == 1).map(|(l, _)| *l).collect();
            while let Some(l) = borde.pop() {
                let Some(i) = vecinas[&l].iter().copied().find(|i| !quitada[*i]).filter(|_| sale(l)) else {
                    continue;
                };
                quitada[i] = true;
                let c = caras[i].1;
                borde.extend((0..3).map(|k| par(c[k], c[(k + 1) % 3])));
            }
        }
        self.quitadas = (0..caras.len()).filter(|i| quitada[*i]).map(|i| caras[i].0).collect();
        self.caras = self
            .piezas
            .iter()
            .filter(|(_, de)| !self.quitadas.contains(de))
            .map(|(c, _)| *c)
            .collect();
        self.borde.clear();
        for c in &self.caras {
            for k in 0..3 {
                let l = par(c[k], c[(k + 1) % 3]);
                if !self.borde.remove(&l) {
                    self.borde.insert(l);
                }
            }
        }
    }

    /// ¿Termina la superficie en ese lado?
    pub fn es_borde(&self, a: usize, b: usize) -> bool {
        self.borde.contains(&(a.min(b), a.max(b)))
    }

    /// Largo mediano de los lados, para proponer un límite acorde a la densidad del levantamiento.
    pub fn lado_mediano(&self) -> f64 {
        let mut l: Vec<f64> = self.malla.undirected_edges().map(|e| e.length_2().sqrt()).collect();
        l.sort_by(f64::total_cmp);
        l.get(l.len() / 2).copied().unwrap_or(0.0)
    }

    /// Cota interpolada, o `None` fuera de la superficie (no se extrapola).
    pub fn cota(&self, x: f64, y: f64) -> Option<f64> {
        if !lineas::en_zona(&self.zona, [x, y]) {
            return None;
        }
        let p = Point2::new(x, y);
        if !self.quitadas.is_empty() {
            let fuera = |f: Option<usize>| f.is_none_or(|f| self.quitadas.contains(&f));
            match self.malla.locate(p) {
                PositionInTriangulation::OnFace(f) if fuera(Some(f.index())) => return None,
                PositionInTriangulation::OnEdge(e) => {
                    let e = self.malla.directed_edge(e);
                    let (a, b) = (e.face().as_inner(), e.rev().face().as_inner());
                    if fuera(a.map(|f| f.fix().index())) && fuera(b.map(|f| f.fix().index())) {
                        return None;
                    }
                }
                _ => {}
            }
        }
        self.malla.barycentric().interpolate(|v| v.data().z, p)
    }

    pub fn estadisticas(&self) -> Estadisticas {
        let mut e = Estadisticas {
            cota_min: f64::INFINITY,
            cota_max: f64::NEG_INFINITY,
            ..Estadisticas::default()
        };
        for c in &self.caras {
            let [a, b, d] = c.map(|i| self.vertices[i]);
            let (u, v) = ([b.x - a.x, b.y - a.y, b.z - a.z], [d.x - a.x, d.y - a.y, d.z - a.z]);
            // Producto vectorial: su componente vertical es el doble del área en planta.
            let normal = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let (horizontal, planta) = (normal[0].hypot(normal[1]), normal[2].abs());
            e.area += planta / 2.0;
            e.area_real += planta.hypot(horizontal) / 2.0;
            e.pendiente_media += horizontal / 2.0;
            // Una astilla del recorte no tiene pendiente confiable.
            if planta > 1e-6 {
                e.pendiente_maxima = e.pendiente_maxima.max(horizontal / planta);
            }
            for p in [a, b, d] {
                e.cota_min = e.cota_min.min(p.z);
                e.cota_max = e.cota_max.max(p.z);
            }
        }
        if self.caras.is_empty() {
            return Estadisticas::default();
        }
        e.pendiente_media /= e.area.max(f64::MIN_POSITIVE);
        e
    }

    /// Curva de nivel: polilíneas donde la superficie corta la cota `nivel`.
    ///
    /// Un vértice con cota igual al nivel cuenta como «arriba», así cada triángulo se corta
    /// en cero o en dos aristas y las cadenas cierran sin casos especiales.
    pub fn curva(&self, nivel: f64) -> Vec<Vec<[f64; 2]>> {
        type Arista = (usize, usize);
        let mut vecinos: BTreeMap<Arista, Vec<Arista>> = BTreeMap::new();
        for c in &self.caras {
            let mut cortes = Vec::with_capacity(2);
            for k in 0..3 {
                let (i, j) = (c[k], c[(k + 1) % 3]);
                if (self.vertices[i].z >= nivel) != (self.vertices[j].z >= nivel) {
                    cortes.push((i.min(j), i.max(j)));
                }
            }
            if let [a, b] = cortes[..] {
                vecinos.entry(a).or_default().push(b);
                vecinos.entry(b).or_default().push(a);
            }
        }
        let punto = |(i, j): Arista| {
            let (a, b) = (self.vertices[i], self.vertices[j]);
            let t = (nivel - a.z) / (b.z - a.z);
            [a.x + t * (b.x - a.x), a.y + t * (b.y - a.y)]
        };
        // Primero las abiertas, desde sus extremos; después las cerradas.
        let mut inicios: Vec<Arista> = vecinos.iter().filter(|(_, v)| v.len() == 1).map(|(k, _)| *k).collect();
        inicios.extend(vecinos.keys().copied());
        let mut lineas = Vec::new();
        for inicio in inicios {
            let mut actual = inicio;
            let mut linea = vec![punto(actual)];
            while let Some(sig) = vecinos.get_mut(&actual).and_then(Vec::pop) {
                if let Some(v) = vecinos.get_mut(&sig)
                    && let Some(k) = v.iter().position(|a| *a == actual)
                {
                    v.swap_remove(k);
                }
                linea.push(punto(sig));
                actual = sig;
            }
            if linea.len() > 1 {
                lineas.push(linea);
            }
        }
        lineas
    }
}

/// Qué cota queda cuando varios puntos ocupan el mismo lugar (ADR 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repetidos {
    Promedio,
    Primero,
    Ultimo,
    Minima,
    Maxima,
}

impl Repetidos {
    pub const TODOS: [Self; 5] = [Self::Promedio, Self::Primero, Self::Ultimo, Self::Minima, Self::Maxima];

    /// Nombre estable para los archivos.
    pub fn clave(self) -> &'static str {
        match self {
            Self::Promedio => "promedio",
            Self::Primero => "primero",
            Self::Ultimo => "ultimo",
            Self::Minima => "minima",
            Self::Maxima => "maxima",
        }
    }

    pub fn de_clave(s: &str) -> Option<Self> {
        Self::TODOS.into_iter().find(|r| r.clave() == s)
    }
}

/// Grupos de puntos que distan menos de `tolerancia` en planta del primero de su grupo.
/// Solo trae los grupos de dos o más.
pub fn repetidos(puntos: &[Punto], tolerancia: f64) -> Vec<Vec<usize>> {
    let celda = |p: &Punto| ((p.x / tolerancia).floor() as i64, (p.y / tolerancia).floor() as i64);
    let mut primeros: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut grupos: Vec<Vec<usize>> = Vec::new();
    for (i, p) in puntos.iter().enumerate() {
        let (cx, cy) = celda(p);
        let cerca = (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dy| (cx + dx, cy + dy)))
            .filter_map(|c| primeros.get(&c))
            .flatten()
            .copied()
            .find(|g| {
                let q = puntos[grupos[*g][0]];
                (p.x - q.x).hypot(p.y - q.y) < tolerancia
            });
        if let Some(g) = cerca {
            grupos[g].push(i);
        } else {
            primeros.entry((cx, cy)).or_default().push(grupos.len());
            grupos.push(vec![i]);
        }
    }
    grupos.retain(|g| g.len() > 1);
    grupos
}

/// Deja un punto por lugar, en la posición del primero y con la cota que dice `regla`.
pub fn unificar(puntos: &[Punto], tolerancia: f64, regla: Repetidos) -> Vec<Punto> {
    let mut salida: Vec<Option<Punto>> = puntos.iter().copied().map(Some).collect();
    for g in repetidos(puntos, tolerancia) {
        let z = g.iter().map(|i| puntos[*i].z);
        let cota = match regla {
            Repetidos::Promedio => z.sum::<f64>() / g.len() as f64,
            Repetidos::Primero => puntos[g[0]].z,
            Repetidos::Ultimo => puntos[g[g.len() - 1]].z,
            Repetidos::Minima => z.fold(f64::INFINITY, f64::min),
            Repetidos::Maxima => z.fold(f64::NEG_INFINITY, f64::max),
        };
        for i in &g[1..] {
            salida[*i] = None;
        }
        salida[g[0]] = Some(Punto {
            z: cota,
            ..puntos[g[0]]
        });
    }
    salida.into_iter().flatten().collect()
}

/// Por qué un punto llama la atención. Solo se señala: excluirlo lo decide la persona (ADR 2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Atipico {
    /// Está muy lejos del resto en planta.
    Lejos,
    /// Su cota difiere tantos metros de la de sus vecinos.
    Cota(f64),
}

fn mediana(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

/// Señala puntos alejados y cotas que no siguen a sus vecinos en la triangulación.
///
/// De cada punto se toma su diferencia con el vecino que queda en el primer tercio de los más
/// parecidos: así ni una ladera ni un borde con vecinos lejanos dan falsas alarmas, y dos puntos
/// malos juntos no se tapan entre sí. Se la compara con la diferencia típica del levantamiento;
/// nunca señala menos de 1 m.
pub fn atipicos(puntos: &[Punto]) -> Vec<(usize, Atipico)> {
    if puntos.len() < 8 {
        return Vec::new();
    }
    let lejos_en = |eje: fn(&Punto) -> f64| {
        let m = mediana(&mut puntos.iter().map(eje).collect::<Vec<_>>());
        let d = mediana(&mut puntos.iter().map(|p| (eje(p) - m).abs()).collect::<Vec<_>>());
        move |p: &Punto| (eje(p) - m).abs() > 20.0 * d.max(1.0)
    };
    let (lx, ly) = (lejos_en(|p| p.x), lejos_en(|p| p.y));
    let mut salida = Vec::new();
    let mut malla = spade::DelaunayTriangulation::<Punto, (), (), (), HierarchyHintGenerator<f64>>::new();
    let mut indices: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, p) in puntos.iter().enumerate() {
        if lx(p) || ly(p) {
            salida.push((i, Atipico::Lejos));
        } else if let Ok(v) = malla.insert(*p) {
            indices.entry(v.index()).or_default().push(i);
        }
    }
    let lado = mediana(
        &mut malla
            .undirected_edges()
            .map(|e| e.length_2().sqrt())
            .collect::<Vec<_>>(),
    );
    let saltos: Vec<(usize, f64)> = malla
        .vertices()
        .flat_map(|v| {
            // El contorno convexo une puntos lejanos: esos no dicen nada, salvo que no haya otros.
            let mut vecinos: Vec<f64> = v
                .out_edges()
                .filter(|e| e.length_2().sqrt() <= 3.0 * lado)
                .map(|e| e.to().data().z)
                .collect();
            if vecinos.is_empty() {
                vecinos = v.out_edges().map(|e| e.to().data().z).collect();
            }
            indices[&v.index()]
                .iter()
                .filter_map(|i| {
                    let mut d: Vec<f64> = vecinos.iter().map(|z| puntos[*i].z - z).collect();
                    d.sort_by(|a, b| a.abs().total_cmp(&b.abs()));
                    Some((*i, *d.get(d.len() / 3)?))
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let tipico = mediana(&mut saltos.iter().map(|(_, d)| d.abs()).collect::<Vec<_>>());
    let limite = (6.0 * tipico).max(1.0);
    salida.extend(
        saltos
            .into_iter()
            .filter(|(_, d)| d.abs() > limite)
            .map(|(i, d)| (i, Atipico::Cota(d))),
    );
    salida.sort_by_key(|(i, _)| *i);
    salida
}

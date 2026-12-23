// SPDX-License-Identifier: GPL-3.0-or-later
//! Geometría mínima de la Fase 0: TIN, curvas de nivel y una plataforma rectangular.
//!
//! Alcance de prueba. El volumen se calcula por grilla; el método exacto TIN contra TIN
//! es del hito 5 de la Fase 1.

use std::collections::{BTreeMap, BTreeSet, HashMap};

mod lineas;

pub use lineas::{Cruce, TOLERANCIA_CRUCE, cruce_propio, dentro};

use lineas::{Malla, Pieza};
use spade::handles::FixedVertexHandle;
use spade::{FloatTriangulation as _, HasPosition, InsertionError, Point2, PositionInTriangulation, Triangulation};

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
pub struct Tin {
    /// Puntos y breaklines, sin recortar.
    malla: Malla,
    contornos: Vec<Vec<[f64; 2]>>,
    huecos: Vec<Vec<[f64; 2]>>,
    /// Triángulos después del recorte, antes de limitar el lado.
    piezas: Vec<Pieza>,
    /// Vértices de `caras`. Los que un polígono pone fuera de lo medido no tienen cota (`NaN`)
    /// ni los usa ninguna cara.
    pub vertices: Vec<Punto>,
    /// Triángulos que forman la superficie, sin los que quitó [`Tin::limitar`].
    pub caras: Vec<[usize; 3]>,
    quitadas: BTreeSet<usize>,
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
            contornos: Vec::new(),
            huecos: Vec::new(),
            piezas: Vec::new(),
            vertices: Vec::new(),
            caras: Vec::new(),
            quitadas: BTreeSet::new(),
        };
        tin.recortar(Vec::new(), Vec::new())?;
        Ok((tin, cruces))
    }

    /// Deja la superficie dentro de los contornos y fuera de los huecos, sin cambiarle la forma.
    /// Sin contornos llega hasta donde haya puntos. Los polígonos no pueden cruzarse a sí mismos.
    pub fn recortar(
        &mut self,
        contornos: Vec<Vec<[f64; 2]>>,
        huecos: Vec<Vec<[f64; 2]>>,
    ) -> Result<(), InsertionError> {
        (self.vertices, self.piezas) = if contornos.is_empty() && huecos.is_empty() {
            (
                self.malla.vertices().map(|v| *v.data()).collect(),
                self.malla
                    .inner_faces()
                    .map(|f| (f.vertices().map(|v| v.index()), f.fix().index()))
                    .collect(),
            )
        } else {
            lineas::recortar(&self.malla, &contornos, &huecos)?
        };
        (self.contornos, self.huecos) = (contornos, huecos);
        self.limitar(None);
        Ok(())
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
        let mut quitada = vec![false; caras.len()];
        if let Some(lado) = lado {
            let fijas: BTreeSet<_> = self
                .malla
                .undirected_edges()
                .filter(|e| e.is_constraint_edge())
                .map(|e| e.vertices().map(|v| v.index()))
                .map(|[a, b]| par(a, b))
                .collect();
            let mut vecinas: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
            for (i, (_, c)) in caras.iter().enumerate() {
                for k in 0..3 {
                    vecinas.entry(par(c[k], c[(k + 1) % 3])).or_default().push(i);
                }
            }
            let sale = |(a, b): (usize, usize)| {
                let [p, q] = [a, b].map(|i| self.malla.vertex(FixedVertexHandle::from_index(i)).position());
                (p.x - q.x).hypot(p.y - q.y) > lado && !fijas.contains(&(a, b))
            };
            let mut borde: Vec<_> = vecinas.iter().filter(|(_, v)| v.len() == 1).map(|(l, _)| *l).collect();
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
    }

    /// Largo mediano de los lados, para proponer un límite acorde a la densidad del levantamiento.
    pub fn lado_mediano(&self) -> f64 {
        let mut l: Vec<f64> = self.malla.undirected_edges().map(|e| e.length_2().sqrt()).collect();
        l.sort_by(f64::total_cmp);
        l.get(l.len() / 2).copied().unwrap_or(0.0)
    }

    /// Cota interpolada, o `None` fuera de la superficie (no se extrapola).
    pub fn cota(&self, x: f64, y: f64) -> Option<f64> {
        if !lineas::en_zona(&self.contornos, &self.huecos, [x, y]) {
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
    let mut malla = spade::DelaunayTriangulation::<Punto>::new();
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

/// Plataforma rectangular con esquinas en inglete.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plataforma {
    pub centro: [f64; 2],
    pub largo: f64,
    pub ancho: f64,
    pub cota: f64,
    /// Talud horizontal:vertical de corte y de relleno.
    pub talud_corte: f64,
    pub talud_relleno: f64,
}

/// Qué le pasa al terreno en un lugar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Suelo {
    Natural,
    Corte,
    Relleno,
}

/// Parte de un polígono convexo donde `f`, que es lineal, no es negativa.
fn recorte(v: &[[f64; 4]], f: impl Fn(&[f64; 4]) -> f64) -> Vec<[f64; 4]> {
    let mut salida = Vec::with_capacity(v.len() + 1);
    for (i, p) in v.iter().enumerate() {
        let q = &v[(i + 1) % v.len()];
        let (a, b) = (f(p), f(q));
        if a >= 0.0 {
            salida.push(*p);
        }
        if (a > 0.0 && b < 0.0) || (a < 0.0 && b > 0.0) {
            let k = a / (a - b);
            salida.push(std::array::from_fn(|i| p[i] + k * (q[i] - p[i])));
        }
    }
    salida
}

/// Un punto del borde de la plataforma con su pie de talud.
#[derive(Clone, Copy, Debug)]
pub struct Talud {
    pub borde: [f64; 2],
    /// `None` si el talud sale del levantamiento sin encontrar el terreno.
    pub pie: Option<[f64; 2]>,
    pub corte: bool,
}

/// Volúmenes sin ajustar, en cuadrícula.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Volumen {
    pub corte: f64,
    pub relleno: f64,
    /// Celdas de talud o plataforma sin terreno debajo: el volumen es parcial.
    pub celdas_sin_terreno: usize,
}

impl Plataforma {
    /// Distancia en inglete al rectángulo (0 adentro).
    pub fn distancia(&self, x: f64, y: f64) -> f64 {
        let dx = (x - self.centro[0]).abs() - self.largo / 2.0;
        let dy = (y - self.centro[1]).abs() - self.ancho / 2.0;
        dx.max(dy).max(0.0)
    }

    /// Superficie final: mediana entre talud de relleno, terreno y talud de corte.
    pub fn cota_final(&self, x: f64, y: f64, terreno: f64) -> f64 {
        let d = self.distancia(x, y);
        let techo = self.cota + d / self.talud_corte;
        let piso = self.cota - d / self.talud_relleno;
        terreno.max(piso).min(techo)
    }

    /// Parte un triángulo del terreno por las aristas de la plataforma, sus ingletes, el pie de
    /// talud y la línea de paso, y entrega cada pieza plana con lo que le pasa.
    ///
    /// Los vértices son x, y, cota del terreno y cota final. Es exacto: dentro de cada pieza las
    /// dos superficies son planos.
    pub fn partir(&self, t: [Punto; 3], mut salida: impl FnMut(Suelo, &[[f64; 4]])) {
        let (a, b) = (self.largo / 2.0, self.ancho / 2.0);
        let (techo, piso) = (
            |d: f64| self.cota + d / self.talud_corte,
            |d: f64| self.cota - d / self.talud_relleno,
        );
        // Lejos de la obra, sin cortar nada: ni en su punto más cercano la alcanza un talud.
        let (mut x, mut y, mut z) = ([f64::MAX, f64::MIN], [f64::MAX, f64::MIN], [f64::MAX, f64::MIN]);
        for p in &t {
            for (r, v) in [(&mut x, p.x), (&mut y, p.y), (&mut z, p.z)] {
                *r = [r[0].min(v), r[1].max(v)];
            }
        }
        let d = self.distancia(self.centro[0].clamp(x[0], x[1]), self.centro[1].clamp(y[0], y[1]));
        if z[1] <= techo(d) && z[0] >= piso(d) {
            salida(Suelo::Natural, &t.map(|p| [p.x, p.y, p.z, p.z]));
            return;
        }
        let t = t.map(|p| [p.x, p.y, p.z, p.z]);
        // Distancia con signo a cada lado, hacia afuera.
        type Lado<'a> = &'a dyn Fn(&[f64; 4]) -> f64;
        let lados: [Lado; 4] = [
            &|p| p[0] - self.centro[0] - a,
            &|p| self.centro[0] - p[0] - a,
            &|p| p[1] - self.centro[1] - b,
            &|p| self.centro[1] - p[1] - b,
        ];
        // Zona 4: la plataforma. Las otras, el talud de cada lado hasta los ingletes.
        for zona in 0..=4 {
            let mut v = t.to_vec();
            for k in 0..4 {
                v = match lados.get(zona) {
                    None => recorte(&v, |p| -lados[k](p)),
                    Some(l) if k == zona => recorte(&v, l),
                    Some(l) => recorte(&v, |p| l(p) - lados[k](p)),
                };
            }
            let d = |p: &[f64; 4]| lados.get(zona).map_or(0.0, |l| l(p).max(0.0));
            let sobra = |p: &[f64; 4]| p[2] - techo(d(p));
            let falta = |p: &[f64; 4]| piso(d(p)) - p[2];
            let resto = recorte(&recorte(&v, |p| -sobra(p)), |p| -falta(p));
            for (suelo, mut v) in [
                (Suelo::Corte, recorte(&v, sobra)),
                (Suelo::Relleno, recorte(&v, falta)),
                (Suelo::Natural, resto),
            ] {
                for p in &mut v {
                    p[3] = match suelo {
                        Suelo::Corte => techo(d(p)),
                        Suelo::Relleno => piso(d(p)),
                        Suelo::Natural => p[2],
                    };
                }
                // Un corte justo por un vértice o una arista deja piezas sin área.
                let area: f64 = (0..v.len())
                    .map(|i| (v[i], v[(i + 1) % v.len()]))
                    .map(|(p, q)| (p[0] - v[0][0]) * (q[1] - v[0][1]) - (q[0] - v[0][0]) * (p[1] - v[0][1]))
                    .sum();
                if area.abs() > 1e-9 {
                    salida(suelo, &v);
                }
            }
        }
    }

    /// Volumen por grilla de celdas de lado `paso`, evaluadas en su centro.
    pub fn volumen(&self, terreno: impl Fn(f64, f64) -> Option<f64>, margen: f64, paso: f64) -> Volumen {
        let (sx, sy) = (self.largo / 2.0 + margen, self.ancho / 2.0 + margen);
        let (nx, ny) = (celdas(2.0 * sx / paso), celdas(2.0 * sy / paso));
        let mut v = Volumen::default();
        for j in 0..ny {
            for i in 0..nx {
                let x = self.centro[0] - sx + (f64::from(i) + 0.5) * paso;
                let y = self.centro[1] - sy + (f64::from(j) + 0.5) * paso;
                match terreno(x, y) {
                    Some(z) => {
                        let dz = self.cota_final(x, y, z) - z;
                        if dz > 0.0 {
                            v.relleno += dz;
                        } else {
                            v.corte -= dz;
                        }
                    }
                    None => v.celdas_sin_terreno += 1,
                }
            }
        }
        v.corte *= paso * paso;
        v.relleno *= paso * paso;
        v
    }

    /// Pie de talud alrededor de la plataforma, con una línea cada `paso` metros.
    pub fn taludes(&self, terreno: impl Fn(f64, f64) -> Option<f64>, paso: f64) -> Vec<Talud> {
        let (a, b) = (self.largo / 2.0, self.ancho / 2.0);
        let esquinas = [[-a, -b], [a, -b], [a, b], [-a, b]];
        let normales = [[0.0, -1.0], [1.0, 0.0], [0.0, 1.0], [-1.0, 0.0]];
        let mut salida = Vec::new();
        for k in 0..4 {
            let (p, q) = (esquinas[k], esquinas[(k + 1) % 4]);
            let (n, previa) = (normales[k], normales[(k + 3) % 4]);
            let n_tramos = celdas((q[0] - p[0]).hypot(q[1] - p[1]) / paso).max(1);
            for i in 0..n_tramos {
                let t = f64::from(i) / f64::from(n_tramos);
                let borde = [
                    self.centro[0] + p[0] + t * (q[0] - p[0]),
                    self.centro[1] + p[1] + t * (q[1] - p[1]),
                ];
                // En la esquina, la dirección del inglete es la suma de las dos normales.
                let dir = if i == 0 {
                    [n[0] + previa[0], n[1] + previa[1]]
                } else {
                    n
                };
                salida.extend(self.talud(borde, dir, &terreno));
            }
        }
        salida
    }

    fn talud(&self, borde: [f64; 2], dir: [f64; 2], terreno: &impl Fn(f64, f64) -> Option<f64>) -> Option<Talud> {
        let en = |d: f64| terreno(borde[0] + dir[0] * d, borde[1] + dir[1] * d);
        let corte = en(0.0)? > self.cota;
        // Positivo mientras el talud no llegó al terreno.
        let falta = |d: f64| {
            en(d).map(|z| {
                if corte {
                    z - (self.cota + d / self.talud_corte)
                } else {
                    self.cota - d / self.talud_relleno - z
                }
            })
        };
        let (mut d0, avance) = (0.0, 0.25);
        let pie = loop {
            let d1 = d0 + avance;
            match falta(d1) {
                None => break None,
                Some(f) if f <= 0.0 => {
                    let (mut lo, mut hi) = (d0, d1);
                    for _ in 0..50 {
                        let m = f64::midpoint(lo, hi);
                        if falta(m).is_some_and(|f| f > 0.0) {
                            lo = m
                        } else {
                            hi = m
                        }
                    }
                    break Some([borde[0] + dir[0] * hi, borde[1] + dir[1] * hi]);
                }
                Some(_) => d0 = d1,
            }
        };
        Some(Talud { borde, pie, corte })
    }
}

/// Cantidad de celdas para cubrir una razón positiva; satura en vez de dar la vuelta.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // acotado en la línea
fn celdas(razon: f64) -> u32 {
    (razon - 1e-9).ceil().clamp(0.0, 100_000.0) as u32
}

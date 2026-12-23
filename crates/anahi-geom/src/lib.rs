// SPDX-License-Identifier: GPL-3.0-or-later
//! Geometría mínima de la Fase 0: TIN, curvas de nivel y una plataforma rectangular.
//!
//! Alcance de prueba. El volumen se calcula por grilla; el método exacto TIN contra TIN
//! es del hito 5 de la Fase 1.

use std::collections::BTreeMap;

use spade::{
    ConstrainedDelaunayTriangulation, FloatTriangulation as _, HasPosition, InsertionError, Point2, Triangulation,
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
pub struct Tin {
    malla: ConstrainedDelaunayTriangulation<Punto>,
    pub vertices: Vec<Punto>,
    pub caras: Vec<[usize; 3]>,
}

impl Tin {
    /// Triangula los puntos e inserta las breaklines (listas de puntos con cota).
    ///
    /// Una breakline que cruza a otra se omite y se cuenta en el segundo valor: la política
    /// de cruces (ADR 1) es del hito 2.
    pub fn nuevo(puntos: &[Punto], breaklines: &[Vec<Punto>]) -> Result<(Self, usize), InsertionError> {
        let mut malla = ConstrainedDelaunayTriangulation::<Punto>::new();
        for p in puntos {
            malla.insert(*p)?;
        }
        let mut omitidas = 0;
        for linea in breaklines {
            let mut anterior = None;
            for p in linea {
                let v = malla.insert(*p)?;
                if let Some(a) = anterior
                    && a != v
                {
                    if malla.can_add_constraint(a, v) {
                        malla.add_constraint(a, v);
                    } else {
                        omitidas += 1;
                    }
                }
                anterior = Some(v);
            }
        }
        let vertices = malla.vertices().map(|v| *v.data()).collect();
        let caras = malla.inner_faces().map(|f| f.vertices().map(|v| v.index())).collect();
        Ok((Self { malla, vertices, caras }, omitidas))
    }

    /// Cota interpolada, o `None` fuera de la triangulación (no se extrapola).
    pub fn cota(&self, x: f64, y: f64) -> Option<f64> {
        self.malla.barycentric().interpolate(|v| v.data().z, Point2::new(x, y))
    }

    /// Área en planta.
    pub fn area(&self) -> f64 {
        self.caras.iter().map(|c| self.area_cara(c)).sum()
    }

    fn area_cara(&self, c: &[usize; 3]) -> f64 {
        let [a, b, d] = c.map(|i| self.vertices[i]);
        ((b.x - a.x) * (d.y - a.y) - (d.x - a.x) * (b.y - a.y)).abs() / 2.0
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

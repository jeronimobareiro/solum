// SPDX-License-Identifier: GPL-3.0-or-later
//! El eje en planta: rectas, curvas circulares y clotoides a partir de sus vértices.

use std::f64::consts::{PI, TAU};
use std::fmt;

/// Menos que esto no es un tramo: es redondeo.
const NADA: f64 = 1e-6;

/// Vértice de la poligonal: donde se cortan las dos rectas que la curva une.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vertice {
    pub punto: [f64; 2],
    /// Radio de la curva circular. Cero deja el quiebre sin curva.
    pub radio: f64,
    /// Largo de la clotoide de entrada y de la de salida. Cero es sin clotoide.
    pub clotoides: [f64; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clase {
    Recta,
    Arco,
    Clotoide,
}

/// Parte del eje donde la curvatura cambia parejo de `curvatura[0]` a `curvatura[1]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tramo {
    /// Distancia sobre el eje desde el comienzo.
    pub desde: f64,
    pub largo: f64,
    pub punto: [f64; 2],
    pub acimut: f64,
    /// Inversa del radio, positiva si dobla a la derecha.
    pub curvatura: [f64; 2],
    /// El vértice que redondea, o el que sigue si es una recta.
    pub vertice: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lugar {
    pub punto: [f64; 2],
    pub acimut: f64,
    pub curvatura: f64,
}

impl Lugar {
    /// A qué distancia del eje, hacia ese lado (1 a la derecha, −1 a la izquierda), está la línea.
    pub fn alcanzar(&self, signo: f64, linea: &[[f64; 2]]) -> Option<f64> {
        let [ox, oy] = self.punto;
        let [px, py] = self.al_costado(signo);
        let (nx, ny) = (px - ox, py - oy);
        (linea.windows(2))
            .filter_map(|w| {
                let ([ax, ay], [bx, by]) = ([w[0][0] - ox, w[0][1] - oy], [w[1][0] - ox, w[1][1] - oy]);
                // Lo que avanza cada punta a lo largo del eje: el lado se cruza donde vale cero.
                let (a, b) = (ax * ny - ay * nx, bx * ny - by * nx);
                // Una línea que termina justo en este lugar no se pierde por el redondeo.
                if a == b || (a * b > 0.0 && a.abs().min(b.abs()) > 1e-3) {
                    return None;
                }
                let k = (a / (a - b)).clamp(0.0, 1.0);
                let d = (ax + k * (bx - ax)) * nx + (ay + k * (by - ay)) * ny;
                (d > 0.0).then_some(d)
            })
            .min_by(f64::total_cmp)
    }

    /// Punto a `desvio` del eje, a escuadra. Positivo es a la derecha.
    pub fn al_costado(&self, desvio: f64) -> [f64; 2] {
        let (s, c) = self.acimut.sin_cos();
        [self.punto[0] + desvio * c, self.punto[1] - desvio * s]
    }
}

/// Por qué los vértices no forman un eje. `vertice` cuenta desde cero.
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    Pocos,
    Dato {
        vertice: usize,
    },
    Repetido {
        vertice: usize,
    },
    /// El eje vuelve sobre sí mismo.
    Vuelta {
        vertice: usize,
    },
    /// Las clotoides solas ya giran más que el vértice.
    ClotoidesLargas {
        vertice: usize,
        maximo: f64,
    },
    /// Entre este vértice y el siguiente faltan metros para las dos curvas.
    NoEntra {
        vertice: usize,
        faltan: f64,
    },
}

/// Con dos decimales y coma.
pub(crate) fn metros(v: f64) -> String {
    format!("{v:.2}").replace('.', ",")
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pocos => write!(f, "Un eje necesita al menos dos vértices."),
            Self::Dato { vertice } => write!(f, "El vértice {} tiene un dato que no sirve.", vertice + 1),
            Self::Repetido { vertice } => {
                write!(
                    f,
                    "Los vértices {} y {} están en el mismo lugar.",
                    vertice + 1,
                    vertice + 2
                )
            }
            Self::Vuelta { vertice } => write!(f, "En el vértice {} el eje vuelve sobre sí mismo.", vertice + 1),
            Self::ClotoidesLargas { vertice, maximo } => write!(
                f,
                "En el vértice {} las clotoides no entran: entre las dos pueden medir hasta {} m.",
                vertice + 1,
                metros(*maximo)
            ),
            Self::NoEntra { vertice, faltan } => write!(
                f,
                "Entre los vértices {} y {} faltan {} m para que entren las curvas.",
                vertice + 1,
                vertice + 2,
                metros(*faltan)
            ),
        }
    }
}

impl std::error::Error for Error {}

/// Medidas de la curva de un vértice.
#[derive(Clone, Copy, Default)]
struct Curva {
    tangentes: [f64; 2],
    /// Con signo: positivo a la derecha.
    giro: f64,
    arco: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Eje {
    tramos: Vec<Tramo>,
    largo: f64,
}

/// Giro de `a` a `b` entre −π y π.
fn entre(a: f64, b: f64) -> f64 {
    let d = (b - a).rem_euclid(TAU);
    if d > PI { d - TAU } else { d }
}

fn medir(i: usize, v: &Vertice, giro: f64) -> Result<Curva, Error> {
    if v.radio <= 0.0 || giro.abs() < 1e-9 {
        return Ok(Curva {
            giro,
            ..Curva::default()
        });
    }
    let g = giro.abs();
    if g > PI - 1e-3 {
        return Err(Error::Vuelta { vertice: i });
    }
    let r = v.radio;
    let arco = r * g - (v.clotoides[0] + v.clotoides[1]) / 2.0;
    if arco < -NADA {
        return Err(Error::ClotoidesLargas {
            vertice: i,
            maximo: 2.0 * r * g,
        });
    }
    // Cuánto corre la clotoide al arco: hacia adentro y a lo largo de la recta.
    let [a, b] = v.clotoides.map(|l| {
        let t = Tramo {
            desde: 0.0,
            largo: l,
            punto: [0.0; 2],
            acimut: 0.0,
            curvatura: [0.0, 1.0 / r],
            vertice: i,
        };
        let [y, x] = t.en(l).punto;
        let (s, c) = (l / (2.0 * r)).sin_cos();
        [y - r * (1.0 - c), x - r * s]
    });
    let (s, c) = g.sin_cos();
    Ok(Curva {
        tangentes: [
            a[1] + (r + b[0] - (r + a[0]) * c) / s,
            b[1] + (r + a[0] - (r + b[0]) * c) / s,
        ],
        giro,
        arco: arco.max(0.0),
    })
}

impl Tramo {
    pub fn clase(&self) -> Clase {
        match self.curvatura {
            [a, b] if a == 0.0 && b == 0.0 => Clase::Recta,
            [a, b] if a == b => Clase::Arco,
            _ => Clase::Clotoide,
        }
    }

    pub fn hasta(&self) -> f64 {
        self.desde + self.largo
    }

    fn acimut_en(&self, s: f64) -> f64 {
        let [a, b] = self.curvatura;
        let cambio = if self.largo > 0.0 { (b - a) / self.largo } else { 0.0 };
        self.acimut + s * (a + cambio * s / 2.0)
    }

    /// `s` se mide desde el comienzo del tramo.
    fn en(&self, s: f64) -> Lugar {
        let [a, b] = self.curvatura;
        let acimut = self.acimut_en(s);
        let [x, y] = match self.clase() {
            Clase::Recta => [s * self.acimut.sin(), s * self.acimut.cos()],
            Clase::Arco => {
                // La cuerda evita restar dos números casi iguales cuando el radio es muy grande.
                let medio = a * s / 2.0;
                let cuerda = if medio.abs() < 1e-12 {
                    s
                } else {
                    s * medio.sin() / medio
                };
                let (sen, cos) = (self.acimut + medio).sin_cos();
                [cuerda * sen, cuerda * cos]
            }
            Clase::Clotoide => self.integrar(s),
        };
        Lugar {
            punto: [self.punto[0] + x, self.punto[1] + y],
            acimut,
            curvatura: if self.largo > 0.0 {
                a + (b - a) * s / self.largo
            } else {
                a
            },
        }
    }

    /// La clotoide no tiene fórmula cerrada. Gauss de cinco puntos, en partes que giran poco.
    fn integrar(&self, s: f64) -> [f64; 2] {
        const N: [(f64, f64); 5] = [
            (0.0, 0.568_888_888_888_888_9),
            (-0.538_469_310_105_683_1, 0.478_628_670_499_366_47),
            (0.538_469_310_105_683_1, 0.478_628_670_499_366_47),
            (-0.906_179_845_938_664, 0.236_926_885_056_189_08),
            (0.906_179_845_938_664, 0.236_926_885_056_189_08),
        ];
        let giro = s.abs() * self.curvatura[0].abs().max(self.curvatura[1].abs());
        let partes = (giro / 0.2).ceil().max(1.0);
        let medio = s / partes / 2.0;
        let (mut p, mut k) = ([0.0; 2], 0.0);
        while k < partes {
            let centro = (2.0 * k + 1.0) * medio;
            for (t, peso) in N {
                let (sen, cos) = self.acimut_en(centro + t * medio).sin_cos();
                p[0] += peso * medio * sen;
                p[1] += peso * medio * cos;
            }
            k += 1.0;
        }
        p
    }

    /// Pasos para que la cuerda no se aparte de la curva más que `flecha`.
    fn pasos(&self, flecha: f64) -> u32 {
        let k = self.curvatura[0].abs().max(self.curvatura[1].abs());
        let paso = (8.0 * flecha / k.max(1e-12)).sqrt();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // acotado
        let n = (self.largo / paso).ceil().clamp(1.0, 5000.0) as u32;
        n
    }

    /// Lo que falta avanzar hasta quedar frente a `p`; cambia de signo al pasarlo.
    fn adelante(&self, s: f64, p: [f64; 2]) -> f64 {
        let l = self.en(s);
        let (sen, cos) = l.acimut.sin_cos();
        (p[0] - l.punto[0]) * sen + (p[1] - l.punto[1]) * cos
    }
}

impl Eje {
    pub fn nuevo(v: &[Vertice]) -> Result<Self, Error> {
        if v.len() < 2 {
            return Err(Error::Pocos);
        }
        for (i, q) in v.iter().enumerate() {
            let medidas = [q.radio, q.clotoides[0], q.clotoides[1]];
            if !q.punto.iter().all(|c| c.is_finite()) || !medidas.iter().all(|m| m.is_finite() && *m >= 0.0) {
                return Err(Error::Dato { vertice: i });
            }
        }
        let mut lados = Vec::with_capacity(v.len() - 1);
        for (i, w) in v.windows(2).enumerate() {
            let [dx, dy] = [w[1].punto[0] - w[0].punto[0], w[1].punto[1] - w[0].punto[1]];
            let d = dx.hypot(dy);
            if d < NADA {
                return Err(Error::Repetido { vertice: i });
            }
            lados.push((d, dx.atan2(dy)));
        }
        let mut curvas = vec![Curva::default(); v.len()];
        for (i, w) in lados.windows(2).enumerate() {
            curvas[i + 1] = medir(i + 1, &v[i + 1], entre(w[0].1, w[1].1))?;
        }
        let mut e = Self {
            tramos: Vec::new(),
            largo: 0.0,
        };
        let (mut punto, mut acimut) = (v[0].punto, lados[0].1);
        for (i, (d, az)) in lados.iter().enumerate() {
            let recta = d - curvas[i].tangentes[1] - curvas[i + 1].tangentes[0];
            if recta < -NADA {
                return Err(Error::NoEntra {
                    vertice: i,
                    faltan: -recta,
                });
            }
            // En un quiebre sin curva, el acimut salta al del lado.
            acimut = if curvas[i].tangentes == [0.0; 2] { *az } else { acimut };
            let c = curvas[i + 1];
            let k = if c.tangentes == [0.0; 2] {
                0.0
            } else {
                c.giro.signum() / v[i + 1].radio
            };
            let [entrada, salida] = if k == 0.0 { [0.0; 2] } else { v[i + 1].clotoides };
            for (largo, curvatura) in [
                (recta, [0.0, 0.0]),
                (entrada, [0.0, k]),
                (c.arco, [k, k]),
                (salida, [k, 0.0]),
            ] {
                if largo < NADA {
                    continue;
                }
                let t = Tramo {
                    desde: e.largo,
                    largo,
                    punto,
                    acimut,
                    curvatura,
                    vertice: i + 1,
                };
                let fin = t.en(largo);
                (punto, acimut) = (fin.punto, fin.acimut);
                e.largo += largo;
                e.tramos.push(t);
            }
        }
        Ok(e)
    }

    pub fn largo(&self) -> f64 {
        self.largo
    }

    pub fn tramos(&self) -> &[Tramo] {
        &self.tramos
    }

    /// Lugar a `s` metros del comienzo, midiendo sobre el eje.
    pub fn en(&self, s: f64) -> Option<Lugar> {
        if !(-NADA..=self.largo + NADA).contains(&s) {
            return None;
        }
        let s = s.clamp(0.0, self.largo);
        let i = self.tramos.partition_point(|t| t.desde <= s).max(1) - 1;
        self.tramos.get(i).map(|t| t.en((s - t.desde).min(t.largo)))
    }

    /// Distancia sobre el eje y desvío de un punto. Nada, si queda antes del comienzo o después del final.
    pub fn proyectar(&self, p: [f64; 2]) -> Option<(f64, f64)> {
        let mut mejor: Option<(f64, f64)> = None;
        let mut probar = |t: &Tramo, s: f64| {
            let l = t.en(s);
            let (dx, dy) = (p[0] - l.punto[0], p[1] - l.punto[1]);
            let (sen, cos) = l.acimut.sin_cos();
            let d = dx.hypot(dy).copysign(dx * cos - dy * sen);
            if mejor.is_none_or(|m| d.abs() < m.1.abs()) {
                mejor = Some((t.desde + s, d));
            }
        };
        for t in &self.tramos {
            // Partes que giran a lo sumo un cuarto de radián: en cada una hay un solo pie posible.
            let giro = t.largo * t.curvatura[0].abs().max(t.curvatura[1].abs());
            let partes = (giro / 0.25).ceil().max(1.0);
            let paso = t.largo / partes;
            let mut a = 0.0;
            let mut fa = t.adelante(a, p);
            probar(t, 0.0);
            probar(t, t.largo);
            let mut k = 1.0;
            while k <= partes {
                let b = if k == partes { t.largo } else { k * paso };
                let fb = t.adelante(b, p);
                if fa >= 0.0 && fb <= 0.0 {
                    probar(t, raiz(t, p, [a, b], [fa, fb]));
                }
                (a, fa) = (b, fb);
                k += 1.0;
            }
        }
        let (primero, ultimo) = (self.tramos.first()?, self.tramos.last()?);
        mejor.filter(|(s, _)| {
            (*s > 0.0 || primero.adelante(0.0, p) > -NADA)
                && (*s < self.largo || ultimo.adelante(ultimo.largo, p) < NADA)
        })
    }

    /// Distancias donde conviene poner un punto para que la cuerda no se aparte más que `flecha`.
    pub fn marcas(&self, flecha: f64) -> Vec<f64> {
        let mut v = vec![0.0];
        for t in &self.tramos {
            let n = t.pasos(flecha);
            v.extend((1..=n).map(|k| t.desde + t.largo * f64::from(k) / f64::from(n)));
        }
        v
    }

    pub fn polilinea(&self, flecha: f64) -> Vec<[f64; 2]> {
        self.marcas(flecha)
            .into_iter()
            .filter_map(|s| self.en(s).map(|l| l.punto))
            .collect()
    }

    /// Línea que acompaña al eje entre dos distancias. `desvio` da la separación en cada una.
    ///
    /// Nada, si en una curva la separación llega al radio: ahí el borde se cruzaría a sí mismo.
    pub fn borde(&self, tramo: [f64; 2], desvio: impl Fn(f64) -> f64, flecha: f64) -> Option<Vec<[f64; 2]>> {
        let [a, b] = [tramo[0].max(0.0), tramo[1].min(self.largo)];
        let mut s: Vec<f64> = self.marcas(flecha).into_iter().filter(|s| *s > a && *s < b).collect();
        s.insert(0, a);
        s.push(b);
        s.into_iter()
            .map(|s| {
                let (l, d) = (self.en(s)?, desvio(s));
                (d * l.curvatura < 1.0).then(|| l.al_costado(d))
            })
            .collect()
    }

    /// Radio que hace falta en el vértice `i` para que su curva empiece donde termina la anterior.
    pub fn radio_de_empalme(v: &[Vertice], i: usize) -> Option<f64> {
        let q = v.get(i.checked_sub(2)?..=i + 1)?;
        let lado = |k: usize| {
            let [dx, dy] = [q[k + 1].punto[0] - q[k].punto[0], q[k + 1].punto[1] - q[k].punto[1]];
            (dx.hypot(dy), dx.atan2(dy))
        };
        let [a, b, c] = [lado(0), lado(1), lado(2)];
        let [g1, g2] = [entre(a.1, b.1), entre(b.1, c.1)];
        let previa = medir(i - 1, &q[1], g1).ok()?;
        let queda = b.0 - previa.tangentes[1];
        // Una curva compuesta dobla siempre para el mismo lado.
        (queda > NADA && g1 * g2 > 0.0).then(|| queda / (g2.abs() / 2.0).tan())
    }
}

fn raiz(t: &Tramo, p: [f64; 2], [mut a, mut b]: [f64; 2], [mut fa, mut fb]: [f64; 2]) -> f64 {
    for _ in 0..80 {
        if b - a < 1e-10 {
            break;
        }
        // Secante, y mitad cuando la secante cae contra un borde.
        let m = if fa > fb { a + (b - a) * fa / (fa - fb) } else { a };
        let m = if m - a < (b - a) * 0.01 || b - m < (b - a) * 0.01 {
            (a + b) / 2.0
        } else {
            m
        };
        let f = t.adelante(m, p);
        if f >= 0.0 {
            (a, fa) = (m, f);
        } else {
            (b, fb) = (m, f);
        }
    }
    (a + b) / 2.0
}

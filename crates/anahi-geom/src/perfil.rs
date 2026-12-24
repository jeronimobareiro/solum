// SPDX-License-Identifier: GPL-3.0-or-later
//! Qué cota tiene la obra a cierta distancia del borde de una plataforma: primero sus franjas, que se
//! construyen siempre, y después los taludes que buscan el terreno, con o sin banquetas.

use crate::Plataforma;

/// Escalón horizontal que corta un talud alto.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Banqueta {
    /// Altura de talud entre una y otra.
    pub cada: f64,
    pub ancho: f64,
}

/// Parte de la obra que rodea la plataforma, como una banquina o el talud hasta otro nivel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Franja {
    /// Talud, horizontal:vertical, hasta llegar a una cota.
    HastaCota { cota: f64, talud: f64 },
    /// Talud que sube, o baja si es negativo.
    Desnivel { sube: f64, talud: f64 },
    /// Ancho fijo. La pendiente es tangente y positiva hacia arriba.
    Ancho { ancho: f64, pendiente: f64 },
}

/// Pendiente de una plataforma, para que el agua no quede encima.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caida {
    /// Tangente: 0,02 es 2 %.
    pub pendiente: f64,
    /// Hacia dónde baja, en grados desde el norte y en el sentido del reloj.
    pub acimut: f64,
}

/// Un talud que busca el terreno: a la distancia `d` subió o bajó `en(d)`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ladera {
    talud: f64,
    banqueta: Option<Banqueta>,
    /// Escalones que pueden hacer falta: más arriba ya no hay terreno ni obra.
    escalones: f64,
}

/// Tramo recto de una ladera: `desde` y `alto` donde empieza y su pendiente.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Tramo {
    desde: f64,
    alto: f64,
    pendiente: f64,
}

impl Tramo {
    pub fn en(&self, d: f64) -> f64 {
        self.alto + (d - self.desde) * self.pendiente
    }

    pub fn es_banqueta(&self) -> bool {
        self.pendiente == 0.0
    }
}

impl Ladera {
    fn nueva(talud: f64, banqueta: Option<Banqueta>, alto: f64) -> Self {
        Self {
            talud,
            banqueta,
            escalones: banqueta.map_or(0.0, |b| (alto.max(0.0) / b.cada).ceil()),
        }
    }

    pub fn tramo(&self, d: f64) -> Tramo {
        let pendiente = 1.0 / self.talud;
        let Some(b) = self.banqueta else {
            return Tramo {
                desde: 0.0,
                alto: 0.0,
                pendiente,
            };
        };
        let subida = b.cada * self.talud;
        let ciclo = subida + b.ancho;
        let k = (d / ciclo).floor().clamp(0.0, self.escalones);
        if d - k * ciclo > subida && k < self.escalones {
            Tramo {
                desde: k * ciclo + subida,
                alto: (k + 1.0) * b.cada,
                pendiente: 0.0,
            }
        } else {
            Tramo {
                desde: k * ciclo,
                alto: k * b.cada,
                pendiente,
            }
        }
    }

    pub fn en(&self, d: f64) -> f64 {
        self.tramo(d).en(d)
    }

    /// Distancia que hace falta para subir `alto`.
    fn distancia(&self, alto: f64) -> f64 {
        let banquetas = self.banqueta.map_or(0.0, |b| {
            // Una altura exacta termina antes de la banqueta.
            b.ancho * ((alto / b.cada - 1e-9).ceil() - 1.0).clamp(0.0, self.escalones)
        });
        alto * self.talud + banquetas
    }

    /// Distancias entre `a` y `b` donde cambia la pendiente.
    fn quiebres(&self, a: f64, b: f64, salida: &mut Vec<f64>) {
        let Some(q) = self.banqueta else { return };
        let subida = q.cada * self.talud;
        let ciclo = subida + q.ancho;
        let mut k = (a / ciclo).floor().max(0.0);
        while k < self.escalones && k * ciclo < b {
            salida.extend([k * ciclo + subida, (k + 1.0) * ciclo]);
            k += 1.0;
        }
    }
}

/// Altura de la obra según la distancia al borde de su plataforma.
pub(crate) struct Perfil {
    /// Distancia y cota donde termina cada franja. La primera entrada es el borde.
    nudos: Vec<[f64; 2]>,
    /// Lo que la plataforma se aparta de su cota: `x·[0] + y·[1] + [2]`. Franjas y taludes la siguen.
    plano: [f64; 3],
    pub corte: Ladera,
    pub relleno: Ladera,
}

impl Perfil {
    /// `cotas`: la más baja y la más alta de todo lo que hay, terreno y obra.
    pub fn nuevo(f: &Plataforma, cotas: [f64; 2]) -> Self {
        let nudos = nudos(f);
        let z = nudos[nudos.len() - 1][1];
        Self {
            nudos,
            plano: plano(f),
            corte: Ladera::nueva(f.talud_corte, f.banqueta_corte, cotas[1] - z),
            relleno: Ladera::nueva(f.talud_relleno, f.banqueta_relleno, z - cotas[0]),
        }
    }

    /// Lo que hay que sumar en ese lugar a las cotas del perfil.
    pub fn desvio(&self, x: f64, y: f64) -> f64 {
        self.plano[0] * x + self.plano[1] * y + self.plano[2]
    }

    /// Hasta dónde llega la obra y con qué cota.
    pub fn fin(&self) -> [f64; 2] {
        self.nudos[self.nudos.len() - 1]
    }

    /// Cota de la franja que pasa por `d`, como un tramo recto. `None` más allá de la última.
    pub fn franja(&self, d: f64) -> Option<Tramo> {
        let w = self.nudos.windows(2).find(|w| d <= w[1][0])?;
        Some(Tramo {
            desde: w[0][0],
            alto: w[0][1],
            pendiente: (w[1][1] - w[0][1]) / (w[1][0] - w[0][0]),
        })
    }

    /// Techo del corte y piso del relleno en `d`, más allá de las franjas.
    pub fn taludes(&self, d: f64) -> (f64, f64) {
        let [fin, z] = self.fin();
        let d = (d - fin).max(0.0);
        (z + self.corte.en(d), z - self.relleno.en(d))
    }

    /// Distancia desde el borde de la plataforma donde el corte llega a una cota.
    pub fn llega(&self, cota: f64) -> f64 {
        let [fin, z] = self.fin();
        fin + self.corte.distancia((cota - z).max(0.0))
    }

    /// Distancias entre `a` y `b` donde cambia la pendiente de algo, en orden.
    pub fn quiebres(&self, a: f64, b: f64) -> Vec<f64> {
        let [fin, _] = self.fin();
        let mut v = Vec::new();
        self.corte.quiebres(a - fin, b - fin, &mut v);
        self.relleno.quiebres(a - fin, b - fin, &mut v);
        for d in &mut v {
            *d += fin;
        }
        v.extend(self.nudos[1..].iter().map(|n| n[0]));
        v.retain(|d| *d > a && *d < b);
        v.sort_by(f64::total_cmp);
        v.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        v
    }
}

/// Plano de la caída, que vale cero en el centro de la plataforma.
pub(crate) fn plano(f: &Plataforma) -> [f64; 3] {
    let Some(c) = f.caida else { return [0.0; 3] };
    let (s, k) = c.acimut.to_radians().sin_cos();
    let (gx, gy) = (-c.pendiente * s, -c.pendiente * k);
    let [x, y] = f.centro();
    [gx, gy, -gx * x - gy * y]
}

/// Las cotas de todo, abiertas lo que pueda apartarse una plataforma inclinada en esa zona.
pub(crate) fn con_caida(cotas: [f64; 2], plataformas: &[Plataforma], zona: [f64; 4]) -> [f64; 2] {
    let peor = |f: &Plataforma| {
        let p = plano(f);
        let esquinas = [(0, 1), (2, 1), (0, 3), (2, 3)];
        (esquinas.iter())
            .map(|(i, j)| (p[0] * zona[*i] + p[1] * zona[*j] + p[2]).abs())
            .fold(0.0, f64::max)
    };
    let mas = 2.0 * plataformas.iter().map(peor).fold(0.0, f64::max);
    [cotas[0] - mas, cotas[1] + mas]
}

/// Distancia y cota donde empieza la primera franja y donde termina cada una. Las que no tienen ancho no cuentan.
pub(crate) fn nudos(f: &Plataforma) -> Vec<[f64; 2]> {
    let mut v = vec![[0.0, f.cota]];
    let (mut d, mut z) = (0.0, f.cota);
    for franja in &f.franjas {
        let (ancho, fin) = match *franja {
            Franja::HastaCota { cota, talud } => ((cota - z).abs() * talud, cota),
            Franja::Desnivel { sube, talud } => (sube.abs() * talud, z + sube),
            Franja::Ancho { ancho, pendiente } => (ancho, z + ancho * pendiente),
        };
        if ancho > 1e-6 {
            (d, z) = (d + ancho, fin);
            v.push([d, z]);
        }
    }
    v
}

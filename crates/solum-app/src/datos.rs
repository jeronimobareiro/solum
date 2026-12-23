// SPDX-License-Identifier: GPL-3.0-or-later
//! Levantamiento de ejemplo, generado: no es un terreno real.

use anahi_geom::{Plataforma, Punto, Talud, Tin, Volumen};

/// Origen local, múltiplo de 1.000 m: restarlo es exacto en f64.
pub const ORIGEN: [f64; 2] = [435_000.0, 7_240_000.0];
const ESQUINA: [f64; 2] = [102.0, 112.0];
pub const EXTENSION: [f64; 2] = [150.0, 83.0];
pub const EQUIDISTANCIA: f64 = 0.5;
pub const MAESTRA: f64 = 2.0;

pub struct Curva {
    pub cota: f64,
    pub maestra: bool,
    pub lineas: Vec<Vec<[f64; 2]>>,
}

pub struct Proyecto {
    pub puntos: Vec<Punto>,
    pub breaklines: Vec<Vec<Punto>>,
    pub tin: Tin,
    pub curvas: Vec<Curva>,
    pub cota_min: f64,
    pub cota_max: f64,
    pub plataforma: Plataforma,
    pub taludes: Vec<Talud>,
    pub volumen: Volumen,
    /// Cambia con cada recálculo, para que el visor sepa cuándo subir la malla.
    pub version: u64,
}

fn relieve(x: f64, y: f64) -> f64 {
    let (u, v) = (x / EXTENSION[0], y / EXTENSION[1]);
    104.4
        + 11.0 * u * u.sqrt()
        + 2.6 * (3.1 * u + 1.7 * v).sin() * (2.4 * v - 0.6).cos()
        + 2.2 * (-((u - 0.86).powi(2) * 18.0 + (v - 0.85).powi(2) * 9.0)).exp()
        - 1.8 * (-((u - 0.62).powi(2) * 26.0 + (v - 0.08).powi(2) * 12.0)).exp()
}

/// Generador congruencial: el mismo terreno en cada corrida.
struct Azar(u64);
impl Azar {
    fn sig(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 40) as f64 / (1u64 << 24) as f64
    }
}

impl Proyecto {
    pub fn ejemplo() -> Result<Self, String> {
        let mut azar = Azar(7);
        let en = |u: f64, v: f64| {
            let (x, y) = (u * EXTENSION[0], v * EXTENSION[1]);
            // Milímetros, como los entrega una estación total.
            let r = |a: f64| (a * 1000.0).round() / 1000.0;
            Punto {
                x: r(ESQUINA[0] + x),
                y: r(ESQUINA[1] + y),
                z: r(relieve(x, y)),
            }
        };
        let (nx, ny) = (50_u32, 28_u32);
        let mut puntos = Vec::new();
        for j in 0..ny {
            for i in 0..nx {
                let borde = |k: u32, n: u32| if k == 0 || k == n - 1 { 0.0 } else { 0.8 };
                let u = (f64::from(i) + borde(i, nx) * (azar.sig() - 0.5)) / f64::from(nx - 1);
                let v = (f64::from(j) + borde(j, ny) * (azar.sig() - 0.5)) / f64::from(ny - 1);
                puntos.push(en(u, v));
            }
        }
        for _ in 0..20 {
            let (u, v) = (azar.sig(), azar.sig());
            puntos.push(en(u, v));
        }
        let breaklines: Vec<Vec<Punto>> = [
            [[0.03, 0.10], [0.12, 0.30], [0.15, 0.55], [0.10, 0.90]],
            [[0.20, 0.06], [0.30, 0.10], [0.44, 0.07], [0.60, 0.12]],
            [[0.80, 0.10], [0.84, 0.30], [0.82, 0.55], [0.88, 0.80]],
            [[0.25, 0.92], [0.40, 0.88], [0.55, 0.93], [0.72, 0.90]],
        ]
        .iter()
        .map(|l| {
            // Un punto cada 3 m, más o menos: una cuerda larga se despega del relieve.
            let mut v = Vec::new();
            for w in l.windows(2) {
                for k in 0..8 {
                    let f = f64::from(k) / 8.0;
                    v.push(en(w[0][0] + f * (w[1][0] - w[0][0]), w[0][1] + f * (w[1][1] - w[0][1])));
                }
            }
            v
        })
        .collect();
        let (tin, omitidas) = Tin::nuevo(&puntos, &breaklines).map_err(|e| e.to_string())?;
        if omitidas > 0 {
            return Err(format!("{omitidas} tramos de breakline se cruzan"));
        }
        let (cota_min, cota_max) = tin
            .vertices
            .iter()
            .fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.z), b.max(p.z)));
        let mut curvas = Vec::new();
        let mut nivel = (cota_min / EQUIDISTANCIA).ceil() * EQUIDISTANCIA;
        while nivel < cota_max {
            let maestra = (nivel / MAESTRA - (nivel / MAESTRA).round()).abs() < 1e-9;
            curvas.push(Curva {
                cota: nivel,
                maestra,
                lineas: tin.curva(nivel),
            });
            nivel += EQUIDISTANCIA;
        }
        let plataforma = Plataforma {
            centro: [ESQUINA[0] + 78.0, ESQUINA[1] + 42.0],
            largo: 40.0,
            ancho: 26.0,
            cota: 109.5,
            talud_corte: 1.0,
            talud_relleno: 1.5,
        };
        let mut p = Self {
            puntos,
            breaklines,
            tin,
            curvas,
            cota_min,
            cota_max,
            plataforma,
            taludes: Vec::new(),
            volumen: Volumen::default(),
            version: 0,
        };
        p.recalcular();
        Ok(p)
    }

    pub fn recalcular(&mut self) {
        let terreno = |x, y| self.tin.cota(x, y);
        self.taludes = self.plataforma.taludes(terreno, 1.0);
        self.volumen = self.plataforma.volumen(terreno, 24.0, 0.25);
        self.version += 1;
    }

    pub fn centro() -> [f64; 2] {
        [ESQUINA[0] + EXTENSION[0] / 2.0, ESQUINA[1] + EXTENSION[1] / 2.0]
    }

    pub fn esquina() -> [f64; 2] {
        ESQUINA
    }
}

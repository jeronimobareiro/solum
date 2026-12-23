// SPDX-License-Identifier: GPL-3.0-or-later
//! Levantamiento de ejemplo, generado: no es un terreno real.

use anahi_geom::{Plataforma, Punto, Talud, Tin, Volumen};

/// Origen local, múltiplo de 1.000 m: restarlo es exacto en f64.
pub const ORIGEN: [f64; 2] = [435_000.0, 7_240_000.0];
const ESQUINA: [f64; 2] = [102.0, 112.0];
pub const EXTENSION: [f64; 2] = [150.0, 83.0];
/// Equidistancias que se ofrecen, en metros.
pub const EQUIDISTANCIAS: [f64; 4] = [0.25, 0.5, 1.0, 2.0];
/// Una curva de cada cinco es maestra, como en la cartografía topográfica.
const CADA_MAESTRA: i64 = 5;
/// Lado de celda del cálculo de volumen, en metros.
pub const PASO_VOLUMEN: f64 = 0.25;
const PASO_MAPA: f64 = 0.5;

pub struct Curva {
    pub cota: f64,
    pub maestra: bool,
    pub lineas: Vec<Vec<[f64; 2]>>,
}

/// Diferencia entre la superficie final y el terreno, en los nodos de una grilla.
#[derive(Default)]
pub struct Mapa {
    pub esquina: [f64; 2],
    pub paso: f64,
    pub columnas: usize,
    /// Por filas, de sur a norte. `None` fuera del levantamiento.
    pub dz: Vec<Option<f64>>,
    /// Mayor diferencia en valor absoluto, redondeada hacia arriba al medio metro.
    pub tope: f64,
}

/// Punto de una sección: distancia desde el inicio, terreno y superficie final.
#[derive(Clone, Copy)]
pub struct Muestra {
    pub d: f64,
    pub terreno: f64,
    pub fin: f64,
}

pub struct Proyecto {
    pub puntos: Vec<Punto>,
    pub breaklines: Vec<Vec<Punto>>,
    pub tin: Tin,
    pub curvas: Vec<Curva>,
    pub equidistancia: f64,
    pub cota_min: f64,
    pub cota_max: f64,
    pub plataforma: Plataforma,
    pub taludes: Vec<Talud>,
    pub volumen: Volumen,
    pub mapa: Mapa,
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
            curvas: Vec::new(),
            equidistancia: 0.5,
            cota_min,
            cota_max,
            plataforma,
            taludes: Vec::new(),
            volumen: Volumen::default(),
            mapa: Mapa::default(),
            version: 0,
        };
        p.trazar_curvas();
        p.recalcular();
        Ok(p)
    }

    /// Rehace las curvas de nivel con la equidistancia elegida.
    pub fn trazar_curvas(&mut self) {
        let e = self.equidistancia;
        // El número de curva es entero: así ni la cota ni la maestra acumulan error.
        let (desde, hasta) = ((self.cota_min / e).ceil() as i64, (self.cota_max / e).ceil() as i64);
        self.curvas = (desde..hasta)
            .map(|k| Curva {
                cota: k as f64 * e,
                maestra: k % CADA_MAESTRA == 0,
                lineas: self.tin.curva(k as f64 * e),
            })
            .collect();
        self.version += 1;
    }

    pub fn recalcular(&mut self) {
        let terreno = |x, y| self.tin.cota(x, y);
        let f = self.plataforma;
        self.taludes = f.taludes(terreno, 1.0);
        // La grilla llega hasta el pie más lejano; si un talud no cierra, hasta donde haya terreno.
        let margen = self
            .taludes
            .iter()
            .map(|s| s.pie.map_or(EXTENSION[0], |p| f.distancia(p[0], p[1])))
            .fold(0.0, f64::max)
            + 1.0;
        self.volumen = f.volumen(terreno, margen, PASO_VOLUMEN);
        self.mapa = self.mapa(margen);
        self.version += 1;
    }

    fn mapa(&self, margen: f64) -> Mapa {
        let f = &self.plataforma;
        let esquina = [
            (f.centro[0] - f.largo / 2.0 - margen).max(ESQUINA[0]),
            (f.centro[1] - f.ancho / 2.0 - margen).max(ESQUINA[1]),
        ];
        let otra = [
            (f.centro[0] + f.largo / 2.0 + margen).min(ESQUINA[0] + EXTENSION[0]),
            (f.centro[1] + f.ancho / 2.0 + margen).min(ESQUINA[1] + EXTENSION[1]),
        ];
        let n = |k: usize| ((otra[k] - esquina[k]) / PASO_MAPA) as usize + 1;
        let (columnas, filas) = (n(0), n(1));
        let mut tope: f64 = 0.0;
        let mut dz = Vec::with_capacity(columnas * filas);
        for j in 0..filas {
            for i in 0..columnas {
                let v = self
                    .cotas(esquina[0] + i as f64 * PASO_MAPA, esquina[1] + j as f64 * PASO_MAPA)
                    .map(|(z, fin)| fin - z);
                tope = tope.max(v.unwrap_or(0.0).abs());
                dz.push(v);
            }
        }
        Mapa {
            esquina,
            paso: PASO_MAPA,
            columnas,
            dz,
            tope: ((tope * 2.0).ceil() / 2.0).max(0.5),
        }
    }

    /// Cota del terreno y de la superficie final.
    pub fn cotas(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        self.tin.cota(x, y).map(|z| (z, self.plataforma.cota_final(x, y, z)))
    }

    /// Sección recta entre dos puntos. Fuera del levantamiento no hay muestra.
    pub fn seccion(&self, [a, b]: [[f64; 2]; 2]) -> Vec<Muestra> {
        const TRAMOS: u32 = 600;
        let largo = (b[0] - a[0]).hypot(b[1] - a[1]);
        (0..=TRAMOS)
            .filter_map(|i| {
                let t = f64::from(i) / f64::from(TRAMOS);
                self.cotas(a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1]))
                    .map(|(terreno, fin)| Muestra {
                        d: t * largo,
                        terreno,
                        fin,
                    })
            })
            .collect()
    }

    /// Sección inicial: de oeste a este por el centro de la plataforma.
    pub fn seccion_inicial(&self) -> [[f64; 2]; 2] {
        let f = &self.plataforma;
        let m = f.largo / 2.0 + 20.0;
        [[f.centro[0] - m, f.centro[1]], [f.centro[0] + m, f.centro[1]]]
    }

    pub fn centro() -> [f64; 2] {
        [ESQUINA[0] + EXTENSION[0] / 2.0, ESQUINA[1] + EXTENSION[1] / 2.0]
    }

    pub fn esquina() -> [f64; 2] {
        ESQUINA
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use super::*;

    #[test]
    fn el_volumen_llega_hasta_el_pie_mas_lejano() {
        let mut p = Proyecto::ejemplo().unwrap();
        p.plataforma.largo = 10.0;
        p.plataforma.ancho = 10.0;
        p.plataforma.cota = 116.5;
        p.plataforma.talud_relleno = 3.0;
        p.recalcular();
        assert!(p.taludes.iter().all(|s| s.pie.is_some()));
        let terreno = |x, y| p.tin.cota(x, y);
        let corto = p.plataforma.volumen(terreno, 24.0, PASO_VOLUMEN).relleno;
        let amplio = p.plataforma.volumen(terreno, 60.0, PASO_VOLUMEN).relleno;
        // El margen fijo de 24 m que había antes dejaba relleno afuera.
        assert!(corto < 0.999 * amplio, "{corto} {amplio}");
        assert!(
            (p.volumen.relleno / amplio - 1.0).abs() < 1e-3,
            "{} {amplio}",
            p.volumen.relleno
        );
    }

    #[test]
    fn una_curva_de_cada_cinco_es_maestra() {
        let mut p = Proyecto::ejemplo().unwrap();
        for e in EQUIDISTANCIAS {
            p.equidistancia = e;
            p.trazar_curvas();
            for c in &p.curvas {
                let k = c.cota / (5.0 * e);
                assert_eq!(c.maestra, (k - k.round()).abs() < 1e-9);
                assert!(!c.lineas.is_empty());
            }
        }
    }

    #[test]
    fn la_seccion_sigue_al_terreno_y_a_la_plataforma() {
        let p = Proyecto::ejemplo().unwrap();
        let m = p.seccion(p.seccion_inicial());
        assert!((m[m.len() - 1].d - 80.0).abs() < 1e-9);
        assert!((m[0].fin - m[0].terreno).abs() < 1e-9);
        assert!((m[m.len() / 2].fin - 109.5).abs() < 1e-9);
    }
}

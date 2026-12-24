// SPDX-License-Identifier: GPL-3.0-or-later
//! Accesorios de una red a presión: qué pieza va en cada nudo, según los tubos que se juntan.

use serde::{Deserialize, Serialize};

use crate::{Falta, Lugar, Medida, Red, cerca_de, distancia, entre};

/// Giros para los que hay codo, en grados.
pub const CODOS: [f64; 4] = [11.25, 22.5, 45.0, 90.0];

/// Lo que se pone en un nudo porque se quiere, y no por cómo se juntan los tubos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Accesorio {
    Valvula,
    Hidrante,
    /// Donde la red se une a otra que ya existe, o a un tanque.
    Conexion,
}

/// Rumbo de un vector, en grados desde el este.
fn rumbo(a: Lugar, b: Lugar) -> f64 {
    (b[1] - a[1]).atan2(b[0] - a[0]).to_degrees()
}

/// Ángulo entre dos rumbos, de 0 a 180.
fn entre_rumbos(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// El codo que sirve para ese giro. Cero, si no hace falta ninguno.
fn codo(giro: f64, juego: f64) -> Option<f64> {
    let todos = std::iter::once(0.0).chain(CODOS);
    todos
        .min_by(|a, b| (a - giro).abs().total_cmp(&(b - giro).abs()))
        .filter(|c| (c - giro).abs() <= juego + 1e-6)
}

impl Red {
    /// Tubos que llegan a un nudo, con el rumbo en que se van.
    fn brazos(&self, nudo: usize) -> Vec<(f64, Medida)> {
        self.llegan(nudo)
            .map(|i| (self.tubos[i].desde, self.tubos[i].medida))
            .chain(self.salen(nudo).map(|i| (self.tubos[i].hasta, self.tubos[i].medida)))
            .map(|(otro, m)| (rumbo(self.camaras[nudo].lugar, self.camaras[otro].lugar), m))
            .collect()
    }

    /// Las piezas que hacen falta en un nudo, o por qué no hay con qué armarlo.
    pub fn piezas(&self, nudo: usize) -> Result<Vec<String>, Falta> {
        let juego = self.criterios.juego;
        let mut v = self.brazos(nudo);
        v.sort_by(|a, b| b.1.interior.total_cmp(&a.1.interior));
        let Some((_, mayor)) = v.first().copied() else {
            return Ok(Vec::new());
        };
        let mut piezas = Vec::new();
        let recto = |a: f64, b: f64| entre_rumbos(a, b) >= 180.0 - juego - 1e-6;
        let derecho = |a: f64, b: f64| (entre_rumbos(a, b) - 90.0).abs() <= juego + 1e-6;
        // Los tubos más chicos que la boca de la pieza llevan un reductor.
        let reducir = |piezas: &mut Vec<String>, boca: &Medida, tubos: &[&Medida]| {
            for m in tubos.iter().filter(|m| **m != boca) {
                piezas.push(if m.nominal == boca.nominal {
                    format!("Transición {} a {}", boca.nombre(), m.nombre())
                } else {
                    format!("Reductor {} × {}", boca.nombre(), m.nominal)
                });
            }
        };
        match &v[..] {
            [_] => {
                if self.camaras[nudo].accesorio.is_none() {
                    piezas.push(format!("Tapón {}", mayor.nombre()));
                }
            }
            [a, b] => {
                let giro = 180.0 - entre_rumbos(a.0, b.0);
                match codo(giro, juego) {
                    None => return Err(Falta::SinCodo(giro)),
                    Some(0.0) => {}
                    Some(c) => piezas.push(format!("Codo {}° {}", grados(c), mayor.nombre())),
                }
                reducir(&mut piezas, &mayor, &[&b.1]);
            }
            [_, _, _] => {
                // El que no tiene otro enfrente es el que se deriva.
                let rama = (0..3).find(|i| {
                    let [j, k] = [(i + 1) % 3, (i + 2) % 3];
                    recto(v[j].0, v[k].0) && derecho(v[*i].0, v[j].0) && derecho(v[*i].0, v[k].0)
                });
                let Some(i) = rama else { return Err(Falta::SinTe) };
                let [r, j, k] = [i, (i + 1) % 3, (i + 2) % 3].map(|i| &v[i].1);
                let paso = if j.interior >= k.interior { j } else { k };
                if r.interior <= paso.interior {
                    let rama = if r.nominal == paso.nominal {
                        String::new()
                    } else {
                        format!(" × {}", r.nominal)
                    };
                    piezas.push(format!("Te {}{rama}", paso.nombre()));
                    reducir(&mut piezas, paso, &[j, k]);
                } else {
                    // No hay te con la derivación más grande que el paso: se achican las dos bocas.
                    piezas.push(format!("Te {}", r.nombre()));
                    reducir(&mut piezas, r, &[j, k]);
                }
            }
            [a, resto @ ..] if resto.len() == 3 => {
                let enfrente = resto.iter().filter(|b| recto(a.0, b.0)).count();
                let al_costado = resto.iter().filter(|b| derecho(a.0, b.0)).count();
                if (enfrente, al_costado) != (1, 2) {
                    return Err(Falta::SinTe);
                }
                piezas.push(format!("Cruz {}", mayor.nombre()));
                reducir(&mut piezas, &mayor, &[&resto[0].1, &resto[1].1, &resto[2].1]);
            }
            _ => return Err(Falta::MuchosTubos(v.len())),
        }
        piezas.extend(self.camaras[nudo].accesorio.map(|a| match a {
            Accesorio::Valvula => format!("Válvula {}", mayor.nombre()),
            Accesorio::Hidrante => format!("Hidrante en {}", mayor.nombre()),
            Accesorio::Conexion => format!("Conexión {}", mayor.nombre()),
        }));
        Ok(piezas)
    }

    /// Lleva un lugar al rumbo más cercano para el que hay pieza, viniendo de `antes` por `desde`.
    ///
    /// Sin `antes`, mira los tubos que ya están en `desde`. Si nada lo limita, queda igual.
    pub fn enderezar(&self, antes: Option<Lugar>, desde: Lugar, hasta: Lugar) -> Lugar {
        let largo = distancia(desde, hasta);
        if largo < 1e-6 {
            return hasta;
        }
        let girar = |base: f64| {
            let giros = std::iter::once(0.0).chain(CODOS);
            giros.flat_map(move |c| [base + c, base - c]).collect::<Vec<f64>>()
        };
        let rumbos = if let Some(a) = antes {
            girar(rumbo(a, desde))
        } else if let Some(n) = self.camaras.iter().position(|c| distancia(c.lugar, desde) < 1e-6) {
            match &self.brazos(n)[..] {
                [(b, _)] => girar(b + 180.0),
                [(b, _), ..] => vec![b + 90.0, b - 90.0, b + 180.0, *b],
                [] => return hasta,
            }
        } else if let Some((i, _)) = self.tubo_cerca(desde).filter(|(_, d)| *d < 1e-6) {
            let [a, b] = self.puntas(i);
            vec![rumbo(a, b) + 90.0, rumbo(a, b) - 90.0]
        } else {
            return hasta;
        };
        let quiere = rumbo(desde, hasta);
        let mejor = (rumbos.into_iter()).min_by(|a, b| entre_rumbos(*a, quiere).total_cmp(&entre_rumbos(*b, quiere)));
        let Some(r) = mejor.map(f64::to_radians) else {
            return hasta;
        };
        let avance = largo * (r - quiere.to_radians()).cos().max(0.0);
        [desde[0] + avance * r.cos(), desde[1] + avance * r.sin()]
    }

    /// Dónde corta a un tubo de la red lo que se está trazando de `desde` hacia `hasta`, si es cerca de `hasta`.
    pub fn hasta_un_tubo(&self, desde: Lugar, hasta: Lugar, cerca: f64) -> Option<Lugar> {
        let u = [hasta[0] - desde[0], hasta[1] - desde[1]];
        (0..self.tubos.len())
            .filter_map(|i| {
                let [a, b] = self.puntas(i);
                let v = [b[0] - a[0], b[1] - a[1]];
                let det = u[0] * v[1] - u[1] * v[0];
                let k = ((a[0] - desde[0]) * v[1] - (a[1] - desde[1]) * v[0]) / det;
                let q = entre(desde, hasta, k);
                (k.is_finite() && k > 1e-6 && cerca_de(a, b, q).1 < 1e-6).then(|| (q, distancia(q, hasta)))
            })
            .filter(|(_, d)| *d <= cerca)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(q, _)| q)
    }

    /// Cota del eje de los tubos en un nudo a presión.
    pub fn eje(&self, nudo: usize) -> Option<f64> {
        let llega = self.llegan(nudo).map(|i| (i, 1));
        let (i, punta) = llega.chain(self.salen(nudo).map(|i| (i, 0))).next()?;
        let t = &self.tubos[i];
        Some(t.cotas[punta] + t.medida.interior / 2.0)
    }

    /// Lleva a esa cota el eje de todos los tubos que se juntan en un nudo.
    pub fn poner_eje(&mut self, nudo: usize, cota: f64) {
        for t in &mut self.tubos {
            let fondo = cota - t.medida.interior / 2.0;
            if t.desde == nudo {
                t.cotas[0] = fondo;
            }
            if t.hasta == nudo {
                t.cotas[1] = fondo;
            }
        }
    }

    /// Cambia el tubo sin mover su eje, si es a presión, o su fondo, si es por gravedad.
    pub fn poner_medida(&mut self, tubo: usize, m: Medida) {
        let baja = if self.clase.a_presion() {
            (m.interior - self.tubos[tubo].medida.interior) / 2.0
        } else {
            0.0
        };
        let t = &mut self.tubos[tubo];
        t.medida = m;
        t.cotas = t.cotas.map(|z| z - baja);
    }
}

/// `11,25` o `45`.
pub(crate) fn grados(v: f64) -> String {
    v.to_string().replace('.', ",")
}

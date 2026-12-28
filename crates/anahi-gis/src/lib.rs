// SPDX-License-Identifier: GPL-3.0-or-later
//! Capas de un programa GIS: puntos, líneas y polígonos con sus datos, en SHP, en GeoJSON y en KML.
//!
//! Los lugares van en `[x, y, z]`: este y norte en metros, o longitud y latitud en grados.

pub mod geojson;
pub mod kml;
pub mod prj;
pub mod shp;

use anahi_coord::{Datum, Geografica, Hemisferio, Plana, Utm};

pub type Lugar = [f64; 3];

#[derive(Clone, Debug, PartialEq)]
pub enum Sistema {
    SinDefinir,
    Utm(Utm),
    /// Longitud y latitud en grados.
    Geografico(Datum),
    /// Uno que Solum no convierte, con su nombre.
    Otro(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Valor {
    Nada,
    Texto(String),
    Numero(f64),
}

impl Valor {
    /// Como número, aunque el archivo lo traiga escrito como texto.
    pub fn numero(&self) -> Option<f64> {
        match self {
            Self::Nada => None,
            Self::Numero(v) => Some(*v),
            Self::Texto(s) => s.trim().replace(',', ".").parse().ok().filter(|v: &f64| v.is_finite()),
        }
    }

    pub fn texto(&self) -> String {
        match self {
            Self::Nada => String::new(),
            Self::Numero(v) => v.to_string(),
            Self::Texto(s) => s.trim().to_owned(),
        }
    }
}

/// El borde y sus huecos. Ninguno repite el primer punto al final.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Poligono {
    pub borde: Vec<Lugar>,
    pub huecos: Vec<Vec<Lugar>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Geometria {
    /// Un renglón de la tabla sin dibujo.
    Nada,
    Puntos(Vec<Lugar>),
    Lineas(Vec<Vec<Lugar>>),
    Poligonos(Vec<Poligono>),
}

impl Geometria {
    fn lugares(&mut self) -> Vec<&mut Lugar> {
        match self {
            Self::Nada => Vec::new(),
            Self::Puntos(v) => v.iter_mut().collect(),
            Self::Lineas(v) => v.iter_mut().flatten().collect(),
            Self::Poligonos(v) => (v.iter_mut())
                .flat_map(|p| p.borde.iter_mut().chain(p.huecos.iter_mut().flatten()))
                .collect(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rasgo {
    pub geometria: Geometria,
    /// Uno por campo de la capa.
    pub valores: Vec<Valor>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Capa {
    pub nombre: String,
    pub sistema: Sistema,
    /// Si los lugares traen cota. Sin ella, `z` es cero.
    pub con_cota: bool,
    pub campos: Vec<String>,
    pub rasgos: Vec<Rasgo>,
}

impl Capa {
    /// El primer campo que se llama como alguno de esos, sin mirar mayúsculas.
    pub fn campo(&self, nombres: &[&str]) -> Option<usize> {
        nombres
            .iter()
            .find_map(|n| self.campos.iter().position(|c| c.to_lowercase() == *n))
    }

    /// Los campos que tienen un número en cada dibujo.
    pub fn numericos(&self) -> Vec<usize> {
        let con_dibujo = || self.rasgos.iter().filter(|r| r.geometria != Geometria::Nada);
        (0..self.campos.len())
            .filter(|i| con_dibujo().next().is_some() && con_dibujo().all(|r| r.valores[*i].numero().is_some()))
            .collect()
    }

    /// La zona UTM en la que cae el primer lugar.
    pub fn zona(&mut self) -> Result<Option<Utm>, String> {
        match self.sistema {
            Sistema::Utm(u) => Ok(Some(u)),
            Sistema::Geografico(datum) => {
                let primero = self
                    .rasgos
                    .iter_mut()
                    .find_map(|r| r.geometria.lugares().first().map(|p| **p));
                primero.map(|[x, y, _]| zona_de(datum, x, y)).transpose()
            }
            _ => Ok(None),
        }
    }

    /// Pasa los lugares a ese sistema. Una capa que no dice en cuál está queda como vino.
    pub fn a_utm(&mut self, destino: Utm) -> Result<(), String> {
        let origen = self.sistema.clone();
        if origen == Sistema::Utm(destino) || !matches!(origen, Sistema::Utm(_) | Sistema::Geografico(_)) {
            return Ok(());
        }
        for p in self.rasgos.iter_mut().flat_map(|r| r.geometria.lugares()) {
            let plana = match origen {
                Sistema::Utm(u) => u.convertir(
                    destino,
                    Plana {
                        norte: p[1],
                        este: p[0],
                    },
                )?,
                _ => destino.a_plana(Geografica {
                    latitud: p[1],
                    longitud: p[0],
                })?,
            };
            (p[0], p[1]) = (plana.este, plana.norte);
        }
        self.sistema = Sistema::Utm(destino);
        Ok(())
    }

    /// Pasa los lugares a longitud y latitud.
    pub fn a_geograficas(&mut self) -> Result<(), String> {
        let u = match &self.sistema {
            Sistema::Geografico(_) => return Ok(()),
            Sistema::Utm(u) => *u,
            _ => return Err("Para pasar a latitud y longitud hace falta el sistema de coordenadas.".to_owned()),
        };
        for p in self.rasgos.iter_mut().flat_map(|r| r.geometria.lugares()) {
            let g = u.a_geografica(Plana {
                norte: p[1],
                este: p[0],
            })?;
            (p[0], p[1]) = (g.longitud, g.latitud);
        }
        self.sistema = Sistema::Geografico(u.datum());
        Ok(())
    }
}

/// La zona UTM de un lugar en grados.
pub fn zona_de(datum: Datum, longitud: f64, latitud: f64) -> Result<Utm, String> {
    if !(-180.0..=180.0).contains(&longitud) || !(-90.0..=90.0).contains(&latitud) {
        return Err(format!(
            "Longitud {longitud}, latitud {latitud} no es un lugar de la Tierra: el archivo dice estar en grados."
        ));
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // entre 1 y 60
    let zona = (((longitud + 180.0) / 6.0).floor().rem_euclid(60.0) + 1.0) as u8;
    let hemisferio = if latitud < 0.0 {
        Hemisferio::Sur
    } else {
        Hemisferio::Norte
    };
    Utm::nuevo(datum, zona, hemisferio)
}

/// Positiva si va contra el reloj.
fn area(v: &[Lugar]) -> f64 {
    let Some(o) = v.first() else { return 0.0 };
    let suma: f64 = (0..v.len())
        .map(|i| {
            let (a, b) = (v[i], v[(i + 1) % v.len()]);
            (a[0] - o[0]) * (b[1] - o[1]) - (b[0] - o[0]) * (a[1] - o[1])
        })
        .sum();
    suma / 2.0
}

/// El anillo en ese sentido y repitiendo el primero al final, como lo piden los dos formatos.
fn anillo(v: &[Lugar], contra_reloj: bool) -> Vec<Lugar> {
    let mut v = v.to_vec();
    if (area(&v) > 0.0) != contra_reloj {
        v.reverse();
    }
    v.extend(v.first().copied());
    v
}

/// Sin el último, si repite el primero.
fn abrir(mut v: Vec<Lugar>) -> Vec<Lugar> {
    if v.len() > 1 && v.first() == v.last() {
        v.pop();
    }
    v
}

// SPDX-License-Identifier: GPL-3.0-or-later
//! Aligerado por grilla en una sola pasada.
//!
//! Se conserva el primer punto de cada celda, sin promediar: lo que queda son siempre puntos medidos.
//! Con error máximo, la celda también se parte en altura cada `error_max`; así, donde el terreno
//! sube dentro de una celda quedan más puntos, y cada punto quitado tiene en su misma celda uno
//! conservado que no difiere en cota más que eso.

use crate::PuntoNube;
use std::collections::HashMap;
use std::collections::hash_map::Entry;

#[derive(Clone, Debug, PartialEq)]
pub struct Ajuste {
    /// Lado de la celda, en la unidad de la nube.
    pub celda: f64,
    /// Diferencia de cota máxima entre un punto quitado y el conservado que lo representa.
    /// Sin valor queda un solo punto por celda y el error solo se mide.
    pub error_max: Option<f64>,
    /// Clases que entran, por código. Vacía deja entrar todas.
    pub clases: Vec<u8>,
    /// Cantidad de conservados a partir de la cual se corta con un error, para no agotar la memoria.
    pub tope: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Aligerado {
    pub puntos: Vec<PuntoNube>,
    /// Puntos de las clases elegidas antes de aligerar.
    pub considerados: u64,
    /// Mayor diferencia de cota medida entre un punto quitado y el que lo representa.
    /// Compara puntos: no es la distancia a la superficie que después se arme con ellos.
    pub error: f64,
}

pub struct Aligerador {
    celda: f64,
    error_max: Option<f64>,
    clases: [bool; 256],
    tope: usize,
    /// Cota del punto conservado de cada celda.
    celdas: HashMap<[i64; 3], f64>,
    salida: Aligerado,
}

/// Mil veces más chico que un milímetro ya no es una grilla; además evita desbordar el índice.
const MINIMO: f64 = 1e-6;

impl Aligerador {
    pub fn nuevo(a: &Ajuste) -> Result<Self, String> {
        let sirve = |v: f64| v.is_finite() && v >= MINIMO;
        if !sirve(a.celda) {
            return Err("El lado de la celda tiene que ser mayor que cero.".to_owned());
        }
        if a.error_max.is_some_and(|e| !sirve(e)) {
            return Err("El error máximo tiene que ser mayor que cero.".to_owned());
        }
        let mut clases = [a.clases.is_empty(); 256];
        for c in &a.clases {
            clases[usize::from(*c)] = true;
        }
        Ok(Self {
            celda: a.celda,
            error_max: a.error_max,
            clases,
            tope: a.tope,
            celdas: HashMap::new(),
            salida: Aligerado::default(),
        })
    }

    pub fn agregar(&mut self, puntos: &[PuntoNube]) -> Result<(), String> {
        for p in puntos.iter().filter(|p| self.clases[usize::from(p.clase)]) {
            self.salida.considerados += 1;
            let indice = |v: f64, paso: f64| (v / paso).floor() as i64;
            let clave = [
                indice(p.este, self.celda),
                indice(p.norte, self.celda),
                self.error_max.map_or(0, |e| indice(p.cota, e)),
            ];
            match self.celdas.entry(clave) {
                Entry::Occupied(c) => self.salida.error = self.salida.error.max((p.cota - c.get()).abs()),
                Entry::Vacant(c) => {
                    if self.salida.puntos.len() >= self.tope {
                        return Err(format!(
                            "Con este ajuste quedan más de {} puntos. Agrandá la celda o el error máximo.",
                            self.tope
                        ));
                    }
                    c.insert(p.cota);
                    self.salida.puntos.push(*p);
                }
            }
        }
        Ok(())
    }

    pub fn terminar(self) -> Aligerado {
        self.salida
    }
}

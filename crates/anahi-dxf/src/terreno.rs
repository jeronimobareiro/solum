// SPDX-License-Identifier: GPL-3.0-or-later
//! Elige de un DXF leído lo que arma una superficie, capa por capa.

use crate::leer::Lectura;
use crate::{Coordenada, obra};

/// Para qué sirve una capa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Uso {
    Ignorar,
    /// Curvas de nivel. Entran como breaklines: ningún triángulo las cruza.
    Curvas,
    Breaklines,
    Contorno,
    Hueco,
    Puntos,
    /// Caras 3D de una superficie ya hecha.
    Triangulos,
}

/// Datos de una superficie, en coordenadas absolutas.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Terreno {
    /// Puntos sueltos. Los vértices de las breaklines no se repiten acá.
    pub puntos: Vec<Coordenada>,
    /// Curvas y breaklines. Una cerrada repite el primer punto al final.
    pub breaklines: Vec<Vec<Coordenada>>,
    /// Polígonos que se cierran solos.
    pub contornos: Vec<Vec<Coordenada>>,
    pub huecos: Vec<Vec<Coordenada>>,
    pub caras: Vec<[Coordenada; 3]>,
    /// Línea del archivo y qué se dejó afuera o se cambió.
    pub avisos: Vec<(usize, String)>,
}

/// Uso probable de una capa por su nombre. Es una propuesta: la persona la confirma.
pub fn proponer(capa: &str) -> Uso {
    let n = capa.to_uppercase();
    let tiene = |palabras: &[&str]| palabras.iter().any(|p| n.contains(p));
    // Primero lo que Solum exporta y no es terreno medido, y los textos de las curvas.
    if [
        obra::PLATAFORMAS,
        obra::PIE_CORTE,
        obra::PIE_RELLENO,
        obra::BANQUETAS,
        obra::CURVAS_COTA,
    ]
    .contains(&n.as_str())
    {
        Uso::Ignorar
    } else if tiene(&["HUECO", "HOLE", "VOID"]) {
        Uso::Hueco
    } else if tiene(&["BREAK", "QUIEBRE", "ROTURA"]) {
        Uso::Breaklines
    // Antes que contorno: en inglés «contour» es curva de nivel.
    } else if tiene(&["CURVA", "CONTOUR", "NIVEL"]) {
        Uso::Curvas
    } else if tiene(&["CONTORNO", "BOUNDARY", "LIMITE", "LÍMITE", "PERIMETRO", "PERÍMETRO"]) {
        Uso::Contorno
    } else if tiene(&["TRIANG", "SUPERFICIE", "SURFACE", "3DFACE"]) {
        Uso::Triangulos
    } else if tiene(&["PUNTO", "POINT", "PTO"]) {
        Uso::Puntos
    } else {
        Uso::Ignorar
    }
}

/// Reúne el terreno. `uso` recibe el nombre de cada capa.
pub fn reunir(lectura: &Lectura, uso: impl Fn(&str) -> Uso) -> Terreno {
    let mut t = Terreno::default();
    for l in &lectura.lineas {
        let mut puntos = l.puntos.clone();
        // Dos vértices iguales seguidos no son un tramo.
        puntos.dedup();
        let u = uso(&l.capa);
        match u {
            Uso::Ignorar => {}
            Uso::Curvas | Uso::Breaklines => {
                if u == Uso::Curvas && puntos.iter().any(|p| p.cota != puntos[0].cota) {
                    let aviso = format!("Una línea de la capa «{}» no tiene una sola cota.", l.capa);
                    t.avisos.push((l.linea, aviso));
                }
                if l.cerrada && puntos.first() != puntos.last() {
                    puntos.extend(puntos.first().copied());
                }
                if puntos.len() >= 2 {
                    t.breaklines.push(puntos);
                } else {
                    let aviso = format!("Una línea de la capa «{}» tiene todos sus puntos iguales.", l.capa);
                    t.avisos.push((l.linea, aviso));
                }
            }
            Uso::Contorno | Uso::Hueco => {
                let vuelve = puntos.len() > 1 && puntos.first() == puntos.last();
                if vuelve {
                    puntos.pop();
                }
                if puntos.len() < 3 {
                    let aviso = format!("Un polígono de la capa «{}» tiene menos de tres vértices.", l.capa);
                    t.avisos.push((l.linea, aviso));
                    continue;
                }
                if !l.cerrada && !vuelve {
                    let aviso = format!("Una línea de la capa «{}» estaba abierta y se cerró.", l.capa);
                    t.avisos.push((l.linea, aviso));
                }
                if u == Uso::Hueco {
                    &mut t.huecos
                } else {
                    &mut t.contornos
                }
                .push(puntos);
            }
            Uso::Puntos | Uso::Triangulos => {
                let para = if u == Uso::Puntos { "puntos" } else { "triángulos" };
                let aviso = format!("La capa «{}» se usa para {para} y esta línea quedó afuera.", l.capa);
                t.avisos.push((l.linea, aviso));
            }
        }
    }
    // Un punto acotado suele estar en la misma capa que las curvas: vale en cualquiera que se use.
    for p in lectura.puntos.iter().filter(|p| uso(&p.capa) != Uso::Ignorar) {
        t.puntos.push(p.lugar);
    }
    for c in lectura.caras.iter().filter(|c| uso(&c.capa) != Uso::Ignorar) {
        if uso(&c.capa) == Uso::Triangulos {
            t.caras.push(c.vertices);
            continue;
        }
        let aviso = format!("Un triángulo de la capa «{}» quedó afuera: no es una línea.", c.capa);
        t.avisos.push((c.linea, aviso));
    }
    t.avisos.sort();
    t
}

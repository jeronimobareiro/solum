// SPDX-License-Identifier: GPL-3.0-or-later
//! Grillas de alturas, GeoTIFF (OGC GeoTIFF 1.1) y ASCII de Esri, y modelos de geoide.
//!
//! La cota de cada nodo va en el centro de su celda, que es lo que representa un modelo de elevación.

mod asc;
mod geoide;
mod geotiff;

pub use geoide::Geoide;

use std::fs::File;
use std::io::Read as _;
use std::path::Path;

/// Más nodos que esto (800 MB de cotas) no se cargan.
const TOPE: usize = 200_000_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Grilla {
    pub columnas: usize,
    pub filas: usize,
    /// Norte y este del nodo del noroeste; latitud y longitud si es geográfica.
    pub origen: [f64; 2],
    /// Separación entre filas (hacia el sur) y entre columnas (hacia el este).
    pub paso: [f64; 2],
    /// Por filas, de norte a sur. NaN donde no hay dato. En `f32` una cota de 1.000 m se redondea a menos de 0,1 mm.
    pub cotas: Vec<f32>,
    pub geografica: bool,
    pub epsg: Option<u32>,
    /// Metros que mide la unidad de planta. `None` si el archivo no la declara o está en grados.
    pub metros: Option<f64>,
    pub metros_cota: Option<f64>,
}

/// Rectángulo de nodos, con los dos extremos incluidos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Zona {
    pub filas: [usize; 2],
    pub columnas: [usize; 2],
}

/// Dice si los primeros bytes son de un TIFF.
pub fn es_tiff(inicio: &[u8]) -> bool {
    [b"II*\0", b"MM\0*", b"II+\0", b"MM\0+"]
        .iter()
        .any(|f| inicio.starts_with(*f))
}

/// Dice si un texto es una grilla ASCII de Esri.
pub fn es_asc(texto: &str) -> bool {
    texto
        .trim_start()
        .get(..5)
        .is_some_and(|s| s.eq_ignore_ascii_case("ncols"))
}

/// Reconoce el formato por el contenido.
pub fn abrir(ruta: &Path) -> Result<Grilla, String> {
    let falla = |e: std::io::Error| format!("No pude leer {}: {e}", ruta.display());
    let mut inicio = Vec::new();
    File::open(ruta)
        .map_err(falla)?
        .take(64)
        .read_to_end(&mut inicio)
        .map_err(falla)?;
    let g = if es_tiff(&inicio) {
        geotiff::leer(std::io::BufReader::new(File::open(ruta).map_err(falla)?))?
    } else {
        asc::leer(&String::from_utf8_lossy(&std::fs::read(ruta).map_err(falla)?))?
    };
    if g.cotas.iter().all(|z| z.is_nan()) {
        return Err("La grilla no tiene ninguna cota.".to_owned());
    }
    Ok(g)
}

fn cantidad(columnas: usize, filas: usize) -> Result<usize, String> {
    let n = columnas.checked_mul(filas).filter(|n| *n <= TOPE);
    let n = n.ok_or("La grilla es demasiado grande para abrirla entera. Recortala antes a la zona de la obra.")?;
    if columnas < 2 || filas < 2 {
        return Err("La grilla necesita al menos dos filas y dos columnas.".to_owned());
    }
    Ok(n)
}

impl Grilla {
    pub fn toda(&self) -> Zona {
        Zona {
            filas: [0, self.filas - 1],
            columnas: [0, self.columnas - 1],
        }
    }

    pub fn cota(&self, fila: usize, columna: usize) -> Option<f64> {
        let z = f64::from(self.cotas[fila * self.columnas + columna]);
        z.is_finite().then_some(z)
    }

    /// Norte y este del nodo, en la unidad del archivo.
    pub fn lugar(&self, fila: usize, columna: usize) -> [f64; 2] {
        [
            self.origen[0] - fila as f64 * self.paso[0],
            self.origen[1] + columna as f64 * self.paso[1],
        ]
    }

    /// Cuántos nodos quedan con ese salto, contando los que no tienen dato.
    pub fn cuantos(z: Zona, salto: usize) -> usize {
        nodos(z.filas, salto).len() * nodos(z.columnas, salto).len()
    }

    /// La mayor diferencia entre la cota de un nodo que se saltea y la que sale de los cuatro que lo rodean.
    pub fn error(&self, z: Zona, salto: usize) -> f64 {
        let (filas, columnas) = (nodos(z.filas, salto), nodos(z.columnas, salto));
        let mut peor: f64 = 0.0;
        for f in filas.windows(2) {
            for c in columnas.windows(2) {
                let esquinas = [(f[0], c[0]), (f[0], c[1]), (f[1], c[0]), (f[1], c[1])];
                let [Some(a), Some(b), Some(d), Some(e)] = esquinas.map(|(i, j)| self.cota(i, j)) else {
                    continue;
                };
                for i in f[0]..=f[1] {
                    let v = (i - f[0]) as f64 / (f[1] - f[0]) as f64;
                    for j in c[0]..=c[1] {
                        let u = (j - c[0]) as f64 / (c[1] - c[0]) as f64;
                        if let Some(z) = self.cota(i, j) {
                            let t = (1.0 - v) * ((1.0 - u) * a + u * b) + v * ((1.0 - u) * d + u * e);
                            peor = peor.max((z - t).abs());
                        }
                    }
                }
            }
        }
        peor
    }
}

/// Posiciones que quedan de `a` a `b` con un nodo de cada `salto`. Los dos extremos entran siempre.
pub fn nodos([a, b]: [usize; 2], salto: usize) -> Vec<usize> {
    let mut v: Vec<usize> = (a..=b).step_by(salto.max(1)).collect();
    if v.last().is_some_and(|u| *u != b) {
        v.push(b);
    }
    v
}

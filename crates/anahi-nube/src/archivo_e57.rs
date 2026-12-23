// SPDX-License-Identifier: GPL-3.0-or-later
//! E57, según ASTM E2807. Las coordenadas van en metros por norma.
//!
//! La norma no define clases. Se toma como clase el atributo de extensión que se llame
//! `classification`, con los códigos de LAS; si no hay ninguno, `trae_clases` es falso.

use crate::unidades::METROS;
use crate::{Avance, Ficha, Formato, PuntoNube, Recuento, abrir_archivo, falla_disco};
use e57::{E57Reader, Error, PointCloud, RecordName, RecordValue};
use std::fs::File;
use std::io::BufReader;
use std::ops::ControlFlow;
use std::path::Path;

fn falla(e: &Error) -> String {
    let disco = std::error::Error::source(e).and_then(|s| s.downcast_ref::<std::io::Error>());
    match (e, disco) {
        (_, Some(d)) => falla_disco(d),
        (Error::NotImplemented { .. }, _) => "El E57 usa un tipo de dato que Solum todavía no lee.".to_owned(),
        _ => "El E57 está dañado: su contenido no respeta la norma.".to_owned(),
    }
}

fn abrir(ruta: &Path) -> Result<E57Reader<BufReader<File>>, String> {
    E57Reader::new(BufReader::new(abrir_archivo(ruta)?)).map_err(|e| falla(&e))
}

fn columna(nube: &PointCloud, nombre: &RecordName) -> Option<usize> {
    nube.prototype.iter().position(|r| r.name == *nombre)
}

fn columna_clase(nube: &PointCloud) -> Option<usize> {
    nube.prototype.iter().position(
        |r| matches!(&r.name, RecordName::Unknown { name, .. } if name.eq_ignore_ascii_case("classification")),
    )
}

pub(crate) fn ficha(ruta: &Path) -> Result<Ficha, String> {
    let lector = abrir(ruta)?;
    let nubes = lector.pointclouds();
    for (i, n) in nubes.iter().enumerate() {
        Escaneo::nuevo(n, i + 1)?;
    }
    let h = lector.header();
    Ok(Ficha {
        formato: Formato::E57,
        version: format!("{}.{}", h.major, h.minor),
        puntos: total(&nubes)?,
        escaneos: nubes.len(),
        trae_clases: nubes.iter().any(|n| columna_clase(n).is_some()),
        epsg: None,
        wkt: lector
            .coordinate_metadata()
            .filter(|m| !m.is_empty())
            .map(str::to_owned),
        unidad: METROS,
        unidad_cota: METROS,
    })
}

fn total(nubes: &[PointCloud]) -> Result<u64, String> {
    nubes
        .iter()
        .try_fold(0u64, |s, n| s.checked_add(n.records))
        .ok_or_else(|| "El E57 está dañado: la cantidad de puntos es imposible.".to_owned())
}

/// Cómo pasar los valores crudos de un escaneo a coordenadas del archivo.
struct Escaneo<'a> {
    nube: &'a PointCloud,
    numero: usize,
    /// Columnas de x, y, z y de su estado.
    cartesianas: Option<([usize; 3], Option<usize>)>,
    /// Columnas de distancia, azimut y elevación, y de su estado.
    esfericas: Option<([usize; 3], Option<usize>)>,
    clase: Option<usize>,
    /// Filas de la rotación de la pose.
    giro: [[f64; 3]; 3],
    traslado: [f64; 3],
}

impl<'a> Escaneo<'a> {
    fn nuevo(nube: &'a PointCloud, numero: usize) -> Result<Self, String> {
        use RecordName::*;
        let grupo = |nombres: [RecordName; 3], estado: RecordName| {
            let [a, b, c] = nombres.map(|n| columna(nube, &n));
            Some(([a?, b?, c?], columna(nube, &estado)))
        };
        let cartesianas = grupo([CartesianX, CartesianY, CartesianZ], CartesianInvalidState);
        let esfericas = grupo(
            [SphericalRange, SphericalAzimuth, SphericalElevation],
            SphericalInvalidState,
        );
        if nube.records > 0 && cartesianas.is_none() && esfericas.is_none() {
            return Err(format!("El escaneo {numero} del E57 no trae coordenadas."));
        }
        let pose = nube.transform.clone().unwrap_or_default();
        let (q, t) = (pose.rotation, pose.translation);
        let norma = (q.w * q.w + q.x * q.x + q.y * q.y + q.z * q.z).sqrt();
        // La norma pide un cuaternión unitario. Uno de otro tamaño deformaría la nube sin avisar.
        if !((norma - 1.0).abs() < 1e-3 && [t.x, t.y, t.z].iter().all(|v| v.is_finite())) {
            return Err(format!("La posición del escaneo {numero} del E57 está dañada."));
        }
        let [w, x, y, z] = [q.w, q.x, q.y, q.z].map(|v| v / norma);
        Ok(Self {
            nube,
            numero,
            cartesianas,
            esfericas,
            clase: columna_clase(nube),
            giro: [
                [
                    1.0 - 2.0 * (y * y + z * z),
                    2.0 * (x * y - w * z),
                    2.0 * (x * z + w * y),
                ],
                [
                    2.0 * (x * y + w * z),
                    1.0 - 2.0 * (x * x + z * z),
                    2.0 * (y * z - w * x),
                ],
                [
                    2.0 * (x * z - w * y),
                    2.0 * (y * z + w * x),
                    1.0 - 2.0 * (x * x + y * y),
                ],
            ],
            traslado: [t.x, t.y, t.z],
        })
    }

    fn valor(&self, v: &[RecordValue], i: usize) -> Result<f64, String> {
        v[i].to_f64(&self.nube.prototype[i].data_type).map_err(|e| falla(&e))
    }

    /// Los tres valores del grupo, si su estado dice que son válidos (0) y no una dirección (1) o nada (2).
    fn terna(&self, v: &[RecordValue], grupo: Option<([usize; 3], Option<usize>)>) -> Result<Option<[f64; 3]>, String> {
        let Some(([a, b, c], estado)) = grupo else {
            return Ok(None);
        };
        if let Some(e) = estado
            && self.valor(v, e)? != 0.0
        {
            return Ok(None);
        }
        let t = [self.valor(v, a)?, self.valor(v, b)?, self.valor(v, c)?];
        Ok(t.iter().all(|x| x.is_finite()).then_some(t))
    }

    fn punto(&self, v: &[RecordValue]) -> Result<Option<PuntoNube>, String> {
        let local = match self.terna(v, self.cartesianas)? {
            Some(p) => p,
            None => match self.terna(v, self.esfericas)? {
                Some([d, azimut, elevacion]) => {
                    let planta = d * elevacion.cos();
                    [planta * azimut.cos(), planta * azimut.sin(), d * elevacion.sin()]
                }
                None => return Ok(None),
            },
        };
        let clase = match self.clase {
            None => 0,
            Some(i) => {
                let c = self.valor(v, i)?;
                if c.fract() != 0.0 || !(0.0..=255.0).contains(&c) {
                    return Err(format!(
                        "El escaneo {} del E57 trae una clase que no va de 0 a 255: {c}.",
                        self.numero
                    ));
                }
                c as u8
            }
        };
        let [este, norte, cota] = std::array::from_fn(|i| {
            let g = self.giro[i];
            g[0] * local[0] + g[1] * local[1] + g[2] * local[2] + self.traslado[i]
        });
        Ok(Some(PuntoNube {
            este,
            norte,
            cota,
            clase,
        }))
    }
}

pub(crate) fn recorrer(
    ruta: &Path,
    bloque: usize,
    mut recibir: impl FnMut(&[PuntoNube], Avance) -> ControlFlow<()>,
) -> Result<Recuento, String> {
    let mut lector = abrir(ruta)?;
    let nubes = lector.pointclouds();
    let total = total(&nubes)?;
    let mut puntos = Vec::new();
    let mut r = Recuento::nuevo();
    let mut en_bloque = 0;
    for (i, nube) in nubes.iter().enumerate().filter(|(_, n)| n.records > 0) {
        let escaneo = Escaneo::nuevo(nube, i + 1)?;
        for crudo in lector.pointcloud_raw(nube).map_err(|e| falla(&e))? {
            r.leidos += 1;
            en_bloque += 1;
            match escaneo.punto(&crudo.map_err(|e| falla(&e))?)? {
                Some(p) => {
                    r.sumar(&p);
                    puntos.push(p);
                }
                None => r.sin_coordenada += 1,
            }
            if en_bloque == bloque || r.leidos == total {
                let avance = Avance {
                    leidos: r.leidos,
                    total,
                };
                if recibir(&puntos, avance).is_break() {
                    return Ok(r);
                }
                puntos.clear();
                en_bloque = 0;
            }
        }
    }
    r.completo = true;
    Ok(r)
}

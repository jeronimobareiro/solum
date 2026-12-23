// SPDX-License-Identifier: GPL-3.0-or-later
//! Nubes de puntos LAS, LAZ y E57, por bloques y sin cargar el archivo entero.
//!
//! [`Nube::abrir`] lee solo el encabezado; [`Nube::recorrer`] entrega los puntos por bloques;
//! [`Nube::aligerar`] se queda con las clases elegidas y un punto por celda.
//!
//! Especificaciones: ASPRS LAS 1.4 R15 y ASTM E2807 (E57). LAZ es LAS comprimido con LASzip.

mod aligerar;
mod archivo_e57;
mod archivo_las;
mod unidades;

use std::fs::File;
use std::io::Read;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

pub use aligerar::{Ajuste, Aligerado, Aligerador};
pub use unidades::Unidad;

/// Cantidad de puntos por bloque que equilibra memoria (unos 32 MB) y velocidad.
pub const BLOQUE: usize = 1_000_000;

/// Punto con las coordenadas del archivo, sin restarle ningún origen ni convertir unidades.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PuntoNube {
    pub este: f64,
    pub norte: f64,
    pub cota: f64,
    /// Código ASPRS (ver [`nombre_clase`]). Es 0 si el archivo no trae clases.
    pub clase: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Formato {
    Las,
    Laz,
    E57,
}

/// Lo que el encabezado dice de la nube, antes de leer los puntos.
#[derive(Clone, Debug, PartialEq)]
pub struct Ficha {
    pub formato: Formato,
    pub version: String,
    pub puntos: u64,
    /// Escaneos dentro del archivo. LAS y LAZ tienen siempre uno.
    pub escaneos: usize,
    pub trae_clases: bool,
    /// Código EPSG del sistema proyectado, si el archivo lo declara como GeoTIFF.
    pub epsg: Option<u16>,
    /// Sistema de coordenadas en WKT, tal como viene.
    pub wkt: Option<String>,
    /// Unidad de este y norte. Quien usa la nube tiene que convertir o rechazar lo que no sea metros.
    pub unidad: Unidad,
    pub unidad_cota: Unidad,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Avance {
    pub leidos: u64,
    pub total: u64,
}

/// Qué se leyó. `leidos` es la suma de `por_clase`, `retirados` y `sin_coordenada`.
#[derive(Clone, Debug, PartialEq)]
pub struct Recuento {
    pub leidos: u64,
    /// Puntos entregados de cada clase.
    pub por_clase: [u64; 256],
    /// Marcados como borrados (bit *withheld* de LAS). No se entregan.
    pub retirados: u64,
    /// Rayos del escáner que no dieron en nada (E57). No se entregan.
    pub sin_coordenada: u64,
    /// Mínimo y máximo de este, norte y cota de lo entregado.
    pub limites: Option<([f64; 3], [f64; 3])>,
    /// Falso si quien recibía los bloques cortó antes del final.
    pub completo: bool,
}

impl Recuento {
    fn nuevo() -> Self {
        Self {
            leidos: 0,
            por_clase: [0; 256],
            retirados: 0,
            sin_coordenada: 0,
            limites: None,
            completo: false,
        }
    }

    fn sumar(&mut self, p: &PuntoNube) {
        self.por_clase[usize::from(p.clase)] += 1;
        let v = [p.este, p.norte, p.cota];
        let (min, max) = self.limites.get_or_insert((v, v));
        for i in 0..3 {
            min[i] = min[i].min(v[i]);
            max[i] = max[i].max(v[i]);
        }
    }

    pub fn entregados(&self) -> u64 {
        self.por_clase.iter().sum()
    }
}

/// Archivo de nube ya reconocido. Guarda la ruta, así que se puede recorrer varias veces y desde otro hilo.
#[derive(Clone, Debug)]
pub struct Nube {
    ruta: PathBuf,
    ficha: Ficha,
}

impl Nube {
    /// Reconoce el formato por el contenido, no por la extensión, y lee el encabezado.
    pub fn abrir(ruta: &Path) -> Result<Self, String> {
        let mut firma = Vec::new();
        abrir_archivo(ruta)?
            .take(8)
            .read_to_end(&mut firma)
            .map_err(|e| falla_disco(&e))?;
        let ficha = if firma.starts_with(b"LASF") {
            archivo_las::ficha(ruta)?
        } else if firma == b"ASTM-E57" {
            archivo_e57::ficha(ruta)?
        } else {
            return Err("El archivo no es una nube LAS, LAZ ni E57.".to_owned());
        };
        if ficha.puntos == 0 {
            return Err("El encabezado de la nube dice que no tiene ningún punto.".to_owned());
        }
        Ok(Self {
            ruta: ruta.to_owned(),
            ficha,
        })
    }

    pub fn ficha(&self) -> &Ficha {
        &self.ficha
    }

    /// Entrega los puntos en el orden del archivo, en bloques de hasta `bloque`.
    /// Con `ControlFlow::Break` se corta la lectura sin error.
    pub fn recorrer(
        &self,
        bloque: usize,
        recibir: impl FnMut(&[PuntoNube], Avance) -> ControlFlow<()>,
    ) -> Result<Recuento, String> {
        let bloque = bloque.max(1);
        match self.ficha.formato {
            Formato::Las | Formato::Laz => archivo_las::recorrer(&self.ruta, bloque, recibir),
            Formato::E57 => archivo_e57::recorrer(&self.ruta, bloque, recibir),
        }
    }

    /// Recorre la nube y deja un punto por celda, solo de las clases elegidas.
    /// En memoria quedan nada más que los puntos conservados y un bloque.
    pub fn aligerar(
        &self,
        ajuste: &Ajuste,
        mut avisar: impl FnMut(Avance) -> ControlFlow<()>,
    ) -> Result<(Aligerado, Recuento), String> {
        let mut a = Aligerador::nuevo(ajuste)?;
        let mut falla = None;
        let recuento = self.recorrer(BLOQUE, |puntos, avance| {
            if let Err(e) = a.agregar(puntos) {
                falla = Some(e);
                return ControlFlow::Break(());
            }
            avisar(avance)
        })?;
        match falla {
            Some(e) => Err(e),
            None => Ok((a.terminar(), recuento)),
        }
    }
}

fn abrir_archivo(ruta: &Path) -> Result<File, String> {
    File::open(ruta).map_err(|e| falla_disco(&e))
}

fn falla_disco(e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    match e.kind() {
        NotFound => "No se encontró el archivo.".to_owned(),
        PermissionDenied => "No hay permiso para leer el archivo.".to_owned(),
        UnexpectedEof => "La nube está cortada: el archivo termina antes de lo que dice su encabezado.".to_owned(),
        InvalidData | InvalidInput => "La nube está dañada: hay datos que no se pueden interpretar.".to_owned(),
        _ => match e.raw_os_error() {
            Some(n) => format!("El disco no pudo leer el archivo (error {n} del sistema)."),
            None => "El disco no pudo leer el archivo.".to_owned(),
        },
    }
}

/// Nombre de la clase según la tabla de ASPRS LAS 1.4 R15 (formatos de punto 6 a 10).
/// La 8 y la 12 son de versiones anteriores y siguen apareciendo en archivos reales.
pub fn nombre_clase(clase: u8) -> &'static str {
    match clase {
        0 => "Nunca clasificado",
        1 => "Sin clasificar",
        2 => "Suelo",
        3 => "Vegetación baja",
        4 => "Vegetación media",
        5 => "Vegetación alta",
        6 => "Edificación",
        7 => "Ruido bajo",
        8 => "Punto clave del modelo",
        9 => "Agua",
        10 => "Vía férrea",
        11 => "Calzada",
        12 => "Solape entre pasadas",
        13 => "Cable de guarda",
        14 => "Cable conductor",
        15 => "Torre de transmisión",
        16 => "Conector de línea eléctrica",
        17 => "Tablero de puente",
        18 => "Ruido alto",
        19 => "Estructura elevada",
        20 => "Suelo ignorado",
        21 => "Nieve",
        22 => "Exclusión temporal",
        23..=63 => "Reservada",
        64..=255 => "Propia del archivo",
    }
}

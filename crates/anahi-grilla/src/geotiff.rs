// SPDX-License-Identifier: GPL-3.0-or-later
//! GeoTIFF de una banda con la norma OGC 19-008r4 (GeoTIFF 1.1).

use std::io::{Read, Seek};

use tiff::decoder::{Decoder, DecodingResult, Limits};
use tiff::tags::Tag;

use crate::{Grilla, cantidad};

/// `ModelTransformationTag`, que la biblioteca no nombra.
const TRANSFORMACION: Tag = Tag::Unknown(34264);

fn falla(e: &tiff::TiffError) -> String {
    format!("No pude leer el GeoTIFF: {e}")
}

pub fn leer(archivo: impl Read + Seek) -> Result<Grilla, String> {
    let mut d = Decoder::new(archivo).map_err(|e| falla(&e))?;
    let (ancho, alto) = d.dimensions().map_err(|e| falla(&e))?;
    let (columnas, filas) = (ancho as usize, alto as usize);
    let n = cantidad(columnas, filas)?;
    // Una tira puede ser la imagen entera y un cuadro puede sobrar por los bordes; más que eso es un archivo roto.
    let mut limites = Limits::default();
    limites.decoding_buffer_size = n * 8 + (64 << 20);
    limites.intermediate_buffer_size = limites.decoding_buffer_size;
    limites.ifd_value_size = 16 << 20;
    let mut d = d.with_limits(limites);
    let bandas = d
        .find_tag_unsigned::<u16>(Tag::SamplesPerPixel)
        .map_err(|e| falla(&e))?;
    if bandas.is_some_and(|b| b != 1) {
        return Err("La imagen tiene varias bandas: es una foto u ortofoto y no un modelo de elevación.".to_owned());
    }
    let reales = |d: &mut Decoder<_>, t: Tag| -> Vec<f64> { d.get_tag_f64_vec(t).unwrap_or_default() };
    let escala = reales(&mut d, Tag::ModelPixelScaleTag);
    let amarre = reales(&mut d, Tag::ModelTiepointTag);
    let matriz = reales(&mut d, TRANSFORMACION);
    let claves = Claves(d.get_tag_u16_vec(Tag::GeoKeyDirectoryTag).unwrap_or_default());
    // Esquina o centro del píxel (0, 0), según la clase de imagen.
    let (este, norte, dx, dy) = match (&escala[..], &amarre[..], &matriz[..]) {
        ([sx, sy, ..], [i, j, _, x, y, ..], _) => (x - i * sx, y + j * sy, *sx, *sy),
        (_, _, [a, b, _, x, c, e, _, y, ..]) if *b == 0.0 && *c == 0.0 => (*x, *y, *a, -e),
        (_, _, [_, ..]) => return Err("La grilla está girada y Solum todavía no la lee.".to_owned()),
        _ => return Err("El TIFF no dice dónde está: le faltan los datos de GeoTIFF.".to_owned()),
    };
    if !(dx > 0.0 && dy > 0.0 && este.is_finite() && norte.is_finite()) {
        return Err("La ubicación de la grilla no es válida.".to_owned());
    }
    // GTRasterTypeGeoKey: 1 es área y el amarre cae en la esquina; 2 es punto y cae en el centro.
    let medio = if claves.valor(1025) == Some(2) { 0.0 } else { 0.5 };
    let vacio: Option<f64> = (d.get_tag_ascii_string(Tag::GdalNodata).ok())
        .and_then(|s| s.trim_matches(|c: char| c == '\0' || c.is_whitespace()).parse().ok());

    let mut cotas = vec![f32::NAN; n];
    let (lado_x, lado_y) = d.chunk_dimensions();
    let (lado_x, lado_y) = (lado_x as usize, lado_y as usize);
    if lado_x == 0 || lado_y == 0 {
        return Err("El GeoTIFF está dañado: sus cuadros no tienen tamaño.".to_owned());
    }
    let por_fila = columnas.div_ceil(lado_x);
    for k in 0..por_fila * filas.div_ceil(lado_y) {
        #[allow(clippy::cast_possible_truncation)] // hay menos trozos que nodos
        let indice = k as u32;
        let util = d.chunk_data_dimensions(indice).0 as usize;
        let v = a_reales(d.read_chunk(indice).map_err(|e| falla(&e))?, vacio)?;
        let (x0, y0) = (k % por_fila * lado_x, k / por_fila * lado_y);
        for (j, fila) in v.chunks_exact(util.max(1)).enumerate().take(filas - y0) {
            let desde = (y0 + j) * columnas + x0;
            cotas[desde..desde + util].copy_from_slice(fila);
        }
    }
    let geografica = claves.valor(1024) == Some(2);
    let lineal = |c: u16| match claves.valor(c) {
        Some(9001) => Some(1.0),
        Some(9002) => Some(0.3048),
        Some(9003) => Some(1200.0 / 3937.0),
        _ => None,
    };
    let epsg = claves.valor(if geografica { 2048 } else { 3072 });
    Ok(Grilla {
        columnas,
        filas,
        origen: [norte - medio * dy, este + medio * dx],
        paso: [dy, dx],
        cotas,
        geografica,
        // 32767 es «definido por quien lo hizo».
        epsg: epsg.filter(|e| *e != 32767).map(u32::from),
        metros: lineal(3076),
        metros_cota: lineal(4099),
    })
}

/// Directorio de claves: grupos de cuatro números después de un encabezado de cuatro.
struct Claves(Vec<u16>);

impl Claves {
    fn valor(&self, clave: u16) -> Option<u16> {
        let c = self.0.get(4..)?.chunks_exact(4).find(|c| c[0] == clave)?;
        // Con otra ubicación el valor está en una tabla de textos o reales.
        (c[1] == 0).then_some(c[3])
    }
}

#[allow(clippy::cast_possible_truncation)] // cotas: ver `Grilla::cotas`
fn a_reales(d: DecodingResult, vacio: Option<f64>) -> Result<Vec<f32>, String> {
    fn pasar<T: Copy>(v: &[T], vacio: Option<f64>, f: impl Fn(T) -> f64) -> Vec<f32> {
        v.iter()
            .map(|x| f(*x))
            .map(|z| {
                // Sin declarar, un número imposible como cota también es un hueco: −32768, ±3,4e38.
                if vacio == Some(z) || z.abs() > 2.0e4 {
                    f32::NAN
                } else {
                    z as f32
                }
            })
            .collect()
    }
    // El hueco se declara con las cifras de un `f32`: se compara como `f32`.
    let vacio_corto = vacio.map(|v| f64::from(v as f32));
    Ok(match d {
        DecodingResult::U8(v) => pasar(&v, vacio, f64::from),
        DecodingResult::I8(v) => pasar(&v, vacio, f64::from),
        DecodingResult::U16(v) => pasar(&v, vacio, f64::from),
        DecodingResult::I16(v) => pasar(&v, vacio, f64::from),
        DecodingResult::U32(v) => pasar(&v, vacio, f64::from),
        DecodingResult::I32(v) => pasar(&v, vacio, f64::from),
        DecodingResult::F32(v) => pasar(&v, vacio_corto, f64::from),
        DecodingResult::F64(v) => pasar(&v, vacio, |z| z),
        _ => return Err("Las cotas del GeoTIFF están en un tipo de número que Solum no lee.".to_owned()),
    })
}

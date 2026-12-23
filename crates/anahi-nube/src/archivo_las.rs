// SPDX-License-Identifier: GPL-3.0-or-later
//! LAS 1.0 a 1.4 y LAZ, según ASPRS LAS 1.4 R15.

use crate::unidades::{Unidad, de_geotiff, de_wkt};
use crate::{Avance, Ficha, Formato, PuntoNube, Recuento, abrir_archivo, falla_disco};
use las::{Error, PointDataBuilder, Reader, raw};
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::ops::ControlFlow;
use std::path::Path;

fn falla(e: &Error) -> String {
    match e {
        Error::Io(e) => falla_disco(e),
        Error::LasZipError(_) | Error::LasZipVlrNotFound => {
            "El LAZ está cortado o dañado: no se puede descomprimir.".to_owned()
        }
        Error::InvalidPointFormatNumber(n) => format!("El LAS usa el formato de punto {n}, que no existe en la norma."),
        Error::PointDataRecordLengthTooLarge { len, .. } => {
            format!("El encabezado del LAS está dañado: {len} bytes por punto no alcanzan para su formato.")
        }
        _ => "El encabezado del LAS está dañado.".to_owned(),
    }
}

/// Comprueba contra el tamaño real del archivo todo lo que la biblioteca usa para reservar memoria
/// o ubicarse; ella confía en el encabezado.
fn revisar(ruta: &Path) -> Result<(), String> {
    let mut archivo = BufReader::new(abrir_archivo(ruta)?);
    let h = raw::Header::read_from(&mut archivo).map_err(|e| falla(&e))?;
    let tamano = archivo.seek(SeekFrom::End(0)).map_err(|e| falla_disco(&e))?;
    let cortada = || falla_disco(&std::io::ErrorKind::UnexpectedEof.into());

    let inicio = u64::from(h.offset_to_point_data);
    let largo = u64::from(h.point_data_record_length).max(1);
    // Un LAS 1.4 puede traer las dos cantidades; manda la de 32 bits si no es cero, igual que en la biblioteca.
    let puntos = match (h.number_of_point_records, h.large_file) {
        (0, Some(g)) => g.number_of_point_records,
        (n, _) => u64::from(n),
    };
    if inicio > tamano {
        return Err(cortada());
    }
    let fin = puntos
        .checked_mul(largo)
        .and_then(|b| b.checked_add(inicio))
        .ok_or_else(|| "El encabezado del LAS está dañado: la cantidad de puntos es imposible.".to_owned())?;
    // LASzip marca la compresión en los dos bits altos del formato de punto.
    let comprimido = h.point_data_record_format & 0b1100_0000 != 0;
    if !comprimido && fin > tamano {
        return Err(format!(
            "La nube está cortada: dice tener {puntos} puntos y en el archivo hay {}.",
            (tamano - inicio) / largo
        ));
    }
    for (nombre, escala, desplazamiento) in [
        ("este", h.x_scale_factor, h.x_offset),
        ("norte", h.y_scale_factor, h.y_offset),
        ("cota", h.z_scale_factor, h.z_offset),
    ] {
        if !escala.is_finite() || escala == 0.0 || !desplazamiento.is_finite() {
            return Err(format!(
                "El encabezado del LAS está dañado: la escala de {nombre} no es válida."
            ));
        }
    }
    if let Some(e) = h.evlr {
        // Cabecera de 60 bytes con el largo de los datos en el byte 20.
        let mut largo = [0; 8];
        let datos = e.start_of_first_evlr.checked_add(60).ok_or_else(cortada)?;
        archivo
            .seek(SeekFrom::Start(datos - 40))
            .and_then(|_| archivo.read_exact(&mut largo))
            .map_err(|e| falla_disco(&e))?;
        if datos
            .checked_add(u64::from_le_bytes(largo))
            .is_none_or(|fin| fin > tamano)
        {
            return Err(cortada());
        }
    }
    Ok(())
}

fn abrir(ruta: &Path) -> Result<Reader, String> {
    revisar(ruta)?;
    let lector = Reader::new(BufReader::new(abrir_archivo(ruta)?)).map_err(|e| falla(&e))?;
    let h = lector.header();
    if h.point_format().is_compressed {
        // LASzip declara aparte el largo de cada punto. Si no coincide, el descompresor aborta el programa.
        let largo = h.laz_vlr().map_err(|e| falla(&e))?.items_size();
        if largo != u64::from(h.point_format().len()) {
            return Err(falla(&Error::LasZipVlrNotFound));
        }
    }
    Ok(lector)
}

pub(crate) fn ficha(ruta: &Path) -> Result<Ficha, String> {
    let lector = abrir(ruta)?;
    let h = lector.header();
    let wkt = h
        .get_wkt_crs_bytes()
        .map(|b| String::from_utf8_lossy(b).trim_end_matches('\0').to_owned())
        .filter(|w| !w.is_empty());
    let geotiff = h.get_geotiff_crs().ok().flatten();
    let (unidad, unidad_cota) = match (&wkt, &geotiff) {
        (Some(w), _) => de_wkt(w),
        (None, Some(g)) => de_geotiff(g),
        (None, None) => (Unidad::SinDeclarar, Unidad::SinDeclarar),
    };
    Ok(Ficha {
        formato: if h.point_format().is_compressed {
            Formato::Laz
        } else {
            Formato::Las
        },
        version: format!("{}.{}", h.version().major, h.version().minor),
        puntos: h.number_of_points(),
        escaneos: 1,
        trae_clases: true,
        // Fuera de 1024 a 32766 no es un código EPSG (OGC GeoTIFF 1.1).
        epsg: geotiff
            .and_then(|g| g.get_projected_crs_geo_key_value())
            .filter(|c| (1024..=32766).contains(c)),
        wkt,
        unidad,
        unidad_cota,
    })
}

pub(crate) fn recorrer(
    ruta: &Path,
    bloque: usize,
    mut recibir: impl FnMut(&[PuntoNube], Avance) -> ControlFlow<()>,
) -> Result<Recuento, String> {
    let mut lector = abrir(ruta)?;
    let total = lector.header().number_of_points();
    let mut datos = PointDataBuilder::new().for_header(lector.header()).build();
    // Bit de retirado, siempre en el byte 15: tabla 9 (formatos 0 a 5) y tabla 16 (6 a 10) de la norma.
    let retirado = if datos.format().is_extended {
        0b0000_0100
    } else {
        0b1000_0000
    };
    let mut puntos = Vec::new();
    let mut r = Recuento::nuevo();
    while r.leidos < total {
        let n = lector.fill_points(bloque as u64, &mut datos).map_err(|e| falla(&e))?;
        r.leidos += n;
        puntos.clear();
        let registros = datos.raw_bytes().chunks_exact(datos.record_len());
        let columnas = datos.x().zip(datos.y()).zip(datos.z()).zip(datos.classification());
        for (registro, (((este, norte), cota), clase)) in registros.zip(columnas) {
            if registro[15] & retirado != 0 {
                r.retirados += 1;
                continue;
            }
            let p = PuntoNube {
                este,
                norte,
                cota,
                clase,
            };
            r.sumar(&p);
            puntos.push(p);
        }
        let avance = Avance {
            leidos: r.leidos,
            total,
        };
        if recibir(&puntos, avance).is_break() {
            return Ok(r);
        }
    }
    r.completo = true;
    Ok(r)
}

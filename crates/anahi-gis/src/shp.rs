// SPDX-License-Identifier: GPL-3.0-or-later
//! SHP: el dibujo en `.shp`, su índice en `.shx`, la tabla en `.dbf` y el sistema en `.prj`.
//!
//! Según la descripción que publicó ESRI en julio de 1998.

use std::borrow::Cow;
use std::io::{Cursor, Read, Seek, Write};

use ::zip::write::SimpleFileOptions;
use ::zip::{ZipArchive, ZipWriter};

use crate::{Capa, Geometria, Lugar, Poligono, Rasgo, Sistema, Valor, abrir, anillo, area, prj};

/// Los archivos de una capa, cada uno con sus bytes. Solo el primero hace falta para ver el dibujo.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Archivos {
    pub shp: Vec<u8>,
    pub dbf: Option<Vec<u8>>,
    pub prj: Option<Vec<u8>>,
    pub cpg: Option<Vec<u8>>,
}

/// Tope de lo que se descomprime: un archivo hostil de pocos KB puede declarar terabytes.
pub(crate) const TOPE: u64 = 1 << 30;

fn u32_le(d: &[u8], i: usize) -> Option<usize> {
    let v = u32::from_le_bytes(d.get(i..i.checked_add(4)?)?.try_into().ok()?);
    usize::try_from(v).ok()
}

fn u32_be(d: &[u8], i: usize) -> Option<usize> {
    let v = u32::from_be_bytes(d.get(i..i.checked_add(4)?)?.try_into().ok()?);
    usize::try_from(v).ok()
}

fn f64_le(d: &[u8], i: usize) -> Option<f64> {
    let v = f64::from_le_bytes(d.get(i..i.checked_add(8)?)?.try_into().ok()?);
    v.is_finite().then_some(v)
}

/// Junta cada hueco con el borde que lo contiene. Los bordes van a favor del reloj.
fn poligonos(anillos: Vec<Vec<Lugar>>) -> Vec<Poligono> {
    let (bordes, huecos): (Vec<_>, Vec<_>) = anillos.into_iter().partition(|a| area(a) <= 0.0);
    let mut v: Vec<Poligono> = (bordes.into_iter())
        .map(|borde| Poligono {
            borde,
            huecos: Vec::new(),
        })
        .collect();
    let adentro = |p: &[Lugar], q: Lugar| {
        let mut si = false;
        for i in 0..p.len() {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < a[0] + (q[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]) {
                si = !si;
            }
        }
        si
    };
    let mut sueltos = Vec::new();
    for h in huecos {
        // Un vértice puede tocar el borde: decide la mayoría.
        let suyo = v
            .iter_mut()
            .find(|p| h.iter().filter(|q| adentro(&p.borde, **q)).count() * 2 > h.len());
        match suyo {
            Some(p) => p.huecos.push(h),
            None => sueltos.push(Poligono {
                borde: h,
                huecos: Vec::new(),
            }),
        }
    }
    // Hay programas que escriben los bordes al revés.
    v.extend(sueltos);
    v
}

/// Un dibujo. Los tipos con cota son los de 11 a 18, y los que solo llevan medida, los de 21 a 28.
fn geometria(d: &[u8]) -> Option<(Geometria, bool)> {
    let tipo = u32_le(d, 0)?;
    let con_cota = (11..=18).contains(&tipo);
    let xy = |i: usize| Some([f64_le(d, i)?, f64_le(d, i + 8)?]);
    let g = match tipo {
        0 => Geometria::Nada,
        1 | 11 | 21 => {
            let [x, y] = xy(4)?;
            let z = if con_cota { f64_le(d, 20)? } else { 0.0 };
            Geometria::Puntos(vec![[x, y, z]])
        }
        8 | 18 | 28 => {
            let n = u32_le(d, 36)?;
            Geometria::Puntos(leer_puntos(d, 40, n, con_cota)?)
        }
        3 | 5 | 13 | 15 | 23 | 25 => {
            let (partes, n) = (u32_le(d, 36)?, u32_le(d, 40)?);
            let desde = 44 + partes.checked_mul(4)?;
            let v = leer_puntos(d, desde, n, con_cota)?;
            let mut lineas = Vec::new();
            for i in 0..partes {
                let a = u32_le(d, 44 + 4 * i)?;
                let b = if i + 1 < partes { u32_le(d, 48 + 4 * i)? } else { n };
                lineas.push(v.get(a..b)?.to_vec());
            }
            if tipo % 10 == 3 {
                Geometria::Lineas(lineas)
            } else {
                Geometria::Poligonos(poligonos(lineas.into_iter().map(abrir).collect()))
            }
        }
        _ => return None,
    };
    Some((g, con_cota))
}

fn leer_puntos(d: &[u8], desde: usize, n: usize, con_cota: bool) -> Option<Vec<Lugar>> {
    let fin = desde.checked_add(n.checked_mul(16)?)?;
    // Antes de reservar lugar: el archivo puede declarar cualquier cantidad.
    d.get(desde..fin)?;
    (0..n)
        .map(|i| {
            // Las cotas van después de su mínima y su máxima.
            let z = if con_cota { f64_le(d, fin + 16 + 8 * i)? } else { 0.0 };
            Some([f64_le(d, desde + 16 * i)?, f64_le(d, desde + 16 * i + 8)?, z])
        })
        .collect()
}

/// Los textos de la tabla. Sin `.cpg`, se prueba UTF-8 y si no, Windows-1252.
fn texto(d: &[u8], utf8: bool) -> String {
    let s = match std::str::from_utf8(d) {
        Ok(s) => s.to_owned(),
        // Un campo UTF-8 puede quedar cortado en medio de una letra.
        Err(e) if utf8 => String::from_utf8_lossy(&d[..e.valid_up_to()]).into_owned(),
        Err(_) => d.iter().map(|b| char::from(*b)).collect(),
    };
    s.trim_matches(['\0', ' ']).to_owned()
}

struct Tabla {
    campos: Vec<String>,
    filas: Vec<Vec<Valor>>,
}

fn tabla(d: &[u8], utf8: bool) -> Option<Tabla> {
    let u16_le = |i: usize| Some(usize::from(u16::from_le_bytes(d.get(i..i + 2)?.try_into().ok()?)));
    let (n, desde, largo) = (u32_le(d, 4)?, u16_le(8)?, u16_le(10)?);
    let mut campos = Vec::new();
    let mut i = 32;
    let mut lugar = 1;
    while d.get(i).is_some_and(|b| *b != 0x0D) && i + 32 <= desde {
        let f = d.get(i..i + 32)?;
        let fin = f[..11].iter().position(|b| *b == 0).unwrap_or(11);
        let ancho = usize::from(f[16]);
        campos.push((texto(&f[..fin], utf8), f[11], lugar..lugar + ancho));
        lugar += ancho;
        i += 32;
    }
    if lugar > largo || largo == 0 {
        return None;
    }
    // Lo que falte al final queda vacío: el dibujo está completo igual.
    let filas = (d.get(desde..)?.chunks_exact(largo).take(n))
        .map(|f| {
            (campos.iter())
                .map(|(_, tipo, r)| {
                    let s = texto(&f[r.clone()], utf8);
                    match tipo {
                        // Un número que no entra se llena de asteriscos.
                        b'N' | b'F' => s
                            .parse()
                            .ok()
                            .filter(|v: &f64| v.is_finite())
                            .map_or(Valor::Nada, Valor::Numero),
                        _ if s.is_empty() => Valor::Nada,
                        b'D' if s.len() == 8 && s.is_ascii() => {
                            Valor::Texto(format!("{}-{}-{}", &s[..4], &s[4..6], &s[6..]))
                        }
                        _ => Valor::Texto(s),
                    }
                })
                .collect()
        })
        .collect();
    Some(Tabla {
        campos: campos.into_iter().map(|c| c.0).collect(),
        filas,
    })
}

pub fn leer(nombre: &str, a: &Archivos) -> Result<Capa, String> {
    let d = &a.shp[..];
    if u32_be(d, 0) != Some(9994) || d.len() < 100 {
        return Err(format!("{nombre}.shp no es un SHP, o está cortado."));
    }
    let utf8 = (a.cpg.as_ref()).is_some_and(|c| {
        let c = String::from_utf8_lossy(c).to_uppercase().replace('-', "");
        c.trim() == "UTF8" || c.trim() == "65001"
    });
    let t = match &a.dbf {
        Some(d) => tabla(d, utf8).ok_or_else(|| format!("La tabla {nombre}.dbf está dañada."))?,
        None => Tabla {
            campos: Vec::new(),
            filas: Vec::new(),
        },
    };
    let mut capa = Capa {
        nombre: nombre.to_owned(),
        sistema: (a.prj.as_ref()).map_or(Sistema::SinDefinir, |p| prj::leer(&String::from_utf8_lossy(p))),
        con_cota: false,
        campos: t.campos,
        rasgos: Vec::new(),
    };
    let mut filas = t.filas.into_iter();
    let mut i = 100;
    // El largo va en palabras de 16 bits.
    while let Some(largo) = u32_be(d, i + 4).and_then(|l| l.checked_mul(2)) {
        let roto = || {
            format!(
                "El dibujo {} de {nombre}.shp está dañado, o es de una clase que Solum no lee.",
                capa.rasgos.len() + 1
            )
        };
        let (g, z) = (d.get(i + 8..(i + 8).saturating_add(largo)))
            .and_then(geometria)
            .ok_or_else(roto)?;
        capa.con_cota |= z;
        let valores = filas.next().unwrap_or_else(|| vec![Valor::Nada; capa.campos.len()]);
        capa.rasgos.push(Rasgo { geometria: g, valores });
        i += 8 + largo;
    }
    Ok(capa)
}

/// Las capas de un ZIP, por nombre.
pub fn leer_zip(origen: impl Read + Seek) -> Result<Vec<Capa>, String> {
    let malo = |e: ::zip::result::ZipError| format!("No pude abrir el ZIP: {e}");
    let mut z = ZipArchive::new(origen).map_err(malo)?;
    let mut v: Vec<(String, Archivos)> = Vec::new();
    let mut queda = TOPE;
    let nombres: Vec<String> = z.file_names().flatten().map(Cow::into_owned).collect();
    let partes = |n: &str| n.rsplit_once('.').map(|(b, e)| (b.to_owned(), e.to_lowercase()));
    let mut bases: Vec<(&String, String)> = (nombres.iter())
        .filter_map(|n| partes(n).filter(|(_, e)| e == "shp").map(|(b, _)| (n, b)))
        .collect();
    bases.sort();
    for (_, base) in bases {
        let mut a = Archivos::default();
        for n in &nombres {
            let Some((b, e)) = partes(n) else { continue };
            if b != base || !["shp", "dbf", "prj", "cpg"].contains(&e.as_str()) {
                continue;
            }
            let mut datos = Vec::new();
            let f = z.by_name(n).map_err(malo)?;
            f.take(queda)
                .read_to_end(&mut datos)
                .map_err(|e| format!("No pude leer {n}: {e}"))?;
            queda -= datos.len() as u64;
            if queda == 0 {
                return Err("El ZIP es demasiado grande.".to_owned());
            }
            match e.as_str() {
                "shp" => a.shp = datos,
                "dbf" => a.dbf = Some(datos),
                "prj" => a.prj = Some(datos),
                _ => a.cpg = Some(datos),
            }
        }
        let nombre = base.rsplit(['/', '\\']).next().unwrap_or(&base).to_owned();
        v.push((nombre, a));
    }
    if v.is_empty() {
        return Err("El ZIP no trae ningún SHP.".to_owned());
    }
    v.iter().map(|(n, a)| leer(n, a)).collect()
}

/// Los archivos de una capa, tal como vinieron, en un ZIP.
pub fn empaquetar(nombre: &str, a: &Archivos) -> Result<Vec<u8>, String> {
    let datos = [
        ("shp", Some(&a.shp)),
        ("dbf", a.dbf.as_ref()),
        ("prj", a.prj.as_ref()),
        ("cpg", a.cpg.as_ref()),
    ];
    zip((datos.into_iter()).filter_map(|(e, d)| Some((format!("{nombre}.{e}"), d?.as_slice()))))
}

fn zip<'a>(archivos: impl Iterator<Item = (String, &'a [u8])>) -> Result<Vec<u8>, String> {
    let malo = |e: &dyn std::fmt::Display| format!("No pude armar el ZIP: {e}");
    let mut z = ZipWriter::new(Cursor::new(Vec::new()));
    for (nombre, datos) in archivos {
        z.start_file(nombre, SimpleFileOptions::default())
            .map_err(|e| malo(&e))?;
        z.write_all(datos).map_err(|e| malo(&e))?;
    }
    Ok(z.finish().map_err(|e| malo(&e))?.into_inner())
}

/// Cabecera de `.shp` y de `.shx`. El largo va en bytes.
fn cabecera(largo: usize, tipo: u32, caja: [[f64; 2]; 3]) -> Result<Vec<u8>, String> {
    let mut s = Vec::with_capacity(largo);
    s.extend(9994_u32.to_be_bytes());
    s.extend([0; 20]);
    s.extend(palabras(largo)?);
    s.extend(1000_u32.to_le_bytes());
    s.extend(tipo.to_le_bytes());
    let [x, y, z] = caja;
    for v in [x[0], y[0], x[1], y[1], z[0], z[1], 0.0, 0.0] {
        s.extend(v.to_le_bytes());
    }
    Ok(s)
}

fn palabras(bytes: usize) -> Result<[u8; 4], String> {
    // El límite del formato es de 2 GB.
    let n = i32::try_from(bytes / 2).map_err(|_| "La capa es demasiado grande para un SHP.".to_owned())?;
    Ok(n.to_be_bytes())
}

fn caja<'a>(v: impl Iterator<Item = &'a Lugar>) -> [[f64; 2]; 3] {
    let mut c = [[f64::MAX, f64::MIN]; 3];
    for p in v {
        for (c, v) in c.iter_mut().zip(p) {
            *c = [c[0].min(*v), c[1].max(*v)];
        }
    }
    if c[0][0] > c[0][1] { [[0.0; 2]; 3] } else { c }
}

#[allow(clippy::cast_possible_truncation)] // `palabras` ya rechazó lo que no entra
fn registro(g: &Geometria, tipo: u32) -> Vec<u8> {
    let con_cota = tipo > 10;
    let mut s = Vec::new();
    let anillos;
    let partes: Vec<&[Lugar]> = match g {
        Geometria::Nada => return 0_u32.to_le_bytes().to_vec(),
        Geometria::Puntos(v) => {
            let Some(p) = v.first() else {
                return 0_u32.to_le_bytes().to_vec();
            };
            s.extend(tipo.to_le_bytes());
            s.extend(p[..2].iter().flat_map(|v| v.to_le_bytes()));
            if con_cota {
                s.extend(p[2].to_le_bytes());
                // Sin medida: así se escribe que no hay.
                s.extend((-1.0e39_f64).to_le_bytes());
            }
            return s;
        }
        Geometria::Lineas(v) => v.iter().map(Vec::as_slice).collect(),
        Geometria::Poligonos(v) => {
            anillos = (v.iter())
                .flat_map(|p| {
                    let huecos = p.huecos.iter().map(|h| anillo(h, true));
                    std::iter::once(anillo(&p.borde, false)).chain(huecos)
                })
                .collect::<Vec<_>>();
            anillos.iter().map(Vec::as_slice).collect()
        }
    };
    let puntos = || partes.iter().copied().flatten();
    let [x, y, z] = caja(puntos());
    s.extend(tipo.to_le_bytes());
    for v in [x[0], y[0], x[1], y[1]] {
        s.extend(v.to_le_bytes());
    }
    s.extend((partes.len() as u32).to_le_bytes());
    s.extend((puntos().count() as u32).to_le_bytes());
    let mut desde = 0;
    for p in &partes {
        s.extend((desde as u32).to_le_bytes());
        desde += p.len();
    }
    s.extend(puntos().flat_map(|p| p[..2].iter().flat_map(|v| v.to_le_bytes())));
    if con_cota {
        s.extend(z.iter().flat_map(|v| v.to_le_bytes()));
        s.extend(puntos().flat_map(|p| p[2].to_le_bytes()));
    }
    s
}

fn escribir_tabla(c: &Capa) -> Result<Vec<u8>, String> {
    // Sin campos no es una tabla: va el número de cada dibujo.
    let campos: Vec<String> = if c.campos.is_empty() {
        vec!["id".to_owned()]
    } else {
        c.campos.clone()
    };
    let filas: Vec<Vec<Valor>> = if c.campos.is_empty() {
        (1..=c.rasgos.len()).map(|i| vec![Valor::Numero(i as f64)]).collect()
    } else {
        c.rasgos.iter().map(|r| r.valores.clone()).collect()
    };
    // Ancho y decimales de cada campo. Los números van sin redondear más que al décimo de milímetro.
    let columnas: Vec<(bool, u8, u8)> = (0..campos.len())
        .map(|i| {
            let es_numero = filas.iter().all(|f| !matches!(f[i], Valor::Texto(_)))
                && filas.iter().any(|f| matches!(f[i], Valor::Numero(_)));
            if es_numero {
                let entero = filas.iter().all(|f| f[i].numero().is_none_or(|v| v.fract() == 0.0));
                (true, 19, if entero { 0 } else { 4 })
            } else {
                let ancho = filas.iter().map(|f| f[i].texto().len()).max().unwrap_or(0);
                #[allow(clippy::cast_possible_truncation)] // hasta 254
                (false, ancho.clamp(1, 254) as u8, 0)
            }
        })
        .collect();
    let largo = 1 + columnas.iter().map(|c| usize::from(c.1)).sum::<usize>();
    let mucho = |_| "La tabla de la capa es demasiado grande para un SHP.".to_owned();
    let mut s = vec![0x03];
    // Siempre la misma fecha: el mismo proyecto da el mismo archivo.
    s.extend([100, 1, 1]);
    s.extend(u32::try_from(filas.len()).map_err(mucho)?.to_le_bytes());
    s.extend(u16::try_from(33 + 32 * campos.len()).map_err(mucho)?.to_le_bytes());
    s.extend(u16::try_from(largo).map_err(mucho)?.to_le_bytes());
    s.extend([0; 20]);
    for (nombre, (es_numero, ancho, decimales)) in campos.iter().zip(&columnas) {
        let mut n = [0; 11];
        for (a, b) in n.iter_mut().take(10).zip(nombre.bytes()) {
            *a = b;
        }
        s.extend(n);
        s.push(if *es_numero { b'N' } else { b'C' });
        s.extend([0; 4]);
        s.extend([*ancho, *decimales]);
        s.extend([0; 14]);
    }
    s.push(0x0D);
    for f in &filas {
        s.push(b' ');
        for (v, (es_numero, ancho, decimales)) in f.iter().zip(&columnas) {
            let (ancho, decimales) = (usize::from(*ancho), usize::from(*decimales));
            let celda = match (es_numero, v.numero()) {
                (true, Some(v)) => format!("{v:>ancho$.decimales$}"),
                (true, None) => String::new(),
                _ => {
                    let mut t = v.texto();
                    while t.len() > ancho {
                        t.pop();
                    }
                    t
                }
            };
            if celda.len() > ancho {
                return Err(format!("El número {celda} no entra en la tabla de un SHP."));
            }
            s.extend(celda.bytes());
            s.extend(std::iter::repeat_n(b' ', ancho - celda.len()));
        }
    }
    s.push(0x1A);
    Ok(s)
}

/// Los archivos de una capa, con su extensión. Todos sus dibujos tienen que ser de la misma clase.
pub fn escribir(c: &Capa) -> Result<Vec<(&'static str, Vec<u8>)>, String> {
    let clase = |g: &Geometria| match g {
        Geometria::Nada => 0,
        Geometria::Puntos(_) => 1,
        Geometria::Lineas(_) => 3,
        Geometria::Poligonos(_) => 5,
    };
    let base = c.rasgos.iter().map(|r| clase(&r.geometria)).max().unwrap_or(0);
    let igual = |g: &Geometria| match g {
        Geometria::Nada => true,
        Geometria::Puntos(v) => base == 1 && v.len() == 1,
        g => clase(g) == base,
    };
    if !c.rasgos.iter().all(|r| igual(&r.geometria)) {
        return Err(format!("La capa «{}» mezcla dibujos de distinta clase.", c.nombre));
    }
    let tipo = if base > 0 && c.con_cota { base + 10 } else { base };
    let registros: Vec<Vec<u8>> = c.rasgos.iter().map(|r| registro(&r.geometria, tipo)).collect();
    let largo = 100 + registros.iter().map(|r| r.len() + 8).sum::<usize>();
    let mut todos = c.rasgos.clone();
    let mut caja = caja(todos.iter_mut().flat_map(|r| r.geometria.lugares()).map(|p| &*p));
    if !c.con_cota {
        caja[2] = [0.0; 2];
    }
    let mut shp = cabecera(largo, tipo, caja)?;
    let mut shx = cabecera(100 + 8 * registros.len(), tipo, caja)?;
    for (i, r) in registros.iter().enumerate() {
        shx.extend(palabras(shp.len())?);
        shx.extend(palabras(r.len())?);
        shp.extend(palabras(2 * (i + 1))?);
        shp.extend(palabras(r.len())?);
        shp.extend(r);
    }
    let mut v = vec![
        ("shp", shp),
        ("shx", shx),
        ("dbf", escribir_tabla(c)?),
        ("cpg", b"UTF-8".to_vec()),
    ];
    if let Some(p) = prj::escribir(&c.sistema) {
        v.push(("prj", p.into_bytes()));
    }
    Ok(v)
}

/// Todas las capas en un ZIP, que es como se pasan: cada una son cinco archivos.
pub fn escribir_zip(capas: &[Capa]) -> Result<Vec<u8>, String> {
    let mut v = Vec::new();
    for c in capas {
        v.extend((escribir(c)?.into_iter()).map(|(extension, datos)| (format!("{}.{extension}", c.nombre), datos)));
    }
    zip(v.iter().map(|(n, d)| (n.clone(), d.as_slice())))
}

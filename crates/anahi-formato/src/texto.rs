// SPDX-License-Identifier: GPL-3.0-or-later
//! CSV y TXT de cualquier equipo: detecta cómo está escrito y lo lee.
//!
//! La detección propone; la persona puede cambiar cada parte del [`Ajuste`] y guardarlo.

use crate::{Lectura, PuntoLeido};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Separador {
    Coma,
    PuntoYComa,
    Tabulacion,
    Espacios,
}

impl Separador {
    pub const TODOS: [Self; 4] = [Self::Coma, Self::PuntoYComa, Self::Tabulacion, Self::Espacios];

    pub fn nombre(self) -> &'static str {
        match self {
            Self::Coma => "Coma",
            Self::PuntoYComa => "Punto y coma",
            Self::Tabulacion => "Tabulación",
            Self::Espacios => "Espacios",
        }
    }

    /// Nombre estable para los archivos; no cambia con el idioma de la interfaz.
    pub fn clave(self) -> &'static str {
        match self {
            Self::Coma => "coma",
            Self::PuntoYComa => "punto_y_coma",
            Self::Tabulacion => "tabulacion",
            Self::Espacios => "espacios",
        }
    }

    pub fn de_clave(s: &str) -> Option<Self> {
        Self::TODOS.into_iter().find(|x| x.clave() == s)
    }
}

/// Qué contiene una columna.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rol {
    Ignorar,
    Punto,
    Norte,
    Este,
    Cota,
    Codigo,
}

impl Rol {
    pub const TODOS: [Self; 6] = [
        Self::Ignorar,
        Self::Punto,
        Self::Norte,
        Self::Este,
        Self::Cota,
        Self::Codigo,
    ];

    pub fn nombre(self) -> &'static str {
        match self {
            Self::Ignorar => "No usar",
            Self::Punto => "Punto",
            Self::Norte => "Norte",
            Self::Este => "Este",
            Self::Cota => "Cota",
            Self::Codigo => "Código",
        }
    }

    fn letra(self) -> char {
        match self {
            Self::Ignorar => '-',
            Self::Punto => 'P',
            Self::Norte => 'N',
            Self::Este => 'E',
            Self::Cota => 'Z',
            Self::Codigo => 'D',
        }
    }
}

/// Unidad de las coordenadas y las cotas de un archivo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Longitud {
    #[default]
    Metros,
    Pies,
    /// El pie de agrimensura de Estados Unidos. En una coordenada de 7.000 km difiere 14 m del otro.
    PiesUs,
}

impl Longitud {
    pub const TODAS: [Self; 3] = [Self::Metros, Self::Pies, Self::PiesUs];

    pub fn metros(self) -> f64 {
        match self {
            Self::Metros => 1.0,
            Self::Pies => 0.3048,
            Self::PiesUs => 1200.0 / 3937.0,
        }
    }

    pub fn nombre(self) -> &'static str {
        match self {
            Self::Metros => "Metros",
            Self::Pies => "Pies",
            Self::PiesUs => "Pies de EE. UU.",
        }
    }

    pub(crate) fn clave(self) -> &'static str {
        match self {
            Self::Metros => "m",
            Self::Pies => "ft",
            Self::PiesUs => "us-ft",
        }
    }

    pub(crate) fn de_clave(s: &str) -> Option<Self> {
        Self::TODAS.into_iter().find(|u| u.clave() == s)
    }
}

/// Cómo está escrito el archivo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ajuste {
    pub separador: Separador,
    /// `true` si el decimal es la coma.
    pub decimal_coma: bool,
    /// Líneas del comienzo que no son datos.
    pub encabezado: usize,
    pub columnas: Vec<Rol>,
    pub unidad: Longitud,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deteccion {
    pub ajuste: Ajuste,
    /// `false` si nada en el archivo dice cuál columna es Norte y cuál Este.
    pub orden_seguro: bool,
}

/// Parte una línea. Las comillas protegen al separador y `""` es una comilla.
pub fn partir(linea: &str, s: Separador) -> Vec<String> {
    let mut celdas = vec![String::new()];
    let mut comillas = false;
    let mut letras = linea.trim_end_matches(['\r', '\n']).chars().peekable();
    if s == Separador::Espacios {
        while letras.next_if(|c| c.is_whitespace()).is_some() {}
    }
    while let Some(c) = letras.next() {
        let corta = !comillas
            && match s {
                Separador::Coma => c == ',',
                Separador::PuntoYComa => c == ';',
                Separador::Tabulacion => c == '\t',
                Separador::Espacios => c.is_whitespace(),
            };
        if corta {
            if s == Separador::Espacios {
                while letras.next_if(|c| c.is_whitespace()).is_some() {}
                if letras.peek().is_none() {
                    break;
                }
            }
            celdas.push(String::new());
        } else if c == '"' {
            if comillas && letras.next_if_eq(&'"').is_some() {
                if let Some(u) = celdas.last_mut() {
                    u.push('"');
                }
            } else {
                comillas = !comillas;
            }
        } else if let Some(u) = celdas.last_mut() {
            u.push(c);
        }
    }
    for c in &mut celdas {
        *c = c.trim().to_owned();
    }
    celdas
}

/// Lee un número. Acepta miles agrupados solo cuando no hay duda.
///
/// `435.102` con coma decimal puede ser 435,102 o 435102: se rechaza en vez de elegir.
pub fn numero(s: &str, decimal_coma: bool) -> Option<f64> {
    let (decimal, miles) = if decimal_coma { (',', '.') } else { ('.', ',') };
    let sin_signo = s.strip_prefix(['+', '-']).unwrap_or(s);
    let (entera, fraccion) = match sin_signo.split_once(decimal) {
        Some((e, f)) => (e, Some(f)),
        None => (sin_signo, None),
    };
    let digitos = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
    if !fraccion.is_none_or(digitos) || (entera.is_empty() && fraccion.is_none_or(str::is_empty)) {
        return None;
    }
    let grupos: Vec<&str> = entera.split(miles).collect();
    if !grupos.iter().all(|g| digitos(g)) {
        return None;
    }
    if grupos.len() > 1 {
        let bien = (1..=3).contains(&grupos[0].len()) && grupos[1..].iter().all(|g| g.len() == 3);
        if !bien || (grupos.len() == 2 && fraccion.is_none()) {
            return None;
        }
    }
    let limpio = format!("{}.{}", grupos.concat(), fraccion.unwrap_or("0"));
    let v: f64 = format!("0{limpio}0").parse().ok()?;
    Some(if s.starts_with('-') { -v } else { v })
}

/// Vota si el decimal es la coma: un signo que aparece una sola vez en la celda es decimal,
/// y uno repetido separa miles.
fn decide_coma(filas: &[Vec<String>]) -> bool {
    let mut votos = 0_i64;
    for c in filas.iter().flatten() {
        if !c.bytes().any(|b| b.is_ascii_digit()) || !c.bytes().all(|b| b.is_ascii_digit() || b"+-.,".contains(&b)) {
            continue;
        }
        let (puntos, comas) = (c.matches('.').count(), c.matches(',').count());
        votos += match (puntos, comas) {
            (0, 0) => 0,
            (0, 1) => 1,
            (1, 0) => -1,
            (0, _) => -1,
            (_, 0) => 1,
            _ => {
                if c.rfind(',') > c.rfind('.') {
                    1
                } else {
                    -1
                }
            }
        };
    }
    votos > 0
}

fn numericas(f: &[String], coma: bool) -> usize {
    f.iter().filter(|c| numero(c, coma).is_some()).count()
}

/// Letra o palabra de encabezado, sin tildes, unidades ni signos.
fn rol_por_nombre(s: &str) -> Option<Rol> {
    let base = s.split(['(', '[']).next().unwrap_or("").to_lowercase();
    let base: String = base
        .chars()
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' => 'u',
            c => c,
        })
        .filter(|c| c.is_alphanumeric())
        .collect();
    Some(match base.as_str() {
        "p" | "pt" | "pto" | "punto" | "puntos" | "point" | "pointid" | "ptid" | "id" | "name" | "nombre" | "num"
        | "numero" | "number" | "no" | "nº" | "nro" | "pointnumber" | "pointname" | "estacion" => Rol::Punto,
        "n" | "norte" | "north" | "northing" | "y" | "coordy" | "nortey" => Rol::Norte,
        "e" | "este" | "east" | "easting" | "x" | "coordx" | "estex" => Rol::Este,
        "z" | "cota" | "elev" | "elevacion" | "elevation" | "height" | "h" | "altura" | "alt" | "altitud" | "nivel"
        | "coordz" | "cotaz" => Rol::Cota,
        "d" | "desc" | "descripcion" | "description" | "descriptor" | "code" | "codigo" | "cod" | "obs"
        | "observacion" | "rawdescription" => Rol::Codigo,
        _ => return None,
    })
}

fn por_encabezado(celdas: &[String]) -> Option<Vec<Rol>> {
    let mut r: Vec<Option<Rol>> = celdas.iter().map(|c| rol_por_nombre(c)).collect();
    // «N, Norte, Este…» o «N, X, Y…»: ahí la N es el número de punto.
    let nortes: Vec<usize> = (0..r.len()).filter(|i| r[*i] == Some(Rol::Norte)).collect();
    if nortes.len() == 2
        && let Some(i) = nortes
            .iter()
            .find(|i| celdas[**i].to_lowercase().starts_with('n') && celdas[**i].len() <= 2)
        && !r.contains(&Some(Rol::Punto))
    {
        r[*i] = Some(Rol::Punto);
    }
    let mut vistos = Vec::new();
    let roles: Vec<Rol> = r
        .into_iter()
        .map(|r| match r {
            Some(r) if !vistos.contains(&r) => {
                vistos.push(r);
                r
            }
            _ => Rol::Ignorar,
        })
        .collect();
    [Rol::Norte, Rol::Este, Rol::Cota]
        .iter()
        .all(|r| roles.contains(r))
        .then_some(roles)
}

/// Asigna columnas por sus valores. El segundo dato dice si Norte y Este son seguros.
fn por_valores(filas: &[Vec<String>], ancho: usize, coma: bool) -> (Vec<Rol>, bool) {
    // Mediana de cada columna, si casi todas sus celdas son números.
    let mediana: Vec<Option<f64>> = (0..ancho)
        .map(|k| {
            let mut v: Vec<f64> = filas.iter().filter_map(|f| numero(f.get(k)?, coma)).collect();
            v.sort_by(f64::total_cmp);
            (v.len() * 10 >= filas.len() * 8)
                .then(|| v.get(v.len() / 2).copied())
                .flatten()
        })
        .collect();
    let numeros: Vec<usize> = (0..ancho).filter(|k| mediana[*k].is_some()).collect();
    let en = |a: f64, b: f64| {
        numeros
            .iter()
            .copied()
            .find(|k| mediana[*k].is_some_and(|v| (a..b).contains(&v)))
    };
    // En UTM sur el Norte tiene siete cifras y el Este, seis: no se confunden.
    let utm = en(1.0e6, 1.0e7)
        .zip(en(1.0e5, 1.0e6))
        .filter(|(n, e)| n.abs_diff(*e) == 1);
    let (norte, este) = match utm {
        Some(par) => par,
        None => {
            // Con cuatro números, el primero es el punto; con tres, si no hay nombre, no lo hay.
            let i = usize::from(numeros.len() >= 4);
            match (numeros.get(i), numeros.get(i + 1)) {
                (Some(n), Some(e)) => (*n, *e),
                _ => return (vec![Rol::Ignorar; ancho], false),
            }
        }
    };
    let mut roles = vec![Rol::Ignorar; ancho];
    roles[norte] = Rol::Norte;
    roles[este] = Rol::Este;
    let primera = norte.min(este);
    if primera > 0 {
        roles[primera - 1] = Rol::Punto;
    }
    if let Some(z) = numeros.iter().copied().find(|k| *k > norte.max(este)) {
        roles[z] = Rol::Cota;
        if z + 1 < ancho {
            roles[z + 1] = Rol::Codigo;
        }
    }
    (roles, utm.is_some())
}

/// Propone cómo leer el archivo mirando sus primeras líneas.
pub fn detectar(texto: &str) -> Deteccion {
    const MUESTRA: usize = 300;
    let lineas: Vec<&str> = texto.lines().take(MUESTRA).collect();
    let mut mejor: Option<(usize, usize, Separador, bool)> = None;
    for s in Separador::TODOS {
        let filas: Vec<Vec<String>> = lineas.iter().map(|l| partir(l, s)).collect();
        let coma = decide_coma(&filas);
        let buenas = filas.iter().filter(|f| numericas(f, coma) >= 3).count();
        // A igualdad gana el que parte en menos números: «1, 2, 3» también se parte por espacios.
        let celdas = filas.iter().map(Vec::len).sum();
        if buenas > 0 && mejor.is_none_or(|(b, c, _, _)| buenas > b || (buenas == b && celdas > c)) {
            mejor = Some((buenas, celdas, s, coma));
        }
    }
    let (_, _, separador, decimal_coma) = mejor.unwrap_or((0, 0, Separador::Coma, false));
    let filas: Vec<Vec<String>> = lineas.iter().map(|l| partir(l, separador)).collect();
    let encabezado = filas
        .iter()
        .position(|f| numericas(f, decimal_coma) >= 3)
        .unwrap_or(filas.len());
    let datos: Vec<Vec<String>> = filas[encabezado..]
        .iter()
        .filter(|f| numericas(f, decimal_coma) >= 3)
        .cloned()
        .collect();
    let ancho = datos.iter().map(Vec::len).max().unwrap_or(0);
    let con_nombre = filas[..encabezado].iter().rev().find_map(|f| por_encabezado(f));
    let (mut columnas, orden_seguro) = match con_nombre {
        Some(r) => (r, true),
        None => por_valores(&datos, ancho, decimal_coma),
    };
    columnas.resize(ancho.max(columnas.len()), Rol::Ignorar);
    Deteccion {
        ajuste: Ajuste {
            separador,
            decimal_coma,
            encabezado,
            columnas,
            unidad: Longitud::Metros,
        },
        orden_seguro,
    }
}

/// Lee todos los puntos. Falla solo si falta asignar una coordenada.
pub fn leer(texto: &str, a: &Ajuste) -> Result<Lectura, String> {
    let columna = |r: Rol| a.columnas.iter().position(|c| *c == r);
    let falta = |r: Rol| format!("Falta indicar qué columna es {}.", r.nombre());
    let norte = columna(Rol::Norte).ok_or_else(|| falta(Rol::Norte))?;
    let este = columna(Rol::Este).ok_or_else(|| falta(Rol::Este))?;
    let cota = columna(Rol::Cota).ok_or_else(|| falta(Rol::Cota))?;
    let (nombre, codigo) = (columna(Rol::Punto), columna(Rol::Codigo));
    let mut salida = Lectura::default();
    for (i, linea) in texto.lines().enumerate().skip(a.encabezado) {
        if linea.trim().is_empty() {
            continue;
        }
        let celdas = partir(linea, a.separador);
        let celda = |k: Option<usize>| k.and_then(|k| celdas.get(k)).cloned().unwrap_or_default();
        let coordenada = |k: usize, r: Rol| {
            let s = celda(Some(k));
            if s.is_empty() {
                return Err(format!("Sin {}", r.nombre().to_lowercase()));
            }
            numero(&s, a.decimal_coma)
                .map(|v| v * a.unidad.metros())
                .ok_or_else(|| format!("{} ilegible: «{s}»", r.nombre()))
        };
        let leido = coordenada(norte, Rol::Norte)
            .and_then(|n| Ok((n, coordenada(este, Rol::Este)?, coordenada(cota, Rol::Cota)?)));
        match leido {
            Ok((n, e, z)) => {
                let propio = celda(nombre);
                salida.puntos.push(PuntoLeido {
                    linea: i + 1,
                    nombre: if propio.is_empty() {
                        (salida.puntos.len() + 1).to_string()
                    } else {
                        propio
                    },
                    norte: n,
                    este: e,
                    cota: z,
                    codigo: celda(codigo),
                });
            }
            Err(e) => salida.errores.push((i + 1, e)),
        }
    }
    Ok(salida)
}

/// Columnas en letras: P punto, N norte, E este, Z cota, D código y `-` sin usar.
pub fn columnas_a_letras(c: &[Rol]) -> String {
    c.iter().map(|r| r.letra()).collect()
}

pub fn columnas_de_letras(s: &str) -> Option<Vec<Rol>> {
    s.chars()
        .map(|c| Rol::TODOS.into_iter().find(|r| r.letra() == c))
        .collect()
}

/// Ajuste guardado con nombre, uno por línea: `nombre<TAB>coma<TAB>punto<TAB>1<TAB>PNEZD`. Si no está
/// en metros, sigue la unidad.
pub fn perfil_a_linea(nombre: &str, a: &Ajuste) -> String {
    let d = if a.decimal_coma { "coma" } else { "punto" };
    let nombre = nombre.replace(['\t', '\n', '\r'], " ");
    let (s, c) = (a.separador.clave(), columnas_a_letras(&a.columnas));
    let u = match a.unidad {
        Longitud::Metros => String::new(),
        u => format!("\t{}", u.clave()),
    };
    format!("{}\t{s}\t{d}\t{}\t{c}{u}", nombre.trim(), a.encabezado)
}

pub fn perfil_de_linea(l: &str) -> Option<(String, Ajuste)> {
    let (nombre, s, d, e, c, u) = match l.trim_end().split('\t').collect::<Vec<_>>()[..] {
        [nombre, s, d, e, c] => (nombre, s, d, e, c, "m"),
        [nombre, s, d, e, c, u] => (nombre, s, d, e, c, u),
        _ => return None,
    };
    let ajuste = Ajuste {
        separador: Separador::de_clave(s)?,
        decimal_coma: match d {
            "coma" => true,
            "punto" => false,
            _ => return None,
        },
        encabezado: e.parse().ok()?,
        columnas: columnas_de_letras(c)?,
        unidad: Longitud::de_clave(u)?,
    };
    Some((nombre.to_owned(), ajuste))
}

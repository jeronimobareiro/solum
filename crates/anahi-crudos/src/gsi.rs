// SPDX-License-Identifier: GPL-3.0-or-later
//! GSI de Leica, con palabras de 8 y de 16 caracteres.
//!
//! Fuente: Leica Geosystems, *GSI Online for Leica TPS and DNA* (estructura de bloque, índices y unidades),
//! y las secuencias habituales de estación y medición descritas en la documentación de Total Open Station.
//!
//! Cada línea es un bloque de palabras de ancho fijo: índice (1-2), información (3-6), signo (7) y dato.
//! La posición 6 da la unidad. El formato no dice qué campos graba cada equipo ni si el círculo estaba
//! orientado; donde hay que suponer algo, queda un aviso.

use crate::{Coordenadas, Distancia, Estacion, Formato, Levantamiento, Origen, PuntoConocido, Visual, sin_relleno};

struct Palabra {
    indice: u8,
    unidad: char,
    negativo: bool,
    dato: String,
}

/// Separa el bloque. El asterisco inicial marca datos de 16 caracteres.
fn palabras(linea: &str) -> Result<Vec<Palabra>, String> {
    let (cuerpo, ancho) = match linea.trim_start().strip_prefix('*') {
        Some(resto) => (resto, 23),
        None => (linea.trim_start(), 15),
    };
    let letras: Vec<char> = cuerpo.trim_end().chars().collect();
    let mut salida = Vec::new();
    for (n, trozo) in letras.chunks(ancho + 1).enumerate() {
        let orden = n + 1;
        let indice = match trozo {
            [a, b, ..] => a
                .to_digit(10)
                .zip(b.to_digit(10))
                .and_then(|(a, b)| u8::try_from(a * 10 + b).ok()),
            _ => None,
        };
        let indice = indice.ok_or_else(|| format!("La palabra {orden} no empieza con un índice GSI"))?;
        let negativo = match trozo.get(6) {
            Some('+') => false,
            Some('-') => true,
            _ => {
                return Err(format!(
                    "La palabra {orden} (índice {indice}) no tiene signo en su lugar"
                ));
            }
        };
        if trozo.len() < ancho {
            return Err(format!("La palabra {orden} (índice {indice}) está cortada"));
        }
        if trozo.get(ancho).is_some_and(|c| *c != ' ') {
            return Err(format!(
                "La palabra {orden} (índice {indice}) es más larga de lo que admite el formato"
            ));
        }
        salida.push(Palabra {
            indice,
            unidad: trozo[5],
            negativo,
            dato: trozo[7..ancho].iter().collect(),
        });
    }
    Ok(salida)
}

/// Si una línea es un bloque GSI bien formado.
pub fn es_gsi(linea: &str) -> bool {
    palabras(linea).is_ok_and(|p| p.first().is_some_and(|p| matches!(p.indice, 11 | 41)))
}

impl Palabra {
    fn entero(&self) -> Result<f64, String> {
        let dato = self.dato.trim();
        if dato.is_empty() || !dato.chars().all(|c| c.is_ascii_digit()) {
            return Err(format!("«{dato}» no es un número en la palabra {}", self.indice));
        }
        let valor: f64 = dato.parse().map_err(|_| format!("«{dato}» no es un número"))?;
        Ok(if self.negativo { -valor } else { valor })
    }

    fn metros(&self) -> Result<f64, String> {
        let divisor = match self.unidad {
            '0' => 1e3,
            '6' => 1e4,
            '8' => 1e5,
            '1' | '7' => {
                return Err(format!(
                    "La palabra {} está en pies y Solum trabaja en metros",
                    self.indice
                ));
            }
            u => {
                return Err(format!(
                    "La palabra {} tiene una unidad de longitud desconocida: «{u}»",
                    self.indice
                ));
            }
        };
        Ok(self.entero()? / divisor)
    }

    fn grados(&self) -> Result<f64, String> {
        let v = self.entero()?;
        match self.unidad {
            '2' => Ok(v / 1e5 * 0.9),
            '3' => Ok(v / 1e5),
            // Grados, minutos, segundos y décima de segundo: GGGMMSSs.
            '4' => {
                let a = v.abs();
                let (grados, minutos, segundos) = ((a / 1e5).floor(), (a / 1e3).floor() % 100.0, a % 1e3 / 10.0);
                if minutos >= 60.0 || segundos >= 60.0 {
                    return Err(format!("«{}» no es un ángulo en grados, minutos y segundos", self.dato));
                }
                Ok((grados + minutos / 60.0 + segundos / 3600.0) * v.signum())
            }
            '5' => Ok(v / 1e4 * 360.0 / 6400.0),
            u => Err(format!(
                "La palabra {} tiene una unidad de ángulo desconocida: «{u}»",
                self.indice
            )),
        }
    }

    fn texto(&self) -> String {
        sin_relleno(&self.dato)
    }
}

/// Datos de una línea, todavía sin decidir si es estación, visual o punto.
#[derive(Default)]
struct Bloque {
    punto: Option<String>,
    estacion_nombre: Option<String>,
    circulo: Option<f64>,
    cenital: Option<f64>,
    inclinada: Option<f64>,
    horizontal: Option<f64>,
    /// Este, norte y cota del punto y de la estación.
    objetivo: [Option<f64>; 3],
    estacion: [Option<f64>; 3],
    altura_prisma: Option<f64>,
    altura_instrumento: Option<f64>,
    orientacion: bool,
    codigo: Option<String>,
}

fn bloque(palabras: &[Palabra]) -> Result<Bloque, String> {
    let mut b = Bloque::default();
    for p in palabras {
        match p.indice {
            11 => b.punto = Some(p.texto()),
            16 => b.estacion_nombre = Some(p.texto()),
            21 => b.circulo = Some(p.grados()?),
            22 => b.cenital = Some(p.grados()?),
            25 => b.orientacion = true,
            31 => b.inclinada = Some(p.metros()?),
            32 => b.horizontal = Some(p.metros()?),
            41 | 71 => b.codigo = Some(p.texto()),
            i @ 81..=83 => b.objetivo[usize::from(i - 81)] = Some(p.metros()?),
            i @ 84..=86 => b.estacion[usize::from(i - 84)] = Some(p.metros()?),
            87 => b.altura_prisma = Some(p.metros()?),
            88 => b.altura_instrumento = Some(p.metros()?),
            // Fecha, número de serie, atmósfera, observaciones y desnivel, que ya sale de los ángulos.
            _ => {}
        }
    }
    Ok(b)
}

fn coordenadas([este, norte, cota]: [Option<f64>; 3]) -> Option<Coordenadas> {
    Some(Coordenadas {
        norte: norte?,
        este: este?,
        cota,
    })
}

#[derive(Default)]
struct Codigos {
    /// Línea, texto y cuántas visuales había antes.
    vistos: Vec<(usize, String, usize)>,
}

impl Codigos {
    /// Los bloques de código pueden ir antes o después de la medición, según cómo se configuró el equipo.
    /// Lo delatan los extremos del archivo.
    fn repartir(self, l: &mut Levantamiento) {
        let (Some(primero), Some(ultimo)) = (self.vistos.first(), self.vistos.last()) else {
            return;
        };
        let linea = primero.0;
        let mut visuales: Vec<&mut Visual> = l.estaciones.iter_mut().flat_map(|e| &mut e.visuales).collect();
        let (antes, despues) = (primero.2 == 0, ultimo.2 == visuales.len());
        let siguiente = antes && !despues;
        for (_, codigo, previas) in &self.vistos {
            let lugar = if siguiente {
                Some(*previas)
            } else {
                previas.checked_sub(1)
            };
            if let Some(v) = lugar.and_then(|i| visuales.get_mut(i)).filter(|v| v.codigo.is_empty()) {
                v.codigo.clone_from(codigo);
            }
        }
        if antes == despues {
            l.avisos.push((
                linea,
                "No se puede saber si los códigos van antes o después de cada medición: se tomaron después".to_owned(),
            ));
        }
    }
}

pub fn leer(texto: &str) -> Levantamiento {
    let mut l = Levantamiento::nuevo(Formato::Gsi);
    let mut codigos = Codigos::default();
    let mut visuales = 0;
    let mut altura_prisma = None;
    let mut con_orientacion = None;
    for (i, contenido) in texto.lines().enumerate() {
        let linea = i + 1;
        if contenido.trim().is_empty() {
            continue;
        }
        let palabras = match palabras(contenido) {
            Ok(p) => p,
            Err(e) => {
                l.errores.push((linea, e));
                continue;
            }
        };
        let b = match bloque(&palabras) {
            Ok(b) => b,
            Err(e) => {
                l.errores.push((linea, e));
                continue;
            }
        };
        if b.orientacion && con_orientacion.is_none() {
            con_orientacion = Some(linea);
        }
        if palabras.first().is_some_and(|p| p.indice == 41) {
            codigos.vistos.push((linea, b.codigo.unwrap_or_default(), visuales));
            continue;
        }
        if b.altura_prisma.is_some() {
            altura_prisma = b.altura_prisma;
        }
        let mide = b.circulo.is_some() || b.cenital.is_some() || b.inclinada.is_some() || b.horizontal.is_some();
        let ocupada = coordenadas(b.estacion);
        if !mide && (ocupada.is_some() || b.altura_instrumento.is_some()) {
            let nombre = b.estacion_nombre.or(b.punto).unwrap_or_default();
            let mut e = Estacion::nueva(linea, &nombre);
            e.coordenadas = ocupada;
            e.altura_instrumento = b.altura_instrumento;
            l.estaciones.push(e);
            continue;
        }
        let punto = b.punto.unwrap_or_default();
        let equipo = coordenadas(b.objetivo);
        if !mide {
            match equipo {
                Some(c) => l.conocidos.push(PuntoConocido {
                    linea,
                    nombre: punto,
                    coordenadas: c,
                    codigo: b.codigo.unwrap_or_default(),
                    origen: Origen::Equipo,
                }),
                None if b.altura_prisma.is_some() => {}
                None => l
                    .errores
                    .push((linea, "La línea no trae medición ni coordenadas".to_owned())),
            }
            continue;
        }

        // La estación también puede venir repetida en cada medición: cambia cuando cambia algún dato.
        let cambia = l.estaciones.last().is_none_or(|e| {
            b.estacion_nombre.as_ref().is_some_and(|n| *n != e.nombre)
                || ocupada.is_some_and(|c| e.coordenadas != Some(c))
                || b.altura_instrumento.is_some_and(|h| e.altura_instrumento != Some(h))
        });
        if cambia {
            let anterior = l.estaciones.last();
            let mismo_lugar = b.estacion_nombre.is_none() && ocupada.is_none();
            let nombre = match (&b.estacion_nombre, anterior) {
                (Some(n), _) => n.clone(),
                (None, Some(e)) if mismo_lugar => e.nombre.clone(),
                _ => String::new(),
            };
            let mut e = Estacion::nueva(linea, &nombre);
            e.coordenadas = ocupada.or_else(|| anterior.filter(|a| a.nombre == nombre).and_then(|a| a.coordenadas));
            e.altura_instrumento = b.altura_instrumento.or_else(|| {
                anterior
                    .filter(|a| a.nombre == nombre)
                    .and_then(|a| a.altura_instrumento)
            });
            l.estaciones.push(e);
        }
        let mut v = Visual::nueva(linea, &punto);
        v.circulo = b.circulo;
        v.cenital = b.cenital;
        // Un equipo que no llegó a medir graba la distancia en cero. La que graba ya lleva ppm y prisma.
        v.distancia = b
            .inclinada
            .filter(|d| *d > 0.0)
            .map(Distancia::Inclinada)
            .or_else(|| b.horizontal.filter(|d| *d > 0.0).map(Distancia::Horizontal));
        v.altura_prisma = altura_prisma;
        v.codigo = b.codigo.unwrap_or_default();
        v.equipo = equipo;
        if let Some(e) = l.estaciones.last_mut() {
            e.visuales.push(v);
        }
        visuales += 1;
    }
    codigos.repartir(&mut l);
    if let Some(e) = l.estaciones.iter().find(|e| !e.visuales.is_empty()) {
        l.avisos.push((
            e.linea,
            "El GSI no dice cómo se orientó el equipo: se toma el ángulo horizontal como acimut".to_owned(),
        ));
    }
    if let Some(linea) = con_orientacion {
        l.avisos.push((
            linea,
            "El archivo trae una corrección de orientación (palabra 25) que no se aplicó".to_owned(),
        ));
    }
    l
}

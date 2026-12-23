// SPDX-License-Identifier: GPL-3.0-or-later
//! JobXML de Trimble (`.jxl`).
//!
//! Fuentes: *Creating Custom Files and Reports* de Trimble Access y las hojas de estilo que Trimble publica
//! con él, que muestran qué elementos se leen y cómo; no se pudo consultar el esquema XSD. El archivo está
//! siempre en metros y grados. La distancia se guarda sin constante de prisma ni corrección atmosférica:
//! hay que sumarlas (`EDMDistance + PrismConstant + PPM · EDMDistance · 10⁻⁶`) y multiplicar por el
//! `ScaleFactor` de la estación, salvo en las visuales a la referencia.

use std::collections::{HashMap, HashSet};

use quick_xml::Reader;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesStart, Event};

use crate::{
    Coordenadas, Distancia, Estacion, Formato, Levantamiento, Orientacion, Origen, PuntoConocido, Visual, normalizar,
    numero,
};

#[derive(Default)]
struct Nodo {
    nombre: String,
    id: String,
    linea: usize,
    texto: String,
    hijos: Vec<Nodo>,
}

impl Nodo {
    fn hijo(&self, nombre: &str) -> Option<&Nodo> {
        self.hijos.iter().find(|h| h.nombre == nombre)
    }

    fn texto(&self, nombre: &str) -> &str {
        self.hijo(nombre).map_or("", |h| h.texto.trim())
    }

    /// Un elemento vacío es un dato que el equipo no tenía.
    fn valor(&self, nombre: &str) -> Result<Option<f64>, String> {
        numero(self.texto(nombre)).map_err(|e| format!("{nombre}: {e}"))
    }

    fn coordenadas(&self, nombre: &str) -> Result<Option<Coordenadas>, String> {
        let Some(g) = self.hijo(nombre) else {
            return Ok(None);
        };
        g.valor("North")?
            .zip(g.valor("East")?)
            .map(|(norte, este)| (norte, este, g.valor("Elevation")))
            .map(|(norte, este, cota)| cota.map(|cota| Coordenadas { norte, este, cota }))
            .transpose()
    }

    /// Si tiene adentro algún dato que no sea cero.
    fn con_datos(&self) -> bool {
        let t = self.texto.trim();
        (self.hijos.is_empty() && !t.is_empty() && t.parse() != Ok(0.0)) || self.hijos.iter().any(Nodo::con_datos)
    }
}

/// Elementos que corren el punto respecto de lo que se visó.
const DESPLAZAMIENTOS: [&str; 6] = [
    "DistanceOffset",
    "AngleOffset",
    "CircularObject",
    "RemoteObject",
    "DualPrismOffset",
    "ObservationPolarDeltas",
];

fn abrir(e: &BytesStart, linea: usize) -> Nodo {
    let id = e
        .attributes()
        .flatten()
        .find(|a| a.key.local_name().as_ref() == "ID")
        .map(|a| a.value.to_string())
        .unwrap_or_default();
    Nodo {
        nombre: e.local_name().as_ref().to_owned(),
        id,
        linea,
        ..Nodo::default()
    }
}

/// Registros de `FieldBook` y puntos de `Reductions`, en orden. El resto del archivo no se guarda.
fn registros(texto: &str) -> Result<(Vec<Nodo>, Vec<Nodo>), String> {
    let mut xml = Reader::from_str(texto);
    let (mut libreta, mut reducidos) = (Vec::new(), Vec::new());
    let mut ruta: Vec<String> = Vec::new();
    let mut abiertos: Vec<Nodo> = Vec::new();
    let (mut linea, mut contado) = (1, 0);
    loop {
        let evento = xml.read_event().map_err(|e| {
            let hasta = usize::try_from(xml.error_position()).unwrap_or(0).min(texto.len());
            let linea = 1 + texto.as_bytes()[..hasta].iter().filter(|b| **b == b'\n').count();
            format!("El XML está dañado en la línea {linea}: {e}")
        })?;
        let mut cerrado = None;
        match evento {
            Event::Start(e) => {
                let en_seccion = matches!(ruta.as_slice(), [_, s] if s == "FieldBook" || s == "Reductions");
                if en_seccion || !abiertos.is_empty() {
                    abiertos.push(abrir(&e, linea));
                } else {
                    ruta.push(e.local_name().as_ref().to_owned());
                }
            }
            Event::Empty(e) if !abiertos.is_empty() => cerrado = Some(abrir(&e, linea)),
            Event::Text(t) => {
                if let Some(n) = abiertos.last_mut() {
                    n.texto.push_str(&t);
                }
            }
            Event::CData(t) => {
                if let Some(n) = abiertos.last_mut() {
                    n.texto.push_str(&t);
                }
            }
            Event::GeneralRef(r) => {
                if let Some(n) = abiertos.last_mut() {
                    match r.resolve_char_ref() {
                        Ok(Some(c)) => n.texto.push(c),
                        _ => n.texto.push_str(resolve_predefined_entity(&r).unwrap_or_default()),
                    }
                }
            }
            Event::End(_) => match abiertos.pop() {
                Some(n) => cerrado = Some(n),
                None => {
                    ruta.pop();
                }
            },
            Event::Eof => break,
            _ => {}
        }
        if let Some(n) = cerrado {
            match abiertos.last_mut() {
                Some(padre) => padre.hijos.push(n),
                None if ruta.last().is_some_and(|s| s == "FieldBook") => libreta.push(n),
                None => reducidos.push(n),
            }
        }
        let hasta = usize::try_from(xml.buffer_position()).unwrap_or(0).min(texto.len());
        if hasta > contado {
            linea += texto.as_bytes()[contado..hasta].iter().filter(|b| **b == b'\n').count();
            contado = hasta;
        }
    }
    if !ruta.is_empty() || !abiertos.is_empty() {
        return Err("El XML está cortado: le falta el final.".to_owned());
    }
    Ok((libreta, reducidos))
}

fn medido(p: &Nodo) -> Option<&Nodo> {
    p.hijo("Circle").or_else(|| p.hijo("MTA"))
}

/// Libreta indexada por el atributo `ID` de cada registro.
struct Libreta<'a> {
    por_id: HashMap<(&'a str, &'a str), &'a Nodo>,
}

impl<'a> Libreta<'a> {
    fn buscar(&self, tipo: &'a str, id: &'a str) -> Option<&'a Nodo> {
        self.por_id.get(&(tipo, id)).copied()
    }

    fn ppm(&self, estacion: &'a Nodo) -> Result<f64, String> {
        let atmosfera = self.buscar("AtmosphereRecord", estacion.texto("AtmosphereID"));
        Ok(atmosfera.map_or(Ok(None), |a| a.valor("PPM"))?.unwrap_or(0.0))
    }

    fn estacion(&self, registro: &'a Nodo, atras: Option<&'a Nodo>) -> Result<Estacion, String> {
        let mut e = Estacion::nueva(registro.linea, registro.texto("StationName"));
        e.altura_instrumento = registro.valor("TheodoliteHeight")?;
        e.factor_distancia = registro.valor("ScaleFactor")?.filter(|f| *f > 0.0).unwrap_or(1.0);
        if let Some(a) = atras {
            e.orientacion = match a.valor("OrientationCorrection")? {
                Some(c) => Orientacion::Correccion(c),
                None => Orientacion::Referencia {
                    punto: a.texto("BackSight").to_owned(),
                    acimut: None,
                    circulo: circulo_atras(a)?,
                },
            };
        }
        Ok(e)
    }
}

/// Lectura a la referencia, llevada a directa.
fn circulo_atras(atras: &Nodo) -> Result<Option<f64>, String> {
    Ok(match atras.valor("Face1HorizontalCircle")? {
        Some(c) => Some(c),
        None => atras.valor("Face2HorizontalCircle")?.map(|c| normalizar(c - 180.0)),
    })
}

fn visual(
    p: &Nodo,
    circulo: &Nodo,
    libreta: &Libreta,
    estacion: &Nodo,
    atras: Option<&Nodo>,
) -> Result<Visual, String> {
    let mut v = Visual::nueva(p.linea, p.texto("Name"));
    v.codigo = p.texto("Code").to_owned();
    v.circulo = circulo.valor("HorizontalCircle")?;
    v.cenital = circulo.valor("VerticalCircle")?;
    v.inversa = circulo.texto("Face") == "Face2";
    if circulo.nombre == "MTA" {
        // El promedio de vueltas viene medido desde la referencia, no desde el cero del círculo.
        let desde = atras.map_or(Ok(None), circulo_atras)?;
        v.circulo = v.circulo.zip(desde).map(|(a, b)| normalizar(a + b));
    }
    v.distancia = circulo
        .valor("EDMDistance")?
        .filter(|d| *d > 0.0)
        .map(Distancia::Inclinada);
    v.ppm = libreta.ppm(estacion)?;
    let objetivo = libreta.buscar("TargetRecord", p.texto("TargetID"));
    if let Some(t) = objetivo {
        v.altura_prisma = t.valor("TargetHeight")?;
        v.constante_prisma = t.valor("PrismConstant")?.unwrap_or(0.0);
    }
    v.desplazada = DESPLAZAMIENTOS.iter().any(|d| p.hijo(d).is_some_and(Nodo::con_datos));
    v.equipo = p.coordenadas("ComputedGrid")?;
    Ok(v)
}

pub fn leer(texto: &str) -> Result<Levantamiento, String> {
    let (registros, reducidos) = registros(texto)?;
    let mut l = Levantamiento::nuevo(Formato::JobXml);
    let mut libreta = Libreta { por_id: HashMap::new() };
    for r in &registros {
        // Con un ID repetido vale el primero, como en las hojas de estilo de Trimble.
        libreta.por_id.entry((r.nombre.as_str(), r.id.as_str())).or_insert(r);
    }
    let puntos: Vec<&Nodo> = registros
        .iter()
        .filter(|r| r.nombre == "PointRecord" && r.texto("Deleted") != "true")
        .collect();
    let borrados = registros
        .iter()
        .filter(|r| r.nombre == "PointRecord" && r.texto("Deleted") == "true");
    if let Some(primero) = borrados.clone().next() {
        l.avisos.push((
            primero.linea,
            format!("Se dejaron afuera {} puntos borrados en el equipo", borrados.count()),
        ));
    }
    // El promedio de vueltas repite lo que ya está en las visuales sueltas.
    let con_visuales: HashSet<(&str, &str)> = puntos
        .iter()
        .filter(|p| p.hijo("Circle").is_some())
        .map(|p| (p.texto("StationID"), p.texto("Name")))
        .collect();

    let mut lugar: HashMap<(&str, &str), Option<usize>> = HashMap::new();
    let mut nombrados: HashSet<&str> = HashSet::new();
    for p in puntos {
        let Some(circulo) = medido(p) else {
            let ingresado = p.texto("SurveyMethod") == "KeyedIn" || p.texto("Method") == "Coordinates";
            let coordenadas = p
                .coordenadas("Grid")
                .and_then(|g| g.map_or_else(|| p.coordenadas("ComputedGrid"), |g| Ok(Some(g))));
            match coordenadas {
                Ok(Some(c)) => {
                    nombrados.insert(p.texto("Name"));
                    l.conocidos.push(PuntoConocido {
                        linea: p.linea,
                        nombre: p.texto("Name").to_owned(),
                        coordenadas: c,
                        codigo: p.texto("Code").to_owned(),
                        origen: if ingresado { Origen::Ingresado } else { Origen::Equipo },
                    });
                }
                // Los GPS y los puntos por acimut y distancia se resuelven abajo, con los reducidos.
                Ok(None) => {}
                Err(e) => l.errores.push((p.linea, format!("Punto {}: {e}", p.texto("Name")))),
            }
            continue;
        };
        let (id, id_atras) = (p.texto("StationID"), p.texto("BackBearingID"));
        if circulo.nombre == "MTA" && con_visuales.contains(&(id, p.texto("Name"))) {
            continue;
        }
        let Some(registro) = libreta.buscar("StationRecord", id) else {
            l.errores.push((
                p.linea,
                format!(
                    "El punto {} apunta a una estación que no está en el archivo",
                    p.texto("Name")
                ),
            ));
            continue;
        };
        let atras = libreta.buscar("BackBearingRecord", id_atras);
        let indice = *lugar
            .entry((id, id_atras))
            .or_insert_with(|| match libreta.estacion(registro, atras) {
                Ok(e) => {
                    if atras.is_none() {
                        l.avisos.push((
                            e.linea,
                            format!(
                                "La estación {} no tiene referencia: se toma el ángulo horizontal como acimut",
                                e.nombre
                            ),
                        ));
                    }
                    l.estaciones.push(e);
                    Some(l.estaciones.len() - 1)
                }
                Err(e) => {
                    let nombre = registro.texto("StationName");
                    l.errores.push((registro.linea, format!("Estación {nombre}: {e}")));
                    None
                }
            });
        let Some(e) = indice.and_then(|i| l.estaciones.get_mut(i)) else {
            let texto = format!("El punto {} se midió desde una estación ilegible", p.texto("Name"));
            l.errores.push((p.linea, texto));
            continue;
        };
        match visual(p, circulo, &libreta, registro, atras) {
            Ok(mut v) => {
                if p.texto("Classification") == "BackSight" {
                    // El factor de la estación no va en las visuales de atrás: acá se lo compensa.
                    if let Some(Distancia::Inclinada(_)) = v.distancia {
                        v.ppm = ((1.0 + v.ppm * 1e-6) / e.factor_distancia - 1.0) * 1e6;
                        v.constante_prisma /= e.factor_distancia;
                    }
                }
                e.visuales.push(v);
            }
            Err(m) => l.errores.push((p.linea, format!("Punto {}: {m}", p.texto("Name")))),
        }
    }

    for p in reducidos.iter().filter(|p| p.nombre == "Point") {
        let nombre = p.texto("Name");
        match p.coordenadas("Grid") {
            Ok(Some(c)) if !nombrados.contains(nombre) => l.conocidos.push(PuntoConocido {
                linea: p.linea,
                nombre: nombre.to_owned(),
                coordenadas: c,
                codigo: p.texto("Code").to_owned(),
                origen: if p.texto("SurveyMethod") == "KeyedIn" {
                    Origen::Ingresado
                } else {
                    Origen::Equipo
                },
            }),
            Ok(_) => {}
            Err(e) => l.errores.push((p.linea, format!("Punto {nombre}: {e}"))),
        }
    }
    // Un punto sin coordenadas en ningún lado no puede desaparecer callado.
    let conocidos: HashSet<&str> = l.conocidos.iter().map(|c| c.nombre.as_str()).collect();
    let mut perdidos = Vec::new();
    for p in registros
        .iter()
        .filter(|r| r.nombre == "PointRecord" && r.texto("Deleted") != "true" && medido(r).is_none())
    {
        if !conocidos.contains(p.texto("Name")) {
            perdidos.push((p.linea, format!("El punto {} no trae coordenadas", p.texto("Name"))));
        }
    }
    l.errores.extend(perdidos);
    l.errores.sort_by_key(|e| e.0);
    Ok(l)
}

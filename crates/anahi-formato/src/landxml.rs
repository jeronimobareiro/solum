// SPDX-License-Identifier: GPL-3.0-or-later
//! LandXML 1.2: puntos `CgPoint` y superficies TIN, de ida y de vuelta. Los ejes se leen en
//! [`landxml_ejes`](crate::landxml_ejes).
//!
//! Esquema público: <http://www.landxml.org/schema/LandXML-1.2/LandXML-1.2.xsd>. Las coordenadas
//! van siempre en el orden norte, este, cota.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use quick_xml::Reader;
use quick_xml::escape::escape;
use quick_xml::events::{BytesStart, Event};

use crate::texto::Longitud;
use crate::{Lectura, PuntoLeido, Triangulos};

pub(crate) fn atributo(e: &BytesStart, nombre: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.local_name().as_ref() == nombre)
        .map(|a| {
            let crudo = a.value.to_string();
            quick_xml::escape::unescape(&crudo).map_or_else(|_| crudo.clone(), |s| s.into_owned())
        })
}

pub fn es_landxml(texto: &str) -> bool {
    texto.trim_start().starts_with('<') && texto.contains("<LandXML")
}

/// La de un elemento `Imperial`.
pub(crate) fn unidad(e: &BytesStart) -> Result<Longitud, String> {
    match atributo(e, "linearUnit").as_deref() {
        Some("foot") => Ok(Longitud::Pies),
        Some("USSurveyFoot") => Ok(Longitud::PiesUs),
        otra => {
            let otra = otra.unwrap_or("sin decir");
            Err(format!("El LandXML está en una unidad que Solum no lee: {otra}."))
        }
    }
}

/// Nombre y código EPSG del sistema de coordenadas, si el archivo los dice.
pub fn sistema(texto: &str) -> (Option<String>, Option<u32>) {
    let mut xml = Reader::from_str(texto);
    loop {
        match xml.read_event() {
            Ok(Event::Start(e) | Event::Empty(e)) if e.local_name().as_ref() == "CoordinateSystem" => {
                let codigo = atributo(&e, "epsgCode").and_then(|c| c.trim().parse().ok());
                return (atributo(&e, "name"), codigo);
            }
            Ok(Event::Eof) | Err(_) => return (None, None),
            _ => {}
        }
    }
}

fn numeros(s: &str) -> Vec<Option<f64>> {
    s.split_whitespace()
        .map(|n| n.parse().ok().filter(|v: &f64| v.is_finite()))
        .collect()
}

/// Superficie a medio leer.
#[derive(Default)]
struct Cruda {
    nombre: String,
    /// Identificador y coordenadas de cada vértice.
    vertices: Vec<(String, [f64; 3])>,
    caras: Vec<[String; 3]>,
}

/// Elemento abierto cuyo texto importa.
enum Abierto {
    Punto { nombre: String, codigo: String },
    Vertice(String),
    Cara,
}

/// Lee los puntos y la primera superficie TIN. Un archivo en pies se pasa a metros.
pub fn leer(texto: &str) -> Result<Lectura, String> {
    let mut xml = Reader::from_str(texto);
    let mut salida = Lectura::default();
    let mut abierto: Option<(Abierto, String)> = None;
    let mut superficies: Vec<Cruda> = Vec::new();
    let mut orden = 0;
    let mut unidad = Longitud::Metros;
    loop {
        match xml.read_event().map_err(|e| format!("El XML está dañado: {e}"))? {
            Event::Start(e) | Event::Empty(e) if e.local_name().as_ref() == "Imperial" => {
                unidad = self::unidad(&e)?;
            }
            Event::Start(e) => match e.local_name().as_ref() {
                "CgPoint" => {
                    orden += 1;
                    let nombre = atributo(&e, "name").unwrap_or_else(|| orden.to_string());
                    let codigo = atributo(&e, "code")
                        .or_else(|| atributo(&e, "desc"))
                        .unwrap_or_default();
                    abierto = Some((Abierto::Punto { nombre, codigo }, String::new()));
                }
                "Surface" => superficies.push(Cruda {
                    nombre: atributo(&e, "name").unwrap_or_default(),
                    ..Cruda::default()
                }),
                "P" => abierto = Some((Abierto::Vertice(atributo(&e, "id").unwrap_or_default()), String::new())),
                // `i="1"` marca una cara invisible: está en el archivo pero no es terreno.
                "F" if atributo(&e, "i").as_deref() != Some("1") => abierto = Some((Abierto::Cara, String::new())),
                _ => {}
            },
            Event::Text(t) => {
                if let Some((_, s)) = &mut abierto {
                    s.push_str(&t);
                }
            }
            Event::End(e) if matches!(e.local_name().as_ref(), "CgPoint" | "P" | "F") => {
                let Some((que, s)) = abierto.take() else { continue };
                match (que, superficies.last_mut()) {
                    (Abierto::Punto { nombre, codigo }, _) => match numeros(&s)[..] {
                        [Some(norte), Some(este), Some(cota)] => salida.puntos.push(PuntoLeido {
                            linea: orden,
                            nombre,
                            norte,
                            este,
                            cota,
                            codigo,
                        }),
                        [Some(_), Some(_)] => {
                            salida.errores.push((orden, format!("El punto {nombre} no tiene cota")));
                        }
                        _ => salida
                            .errores
                            .push((orden, format!("Coordenadas ilegibles en el punto {nombre}"))),
                    },
                    (Abierto::Vertice(id), Some(c)) => match numeros(&s)[..] {
                        [Some(norte), Some(este), Some(cota)] => c.vertices.push((id, [norte, este, cota])),
                        _ => {
                            return Err(format!(
                                "La superficie «{}» trae un vértice ilegible: «{id}».",
                                c.nombre
                            ));
                        }
                    },
                    (Abierto::Cara, Some(c)) => {
                        let v: Vec<String> = s.split_whitespace().map(str::to_owned).collect();
                        let Ok(v) = <[String; 3]>::try_from(v) else {
                            return Err(format!(
                                "La superficie «{}» trae una cara que no es un triángulo.",
                                c.nombre
                            ));
                        };
                        c.caras.push(v);
                    }
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let mut con_caras = superficies.into_iter().filter(|s| !s.caras.is_empty());
    if let Some(primera) = con_caras.next() {
        unir(&mut salida, primera, con_caras.count(), orden)?;
    }
    // Las unidades pueden venir después de los puntos.
    if unidad != Longitud::Metros {
        for p in &mut salida.puntos {
            for v in [&mut p.norte, &mut p.este, &mut p.cota] {
                *v *= unidad.metros();
            }
        }
        salida.pasado_de = Some(unidad);
    }
    if salida.puntos.is_empty() && salida.errores.is_empty() {
        let ejes = if texto.contains("<Alignment ") {
            " Los ejes que trae se agregan desde un terreno ya abierto, en Caminos."
        } else {
            ""
        };
        return Err(format!("El LandXML no trae puntos (CgPoint) ni superficies.{ejes}"));
    }
    Ok(salida)
}

/// Junta los vértices de la superficie con los puntos: uno en el mismo lugar da nombre y código.
fn unir(salida: &mut Lectura, s: Cruda, otras: usize, orden: usize) -> Result<(), String> {
    let lugar = |norte: f64, este: f64| (norte.to_bits(), este.to_bits());
    let mut sueltos = std::mem::take(&mut salida.puntos);
    let mut nombrados: HashMap<(u64, u64), usize> = HashMap::new();
    for (i, p) in sueltos.iter().enumerate() {
        nombrados.entry(lugar(p.norte, p.este)).or_insert(i);
    }
    let mut indices: HashMap<&str, usize> = HashMap::new();
    let mut ocupados = HashSet::new();
    for (i, (id, [norte, este, cota])) in s.vertices.iter().enumerate() {
        indices.insert(id, i);
        ocupados.insert(lugar(*norte, *este));
        let punto = nombrados.get(&lugar(*norte, *este)).map(|k| &sueltos[*k]);
        salida.puntos.push(PuntoLeido {
            linea: punto.map_or(orden + i + 1, |p| p.linea),
            nombre: punto.map_or_else(|| id.clone(), |p| p.nombre.clone()),
            codigo: punto.map_or_else(String::new, |p| p.codigo.clone()),
            norte: *norte,
            este: *este,
            cota: *cota,
        });
    }
    let mut caras = Vec::with_capacity(s.caras.len());
    for c in &s.caras {
        let mut v = [0; 3];
        for (k, id) in c.iter().enumerate() {
            v[k] = *indices
                .get(id.as_str())
                .ok_or_else(|| format!("La superficie «{}» usa el vértice «{id}», que no está.", s.nombre))?;
        }
        caras.push(v);
    }
    sueltos.retain(|p| !ocupados.contains(&lugar(p.norte, p.este)));
    salida.puntos.extend(sueltos);
    salida.superficie = Some(Triangulos {
        nombre: s.nombre,
        caras,
        otras,
    });
    Ok(())
}

/// Superficie para escribir: vértices en norte, este, cota, y triángulos desde 0.
pub struct Superficie<'a> {
    pub nombre: &'a str,
    pub vertices: Vec<[f64; 3]>,
    pub caras: Vec<[usize; 3]>,
}

/// Los lugares van en norte y este; lo demás, por progresiva sin ecuaciones.
#[derive(Clone, Debug, PartialEq)]
pub struct Eje {
    pub nombre: String,
    pub inicio: f64,
    pub largo: f64,
    pub tramos: Vec<Tramo>,
    /// Progresiva sin ecuaciones del lugar, la que se leía y desde la que sigue.
    pub ecuaciones: Vec<[f64; 3]>,
    /// Progresiva y cota.
    pub terreno: Vec<[f64; 2]>,
    /// Progresiva, cota y largo de la curva vertical.
    pub rasante: Vec<[f64; 3]>,
    /// Solo de ida.
    pub secciones: Vec<Seccion>,
}

/// Sección transversal. Los puntos van por desvío, positivo a la derecha, y cota.
#[derive(Clone, Debug, PartialEq)]
pub struct Seccion {
    pub progresiva: f64,
    /// Más de una línea, si el terreno tiene un hueco.
    pub terreno: Vec<Vec<[f64; 2]>>,
    pub camino: Vec<[f64; 2]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tramo {
    pub desde: [f64; 2],
    pub hasta: [f64; 2],
    pub largo: f64,
    pub forma: Forma,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Forma {
    Recta,
    Arco {
        centro: [f64; 2],
        radio: f64,
        derecha: bool,
    },
    /// Los radios de las puntas, y dónde se cortan sus tangentes. `None` es una recta.
    Clotoide {
        radios: [Option<f64>; 2],
        corte: [f64; 2],
        derecha: bool,
    },
}

/// Parcela para escribir. Los lugares van en norte y este, sin repetir el primero.
#[derive(Clone, Debug, PartialEq)]
pub struct Parcela<'a> {
    pub nombre: &'a str,
    pub area: f64,
    pub centro: [f64; 2],
    pub vertices: Vec<[f64; 2]>,
}

fn escribir_parcelas(s: &mut String, parcelas: &[Parcela]) {
    s.push_str("<Parcels>\n");
    let mut nombres = HashSet::new();
    for p in parcelas {
        // El esquema pide nombres únicos.
        let mut nombre = p.nombre.to_owned();
        let mut k = 2;
        while nombre.is_empty() || !nombres.insert(nombre.clone()) {
            nombre = format!("{}_{k}", p.nombre);
            k += 1;
        }
        let [n, e] = p.centro;
        // Escribir en un String no falla.
        let _ = writeln!(
            s,
            "<Parcel name=\"{}\" area=\"{}\"><Center>{n} {e}</Center>\n<CoordGeom>",
            escape(&nombre),
            p.area
        );
        for (i, [n0, e0]) in p.vertices.iter().enumerate() {
            let [n1, e1] = p.vertices[(i + 1) % p.vertices.len()];
            let l = (n1 - n0).hypot(e1 - e0);
            let _ = writeln!(
                s,
                "<Line length=\"{l}\"><Start>{n0} {e0}</Start><End>{n1} {e1}</End></Line>"
            );
        }
        s.push_str("</CoordGeom></Parcel>\n");
    }
    s.push_str("</Parcels>\n");
}

fn escribir_eje(s: &mut String, e: &Eje) {
    // Escribir en un String no falla.
    let nombre = escape(e.nombre.as_str());
    let _ = writeln!(
        s,
        "<Alignment name=\"{nombre}\" length=\"{}\" staStart=\"{}\">\n<CoordGeom>",
        e.largo, e.inicio
    );
    let sentido = |derecha: bool| if derecha { "cw" } else { "ccw" };
    for t in &e.tramos {
        let ([n0, e0], [n1, e1], l) = (t.desde, t.hasta, t.largo);
        let (desde, hasta) = (format!("<Start>{n0} {e0}</Start>"), format!("<End>{n1} {e1}</End>"));
        let _ = match &t.forma {
            Forma::Recta => writeln!(s, "<Line length=\"{l}\">{desde}{hasta}</Line>"),
            Forma::Arco {
                centro: [n, e],
                radio,
                derecha,
            } => writeln!(
                s,
                "<Curve rot=\"{}\" crvType=\"arc\" radius=\"{radio}\" length=\"{l}\">\
                 {desde}<Center>{n} {e}</Center>{hasta}</Curve>",
                sentido(*derecha)
            ),
            Forma::Clotoide {
                radios,
                corte: [n, e],
                derecha,
            } => {
                let [a, b] = radios.map(|r| r.map_or_else(|| "INF".to_owned(), |r| r.to_string()));
                writeln!(
                    s,
                    "<Spiral length=\"{l}\" radiusStart=\"{a}\" radiusEnd=\"{b}\" rot=\"{}\" spiType=\"clothoid\">\
                     {desde}<PI>{n} {e}</PI>{hasta}</Spiral>",
                    sentido(*derecha)
                )
            }
        };
    }
    s.push_str("</CoordGeom>\n");
    for [interna, atras, adelante] in &e.ecuaciones {
        let _ = writeln!(
            s,
            "<StaEquation staBack=\"{atras}\" staAhead=\"{adelante}\" staInternal=\"{interna}\"/>"
        );
    }
    if !e.terreno.is_empty() || !e.rasante.is_empty() {
        let _ = writeln!(s, "<Profile name=\"{nombre}\">");
        if !e.terreno.is_empty() {
            s.push_str("<ProfSurf name=\"Terreno natural\"><PntList2D>");
            let v: Vec<String> = e.terreno.iter().map(|[p, z]| format!("{p} {z}")).collect();
            let _ = writeln!(s, "{}</PntList2D></ProfSurf>", v.join(" "));
        }
        if !e.rasante.is_empty() {
            s.push_str("<ProfAlign name=\"Rasante\">\n");
            for [p, z, l] in &e.rasante {
                let _ = if *l > 0.0 {
                    writeln!(s, "<ParaCurve length=\"{l}\">{p} {z}</ParaCurve>")
                } else {
                    writeln!(s, "<PVI>{p} {z}</PVI>")
                };
            }
            s.push_str("</ProfAlign>\n");
        }
        s.push_str("</Profile>\n");
    }
    if !e.secciones.is_empty() {
        s.push_str("<CrossSects>\n");
        for q in &e.secciones {
            let _ = writeln!(s, "<CrossSect sta=\"{}\">", q.progresiva);
            if !q.terreno.is_empty() {
                s.push_str("<CrossSectSurf name=\"Terreno natural\">");
                for linea in &q.terreno {
                    let v: Vec<String> = linea.iter().map(|[d, z]| format!("{d} {z}")).collect();
                    let _ = write!(s, "<PntList2D>{}</PntList2D>", v.join(" "));
                }
                s.push_str("</CrossSectSurf>\n");
            }
            if !q.camino.is_empty() {
                s.push_str("<DesignCrossSectSurf name=\"Camino\">");
                for [d, z] in &q.camino {
                    let _ = write!(s, "<CrossSectPnt>{d} {z}</CrossSectPnt>");
                }
                s.push_str("</DesignCrossSectSurf>\n");
            }
            s.push_str("</CrossSect>\n");
        }
        s.push_str("</CrossSects>\n");
    }
    s.push_str("</Alignment>\n");
}

/// Escribe un LandXML 1.2 en metros. Los números van con todas sus cifras.
///
/// Las redes van con sus lugares en norte y este, y la cota de la tapa de cada cámara.
#[allow(clippy::too_many_arguments)] // una por parte del archivo
pub fn escribir<'a>(
    proyecto: &str,
    sistema: &str,
    puntos: impl Iterator<Item = &'a PuntoLeido>,
    superficies: &[Superficie],
    ejes: &[Eje],
    parcelas: &[Parcela],
    redes: (&[anahi_redes::Red], &[Vec<Option<f64>>]),
    fecha: [&str; 2],
) -> String {
    let mut s = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <LandXML xmlns=\"http://www.landxml.org/schema/LandXML-1.2\" version=\"1.2\" date=\"{}\" time=\"{}\">\n\
         <Units><Metric areaUnit=\"squareMeter\" linearUnit=\"meter\" volumeUnit=\"cubicMeter\" \
         temperatureUnit=\"celsius\" pressureUnit=\"milliBars\" diameterUnit=\"millimeter\"/></Units>\n",
        fecha[0], fecha[1]
    );
    // Escribir en un String no falla.
    if !sistema.is_empty() {
        let _ = writeln!(s, "<CoordinateSystem name=\"{}\"/>", escape(sistema));
    }
    let _ = writeln!(s, "<Project name=\"{}\"/>", escape(proyecto));
    let _ = writeln!(
        s,
        "<Application name=\"Solum\" version=\"{}\"/>",
        env!("CARGO_PKG_VERSION")
    );
    let mut nombres = HashSet::new();
    let mut hay = false;
    for p in puntos {
        if !std::mem::replace(&mut hay, true) {
            s.push_str("<CgPoints>\n");
        }
        // El esquema pide nombres únicos; dos equipos pueden haber usado el mismo número.
        let mut nombre = p.nombre.clone();
        let mut k = 2;
        while nombre.is_empty() || !nombres.insert(nombre.clone()) {
            nombre = format!("{}_{k}", p.nombre);
            k += 1;
        }
        let codigo = if p.codigo.is_empty() {
            String::new()
        } else {
            format!(" code=\"{}\"", escape(&p.codigo))
        };
        let _ = writeln!(
            s,
            "<CgPoint name=\"{}\"{codigo}>{} {} {}</CgPoint>",
            escape(&nombre),
            p.norte,
            p.este,
            p.cota
        );
    }
    if hay {
        s.push_str("</CgPoints>\n");
    }
    if !superficies.is_empty() {
        s.push_str("<Surfaces>\n");
    }
    for f in superficies {
        let _ = writeln!(
            s,
            "<Surface name=\"{}\"><Definition surfType=\"TIN\"><Pnts>",
            escape(f.nombre)
        );
        for (i, [n, e, z]) in f.vertices.iter().enumerate() {
            let _ = writeln!(s, "<P id=\"{}\">{n} {e} {z}</P>", i + 1);
        }
        s.push_str("</Pnts><Faces>\n");
        for [a, b, c] in &f.caras {
            let _ = writeln!(s, "<F>{} {} {}</F>", a + 1, b + 1, c + 1);
        }
        s.push_str("</Faces></Definition></Surface>\n");
    }
    if !superficies.is_empty() {
        s.push_str("</Surfaces>\n");
    }
    if !ejes.is_empty() {
        s.push_str("<Alignments>\n");
        ejes.iter().for_each(|e| escribir_eje(&mut s, e));
        s.push_str("</Alignments>\n");
    }
    if !parcelas.is_empty() {
        escribir_parcelas(&mut s, parcelas);
    }
    if !redes.0.is_empty() {
        crate::landxml_redes::escribir(&mut s, redes.0, redes.1);
    }
    s.push_str("</LandXML>\n");
    s
}

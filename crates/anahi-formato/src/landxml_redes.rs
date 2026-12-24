// SPDX-License-Identifier: GPL-3.0-or-later
//! Redes de tuberías (`PipeNetwork`) de un LandXML 1.2, de ida y de vuelta.
//!
//! Acá los lugares de las cámaras van en norte y este.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use anahi_redes::{Camara, Clase, Material, Medida, Red, Tubo};
use quick_xml::Reader;
use quick_xml::escape::escape;
use quick_xml::events::{BytesStart, Event};

use crate::landxml::{atributo, unidad};
use crate::landxml_ejes::par;

/// El esquema pide una medida para la cámara, que Solum no lleva: la de un tubo de registro corriente.
const CAMARA: f64 = 1000.0;

fn unico(nombres: &mut HashSet<String>, nombre: &str) -> String {
    let mut n = nombre.to_owned();
    let mut k = 2;
    while n.is_empty() || !nombres.insert(n.clone()) {
        n = format!("{nombre}_{k}");
        k += 1;
    }
    n
}

/// `tapas` dice la cota de la tapa de cada cámara de cada red. Los diámetros van en milímetros.
pub(crate) fn escribir(s: &mut String, redes: &[Red], tapas: &[Vec<Option<f64>>]) {
    s.push_str("<PipeNetworks>\n");
    let mut nombres = HashSet::new();
    for (r, tapas) in redes.iter().zip(tapas) {
        let clase = match r.clase {
            Clase::Cloacal => "sanitary",
            Clase::Pluvial => "storm",
            // El formato no distingue la de incendio: lo dice la descripción.
            Clase::Agua | Clase::Incendio => "water",
        };
        let nota = if r.clase == Clase::Incendio {
            " desc=\"Incendio\""
        } else {
            ""
        };
        let mut suyos = HashSet::new();
        let camaras: Vec<String> = r.camaras.iter().map(|c| unico(&mut suyos, &c.nombre)).collect();
        let tubos: Vec<String> = (r.tubos.iter())
            .map(|t| unico(&mut suyos, &format!("{}-{}", camaras[t.desde], camaras[t.hasta])))
            .collect();
        // Escribir en un String no falla.
        let _ = writeln!(
            s,
            "<PipeNetwork name=\"{}\" pipeNetType=\"{clase}\"{nota}>\n<Structs>",
            escape(unico(&mut nombres, &r.nombre))
        );
        for (i, c) in r.camaras.iter().enumerate() {
            let cota = |n: &str, v: Option<f64>| v.map_or_else(String::new, |v| format!(" {n}=\"{v}\""));
            let _ = writeln!(
                s,
                "<Struct name=\"{}\"{}{}><Center>{} {}</Center><CircStruct diameter=\"{CAMARA}\"/>",
                escape(&camaras[i]),
                cota("elevRim", c.tapa.or(tapas.get(i).copied().flatten())),
                cota("elevSump", r.fondo(i)),
                c.lugar[0],
                c.lugar[1]
            );
            for (k, t) in r.tubos.iter().enumerate() {
                let punta = if t.hasta == i {
                    Some(("in", t.cotas[1]))
                } else {
                    (t.desde == i).then_some(("out", t.cotas[0]))
                };
                if let Some((sentido, z)) = punta {
                    let _ = writeln!(
                        s,
                        "<Invert elev=\"{z}\" flowDir=\"{sentido}\" refPipe=\"{}\"/>",
                        escape(&tubos[k])
                    );
                }
            }
            s.push_str("</Struct>\n");
        }
        s.push_str("</Structs>\n<Pipes>\n");
        for (i, t) in r.tubos.iter().enumerate() {
            let _ = writeln!(
                s,
                "<Pipe name=\"{}\" refStart=\"{}\" refEnd=\"{}\" length=\"{}\" slope=\"{}\"><CircPipe diameter=\"{}\" \
                 thickness=\"{}\" material=\"{}\" desc=\"{}\"/></Pipe>",
                escape(&tubos[i]),
                escape(&camaras[t.desde]),
                escape(&camaras[t.hasta]),
                r.largo(i),
                r.pendiente(i),
                t.medida.interior * 1000.0,
                t.medida.espesor * 1000.0,
                t.medida.material.nombre(),
                escape(t.medida.nombre())
            );
        }
        s.push_str("</Pipes>\n</PipeNetwork>\n");
    }
    s.push_str("</PipeNetworks>\n");
}

/// Nombre, desde, hasta, diámetro, espesor, material.
type TuboLeido = (String, [String; 2], Option<f64>, f64, String);

#[derive(Default)]
struct Cruda {
    nombre: String,
    clase: Clase,
    /// Nombre, lugar y tapa.
    camaras: Vec<(String, Option<[f64; 2]>, Option<f64>)>,
    /// Cota de un tubo en una cámara, por el nombre del tubo y el de la cámara.
    fondos: HashMap<(String, String), f64>,
    tubos: Vec<TuboLeido>,
}

fn numero(e: &BytesStart, nombre: &str) -> Option<f64> {
    atributo(e, nombre)?.trim().parse().ok().filter(|v: &f64| v.is_finite())
}

/// Un tubo del catálogo con ese interior, o uno a medida.
fn medida(clase: Clase, interior: f64, espesor: f64, material: &str) -> Medida {
    let m = material.to_lowercase();
    let dice = |v: &[&str]| v.iter().any(|n| m.contains(n));
    let material = match (clase.a_presion(), dice(&["concret", "hormig", "rcp"])) {
        (false, true) => Material::Hormigon,
        (false, false) => Material::Pvc,
        _ if dice(&["pead", "hdpe", "poliet", "polyeth"]) => Material::Pead,
        _ if dice(&["ductil", "dúctil", "iron", "hierro", "fundici"]) => Material::Fundicion,
        _ => Material::PvcPresion,
    };
    let catalogo = material.medidas().into_iter();
    let igual =
        |m: &Medida| (m.interior - interior).abs() < 5e-4 && (espesor == 0.0 || (m.espesor - espesor).abs() < 5e-4);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // positivo y acotado
    let nominal = (interior * 1000.0).round().clamp(0.0, 1e5) as u32;
    catalogo.into_iter().find(igual).unwrap_or(Medida {
        material,
        nominal,
        interior,
        espesor,
    })
}

/// Las redes del archivo, en metros, y qué quedó afuera.
pub fn leer(texto: &str) -> Result<(Vec<Red>, Vec<String>), String> {
    let mut xml = Reader::from_str(texto);
    let (mut k, mut kd) = (1.0, 0.001);
    let mut crudas: Vec<Cruda> = Vec::new();
    let mut avisos = Vec::new();
    let mut escrito = String::new();
    let mut en_red = false;
    loop {
        match xml.read_event().map_err(|e| format!("El XML está dañado: {e}"))? {
            Event::Start(e) | Event::Empty(e) => {
                escrito.clear();
                let que = e.local_name().as_ref().to_owned();
                match que.as_str() {
                    "Metric" | "Imperial" => {
                        if que == "Imperial" {
                            k = unidad(&e)?.metros();
                        }
                        kd = match atributo(&e, "diameterUnit").as_deref() {
                            Some("centimeter") => 0.01,
                            Some("meter") => 1.0,
                            Some("inch") => 0.0254,
                            Some("foot" | "USSurveyFoot") => 0.3048,
                            None if que == "Imperial" => 0.0254,
                            _ => 0.001,
                        };
                    }
                    "PipeNetwork" => {
                        let clase = atributo(&e, "pipeNetType").unwrap_or_default().to_lowercase();
                        let nombre = atributo(&e, "name").unwrap_or_default();
                        let nota = atributo(&e, "desc").unwrap_or_default().to_lowercase();
                        en_red = true;
                        crudas.push(Cruda {
                            nombre,
                            clase: match clase.as_str() {
                                "storm" => Clase::Pluvial,
                                "water" if nota.contains("incendio") || nota.contains("fire") => Clase::Incendio,
                                "water" => Clase::Agua,
                                _ => Clase::Cloacal,
                            },
                            ..Cruda::default()
                        });
                    }
                    _ if !en_red => {}
                    otro => {
                        if let Some(c) = crudas.last_mut() {
                            c.abrir(otro, &e);
                        }
                    }
                }
            }
            Event::Text(t) => escrito.push_str(&t),
            Event::End(e) => match e.local_name().as_ref() {
                "PipeNetwork" => en_red = false,
                "Center" if en_red => {
                    if let Some(c) = crudas.last_mut().and_then(|c| c.camaras.last_mut()) {
                        c.1 = par(&escrito);
                    }
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    let mut redes = Vec::new();
    for c in crudas {
        let nombre = c.nombre.clone();
        match c.armar(k, kd, &mut avisos) {
            Ok(r) => redes.push(r),
            Err(e) => avisos.push(format!("La red «{nombre}» quedó afuera. {e}")),
        }
    }
    Ok((redes, avisos))
}

impl Cruda {
    fn abrir(&mut self, que: &str, e: &BytesStart) {
        let nombre = || atributo(e, "name").unwrap_or_default();
        match que {
            "Struct" => self.camaras.push((nombre(), None, numero(e, "elevRim"))),
            "Invert" => {
                if let (Some((c, ..)), Some(t), Some(z)) =
                    (self.camaras.last(), atributo(e, "refPipe"), numero(e, "elev"))
                {
                    self.fondos.insert((t, c.clone()), z);
                }
            }
            "Pipe" => {
                let puntas = ["refStart", "refEnd"].map(|n| atributo(e, n).unwrap_or_default());
                self.tubos.push((nombre(), puntas, None, 0.0, String::new()));
            }
            "CircPipe" => {
                if let Some(t) = self.tubos.last_mut() {
                    t.2 = numero(e, "diameter");
                    t.3 = numero(e, "thickness").unwrap_or(0.0);
                    t.4 = atributo(e, "material")
                        .or_else(|| atributo(e, "desc"))
                        .unwrap_or_default();
                }
            }
            _ => {}
        }
    }

    fn armar(self, k: f64, kd: f64, avisos: &mut Vec<String>) -> Result<Red, String> {
        let presion = self.clase.a_presion();
        let mut r = Red::nueva(self.nombre, self.clase);
        for (nombre, lugar, tapa) in self.camaras {
            let lugar = lugar.ok_or_else(|| format!("La cámara {nombre} no dice dónde está."))?;
            r.camaras.push(Camara {
                nombre,
                lugar: lugar.map(|v| v * k),
                tapa: tapa.map(|z| z * k),
                caudal: 0.0,
                accesorio: None,
            });
        }
        for (nombre, puntas, diametro, espesor, material) in self.tubos {
            let lugar = |n: &String| r.camaras.iter().position(|c| c.nombre == *n);
            let cota = |n: &String| self.fondos.get(&(nombre.clone(), n.clone())).map(|z| z * k);
            let [a, b] = &puntas;
            let (Some(desde), Some(hasta), Some(z0), Some(z1), Some(d)) =
                (lugar(a), lugar(b), cota(a), cota(b), diametro)
            else {
                avisos.push(format!(
                    "El tubo {nombre} de «{}» no es redondo o le faltan datos, y quedó afuera.",
                    r.nombre
                ));
                continue;
            };
            let mut t = Tubo {
                desde,
                hasta,
                medida: medida(self.clase, d * kd, espesor * kd, &material),
                cotas: [z0, z1],
            };
            // El sentido lo da la bajada: el comienzo del archivo puede ser cualquiera.
            if z0 < z1 && !presion {
                (t.desde, t.hasta) = (hasta, desde);
                t.cotas.reverse();
            }
            r.tubos.push(t);
        }
        if r.tubos.is_empty() {
            return Err("No trae tubos completos.".to_owned());
        }
        r.sana()?;
        Ok(r)
    }
}

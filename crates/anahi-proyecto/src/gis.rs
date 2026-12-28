// SPDX-License-Identifier: GPL-3.0-or-later
//! Ida y vuelta con los programas GIS: el proyecto en capas, un terreno desde capas y las parcelas de otro programa.

use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path;

use anahi_dxf::Coordenada;
use anahi_dxf::leer as dibujo;
use anahi_dxf::terreno::Uso;
use anahi_formato::slm::{Clase, Tipo};
use anahi_formato::{decodificar, landxml, landxml_parcelas};
use anahi_gis::{Capa, Geometria, Lugar, Poligono, Rasgo, Sistema, Valor, geojson, kml, shp};

use crate::importacion::{Traido, de_dxf, proponer_usos};
use crate::lotes::Lotes;
use crate::numeros::num;
use crate::redes::nombre_de_clase;
use crate::{Proyecto, sistema};

/// Dos vértices de parcelas vecinas a menos que esto son el mismo: cada programa redondea por su lado.
const VECINO: f64 = 0.01;

const NOMBRE: [&str; 13] = [
    "nombre", "name", "punto", "lote", "parcela", "numero", "número", "nro", "num", "padron", "finca", "cta_cte", "id",
];
const CODIGO: [&str; 6] = ["codigo", "código", "code", "descripcio", "descripcion", "desc"];
const COTA: [&str; 13] = [
    "cota",
    "elev",
    "elevacion",
    "elevación",
    "elevation",
    "altitud",
    "altura",
    "contour",
    "nivel",
    "alt",
    "height",
    "z",
    "h",
];

fn leer(ruta: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(ruta).map_err(|e| format!("No pude leer {}: {e}", ruta.display()))
}

/// El SHP con los archivos que lo acompañan, que pueden tener la extensión en mayúsculas.
fn juntar(ruta: &Path) -> Result<shp::Archivos, String> {
    let hermano = |e: &str| {
        [e.to_owned(), e.to_uppercase()]
            .iter()
            .find_map(|e| std::fs::read(ruta.with_extension(e)).ok())
    };
    Ok(shp::Archivos {
        shp: leer(ruta)?,
        dbf: hermano("dbf"),
        prj: hermano("prj"),
        cpg: hermano("cpg"),
    })
}

/// Los bytes que se guardan en el proyecto. Un SHP va en un ZIP, con los archivos que lo acompañan.
pub fn original(ruta: &Path) -> Result<Vec<u8>, String> {
    if ruta.extension().is_some_and(|e| e.eq_ignore_ascii_case("shp")) {
        let nombre = ruta
            .file_stem()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        shp::empaquetar(&nombre, &juntar(ruta)?)
    } else {
        leer(ruta)
    }
}

/// Lo que trae un archivo de un programa GIS.
#[derive(Clone, Debug)]
pub struct Abierto {
    pub capas: Vec<Capa>,
    /// Lo que no se leyó.
    pub avisos: Vec<String>,
}

/// Las capas de un archivo SHP, ZIP, GeoJSON, KML o KMZ. Ninguna, si es de otra clase.
pub fn abrir(ruta: &Path) -> Result<Option<Abierto>, String> {
    let extension = ruta
        .extension()
        .map_or_else(String::new, |e| e.to_string_lossy().to_lowercase());
    let nombre = ruta
        .file_stem()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let mut avisos = Vec::new();
    let capas = match extension.as_str() {
        "shp" => {
            vec![shp::leer(&nombre, &juntar(ruta)?)?]
        }
        "zip" => shp::leer_zip(Cursor::new(leer(ruta)?))?,
        "geojson" | "json" => {
            let texto = decodificar(&leer(ruta)?);
            if !geojson::es_geojson(&texto) {
                return Err("El archivo no es un GeoJSON.".to_owned());
            }
            geojson::leer(&nombre, &texto)?
        }
        // Hay programas que le ponen una extensión y escriben el otro.
        "kml" | "kmz" => {
            let mut datos = leer(ruta)?;
            if kml::es_kmz(&datos) {
                let (primero, otros) = kml::sacar(&datos)?;
                datos = primero;
                if otros > 0 {
                    avisos.push(format!(
                        "El KMZ trae más de un KML y se lee solo el primero. Quedan afuera: {otros}."
                    ));
                }
            }
            let l = kml::leer(&nombre, &decodificar(&datos))?;
            avisos.extend(l.avisos);
            l.capas
        }
        _ => return Ok(None),
    };
    let mut capas: Vec<Capa> = capas.into_iter().filter(|c| !c.rasgos.is_empty()).collect();
    if capas.is_empty() {
        avisos.insert(0, "El archivo no trae ningún dibujo.".to_owned());
        return Err(avisos.join("\n"));
    }
    capas.sort_by(|a, b| a.nombre.cmp(&b.nombre));
    Ok(Some(Abierto { capas, avisos }))
}

/// Capas para sacar de ellas un terreno.
#[derive(Clone, Debug)]
pub struct Terreno {
    /// Todas en el mismo sistema.
    pub capas: Vec<Capa>,
    /// Nada, si el archivo no lo dice.
    pub sistema: Option<anahi_coord::Utm>,
    /// Campo de la tabla que tiene la cota. Nada, si va en el dibujo.
    pub cotas: Vec<Option<usize>>,
    pub avisos: Vec<String>,
}

impl Terreno {
    pub fn nuevo(abierto: Abierto) -> Result<Self, String> {
        let Abierto { mut capas, mut avisos } = abierto;
        let mut zona = None;
        for c in &mut capas {
            if zona.is_none() {
                zona = c.zona()?;
            }
        }
        for c in &mut capas {
            match &c.sistema {
                Sistema::Otro(n) => avisos.push(format!(
                    "La capa «{}» está en un sistema que Solum no conoce ({n}): se lee tal cual, sin convertir.",
                    c.nombre
                )),
                Sistema::SinDefinir if zona.is_some() => {
                    avisos.push(format!("La capa «{}» no dice en qué sistema está.", c.nombre));
                }
                _ => {}
            }
            if let Some(z) = zona {
                c.a_utm(z)?;
            }
        }
        let cotas = (capas.iter())
            .map(|c| {
                let numericos = c.numericos();
                let campo = c.campo(&COTA).filter(|i| numericos.contains(i));
                // Un dibujo con cota cero en todos lados es plano, aunque el archivo diga que tiene cota.
                campo.filter(|_| !tiene_alturas(c))
            })
            .collect();
        if capas.iter().all(solo_poligonos) {
            avisos.push("El archivo trae solo polígonos. Si son parcelas, se traen desde la etapa Lotes.".to_owned());
        }
        Ok(Self {
            capas,
            sistema: zona,
            cotas,
            avisos,
        })
    }

    /// Los campos que pueden dar la cota de una capa. Ninguno, si ya la trae el dibujo o si es de polígonos.
    pub fn campos_de_cota(&self, capa: usize) -> Vec<usize> {
        let c = &self.capas[capa];
        if tiene_alturas(c) || solo_poligonos(c) {
            return Vec::new();
        }
        c.numericos()
    }

    /// Como si fuera el dibujo de un CAD: cada capa con sus líneas y sus puntos.
    pub fn dibujo(&self) -> dibujo::Lectura {
        let mut d = dibujo::Lectura {
            unidad: dibujo::Unidad::SinDeclarar,
            lineas: Vec::new(),
            caras: Vec::new(),
            puntos: Vec::new(),
            textos: Vec::new(),
            avisos: self.avisos.iter().map(|a| (0, a.clone())).collect(),
        };
        for (c, campo) in self.capas.iter().zip(&self.cotas) {
            let sin_dibujo = c.rasgos.iter().filter(|r| r.geometria == Geometria::Nada).count();
            if sin_dibujo > 0 {
                let texto = format!("La capa «{}» tiene {sin_dibujo} renglones sin dibujo.", c.nombre);
                d.avisos.push((0, texto));
            }
            for (r, n) in c.rasgos.iter().zip(1..) {
                let cota = campo.and_then(|i| r.valores[i].numero());
                let lugar = |p: &Lugar| Coordenada::nueva(p[1], p[0], cota.unwrap_or(p[2]));
                let mut linea = |capa: String, v: &[Lugar], cerrada| {
                    d.lineas.push(dibujo::Linea {
                        linea: n,
                        capa,
                        puntos: v.iter().map(lugar).collect(),
                        cerrada,
                    });
                };
                match &r.geometria {
                    Geometria::Nada => {}
                    Geometria::Puntos(v) => d.puntos.extend(v.iter().map(|p| dibujo::Punto {
                        linea: n,
                        capa: c.nombre.clone(),
                        lugar: lugar(p),
                    })),
                    Geometria::Lineas(v) => v.iter().for_each(|l| linea(c.nombre.clone(), l, false)),
                    Geometria::Poligonos(v) => {
                        for p in v {
                            linea(c.nombre.clone(), &p.borde, true);
                            p.huecos.iter().for_each(|h| linea(huecos_de(&c.nombre), h, true));
                        }
                    }
                }
            }
        }
        d
    }

    /// Para qué usar cada capa del dibujo.
    pub fn usos(&self, capas: &[dibujo::Resumen]) -> Vec<Uso> {
        let mut usos = proponer_usos(capas);
        let alta = |c: &dibujo::Resumen| c.cotas.is_some_and(|[a, b]| a != 0.0 || b != 0.0);
        // Acá las capas se llaman de cualquier manera: si ninguna dice nada, vale la que tiene cotas.
        if usos.iter().all(|u| *u == Uso::Ignorar) {
            for (u, c) in usos.iter_mut().zip(capas).filter(|(_, c)| alta(c) && c.lineas > 0) {
                let plana = self
                    .capas
                    .iter()
                    .any(|q| q.nombre == c.capa && de_nivel(q, &self.cotas, &self.capas));
                *u = if plana { Uso::Curvas } else { Uso::Breaklines };
            }
        }
        // Las curvas que exporta Solum salen de sus puntos: con ellos ya está el mismo terreno.
        if usos.contains(&Uso::Puntos) {
            for (u, c) in usos.iter_mut().zip(capas) {
                if self
                    .capas
                    .iter()
                    .any(|q| q.nombre == c.capa && q.campo(&["maestra"]).is_some())
                {
                    *u = Uso::Ignorar;
                }
            }
        }
        let uso_de = |nombre: &str| capas.iter().position(|c| c.capa == nombre).map(|i| usos[i]);
        let propuestos: Vec<Option<Uso>> = (self.capas.iter())
            .map(|c| (uso_de(&c.nombre) == Some(Uso::Contorno)).then_some(Uso::Hueco))
            .collect();
        for (c, u) in self.capas.iter().zip(propuestos) {
            if let Some(i) = capas.iter().position(|r| r.capa == huecos_de(&c.nombre)) {
                usos[i] = u.unwrap_or(Uso::Ignorar);
            }
        }
        usos
    }

    pub fn traer(&self, dibujo: &dibujo::Lectura, uso: impl Fn(&str) -> Uso) -> Traido {
        let mut t = de_dxf(dibujo, &uso, 1.0);
        // El nombre y el código de cada punto están en la tabla.
        #[allow(clippy::cast_possible_truncation)] // a la centésima de milímetro
        let clave = |norte: f64, este: f64, cota: f64| [norte, este, cota].map(|v| (v * 1e5).round() as i64);
        let mut fichas = HashMap::new();
        for (c, campo) in (self.capas.iter().zip(&self.cotas)).filter(|(c, _)| uso(&c.nombre) != Uso::Ignorar) {
            let (nombre, codigo) = (c.campo(&NOMBRE), c.campo(&CODIGO));
            for r in &c.rasgos {
                let Geometria::Puntos(v) = &r.geometria else { continue };
                let cota = campo.and_then(|i| r.valores[i].numero());
                let texto = |i: Option<usize>| i.map_or_else(String::new, |i| r.valores[i].texto());
                for p in v {
                    let k = clave(p[1], p[0], cota.unwrap_or(p[2]));
                    fichas.entry(k).or_insert_with(|| (texto(nombre), texto(codigo)));
                }
            }
        }
        // Los vértices de las líneas siguen la numeración, sin repetir un nombre.
        let mayor = fichas.values().filter_map(|(n, _)| n.parse::<usize>().ok()).max();
        let mut siguiente = mayor.map_or(1, |m| m.saturating_add(1));
        for p in &mut t.lectura.puntos {
            match fichas.get(&clave(p.norte, p.este, p.cota)) {
                Some((n, c)) if !n.is_empty() => (p.nombre, p.codigo) = (n.clone(), c.clone()),
                f => {
                    p.codigo = f.map_or_else(String::new, |(_, c)| c.clone());
                    p.nombre = siguiente.to_string();
                    siguiente += 1;
                }
            }
        }
        t.avisos.extend(dibujo.avisos.iter().cloned());
        t
    }
}

fn huecos_de(capa: &str) -> String {
    format!("{capa} (huecos)")
}

fn lugares(g: &Geometria) -> Vec<&Lugar> {
    match g {
        Geometria::Nada => Vec::new(),
        Geometria::Puntos(v) => v.iter().collect(),
        Geometria::Lineas(v) => v.iter().flatten().collect(),
        Geometria::Poligonos(v) => v.iter().flat_map(|p| &p.borde).collect(),
    }
}

fn solo_poligonos(c: &Capa) -> bool {
    (c.rasgos.iter()).all(|r| matches!(r.geometria, Geometria::Nada | Geometria::Poligonos(_)))
}

fn tiene_alturas(c: &Capa) -> bool {
    c.con_cota
        && c.rasgos
            .iter()
            .any(|r| lugares(&r.geometria).iter().any(|p| p[2] != 0.0))
}

/// Si cada línea de la capa tiene una sola cota.
fn de_nivel(c: &Capa, cotas: &[Option<usize>], capas: &[Capa]) -> bool {
    let por_campo = (capas.iter().zip(cotas)).any(|(q, campo)| q.nombre == c.nombre && campo.is_some());
    por_campo
        || c.rasgos.iter().all(|r| match &r.geometria {
            Geometria::Lineas(v) => v.iter().all(|l| l.iter().all(|p| p[2] == l[0][2])),
            _ => true,
        })
}

fn texto_de(c: &Capa, r: &Rasgo, campo: &str) -> String {
    c.campo(&[campo])
        .and_then(|i| r.valores.get(i))
        .map_or_else(String::new, Valor::texto)
}

/// Cómo se llama un dibujo en la lista de Google Earth.
fn nombre_en_mapa(c: &Capa, r: &Rasgo, i: usize) -> String {
    let t = |campo| texto_de(c, r, campo);
    match c.nombre.as_str() {
        "Curvas de nivel" => {
            let cota = c.campo(&["cota"]).and_then(|i| r.valores[i].numero());
            format!("Cota {}", cota.map_or_else(String::new, |v| num(v, 2)))
        }
        "Tubos" => format!("{} a {}", t("desde"), t("hasta")),
        "Pies de talud" => format!("Pie de {}", t("clase")),
        capa => {
            let nombre = t("nombre");
            if nombre.is_empty() {
                format!("{capa} {i}")
            } else {
                nombre
            }
        }
    }
}

/// Los colores de Solum, más claros: abajo hay una imagen oscura.
fn estilo_en_mapa(c: &Capa, r: &Rasgo) -> kml::Estilo {
    let t = |campo| texto_de(c, r, campo);
    let (color, ancho, relleno) = match c.nombre.as_str() {
        "Curvas de nivel" if t("maestra") == "sí" => ([0xFF, 0xB0, 0x3B], 2.5, 0),
        "Curvas de nivel" => ([0xFF, 0xD9, 0x9A], 1.2, 0),
        "Plataformas" => ([0xE8, 0x7A, 0x52], 3.0, 0x66),
        "Pies de talud" if t("clase") == "corte" => ([0xFF, 0x5A, 0x4A], 2.5, 0),
        "Pies de talud" => ([0x4F, 0xB3, 0xE8], 2.5, 0),
        "Lotes" => ([0xC9, 0xB1, 0xF5], 2.0, 0x33),
        "Tubos" | "Cámaras" => {
            let red = if c.nombre == "Tubos" { t("clase") } else { String::new() };
            let color = match red.as_str() {
                "Cloacal" => [0xB7, 0x9C, 0xF0],
                "Pluvial" => [0x4F, 0xC3, 0xF7],
                "Agua potable" => [0x5F, 0xE0, 0x8F],
                "Incendio" => [0xFF, 0x7A, 0xC0],
                _ => [0xFF, 0xFF, 0xFF],
            };
            (color, 3.0, 0)
        }
        "Ejes" => ([0xFF, 0xFF, 0xFF], 4.0, 0),
        "Contornos" => ([0xFF, 0xF1, 0x76], 2.0, 0),
        _ => ([0xF2, 0xF2, 0xF2], 1.5, 0),
    };
    kml::Estilo { color, ancho, relleno }
}

/// Lo que se trajo de otro programa.
#[derive(Debug)]
pub struct Parcelas {
    pub lotes: Lotes,
    pub cuantas: usize,
    pub avisos: Vec<String>,
}

impl Proyecto {
    /// El proyecto en capas, en su sistema de coordenadas y con cota.
    pub fn capas_gis(&self) -> Vec<Capa> {
        let sistema = sistema::utm(&self.sistema).map_or(Sistema::SinDefinir, Sistema::Utm);
        let en = |x: f64, y: f64, z: f64| [self.origen[0] + x, self.origen[1] + y, z];
        let capa = |nombre: &str, campos: &[&str], rasgos: Vec<(Geometria, Vec<Valor>)>| Capa {
            nombre: nombre.to_owned(),
            sistema: sistema.clone(),
            con_cota: true,
            campos: campos.iter().map(|c| (*c).to_owned()).collect(),
            rasgos: (rasgos.into_iter())
                .map(|(geometria, valores)| Rasgo { geometria, valores })
                .collect(),
        };
        let t = |s: &str| {
            if s.is_empty() {
                Valor::Nada
            } else {
                Valor::Texto(s.to_owned())
            }
        };
        let n = Valor::Numero;
        let poligono = |borde: Vec<Lugar>| {
            Geometria::Poligonos(vec![Poligono {
                borde,
                huecos: Vec::new(),
            }])
        };
        let trazos = |clase: Clase| {
            (self.lineas.iter().zip(&self.trazos))
                .filter(move |(l, _)| l.clase == clase && l.tipo != Tipo::SoloVista)
                .map(|(_, t)| t.iter().map(|(_, p)| en(p.x, p.y, p.z)).collect::<Vec<_>>())
        };
        let cerradas = |clase| {
            (trazos(clase).filter(|v| v.len() > 2))
                .map(|v| (poligono(v), Vec::new()))
                .collect()
        };
        let pies = (self.pies.iter())
            .filter_map(|(s, corte)| {
                let v: Option<Vec<_>> = (s.iter())
                    .map(|[x, y]| Some(en(*x, *y, self.tin.cota(*x, *y)?)))
                    .collect();
                Some((
                    Geometria::Lineas(vec![v?]),
                    vec![t(if *corte { "corte" } else { "relleno" })],
                ))
            })
            .collect();
        let v = vec![
            capa(
                "Puntos",
                &["nombre", "codigo", "cota"],
                (self.fichas.iter().zip(&self.usado))
                    .filter(|(_, u)| **u)
                    .map(|(p, _)| {
                        let lugar = [p.este, p.norte, p.cota];
                        (
                            Geometria::Puntos(vec![lugar]),
                            vec![t(&p.nombre), t(&p.codigo), n(p.cota)],
                        )
                    })
                    .collect(),
            ),
            capa(
                "Curvas de nivel",
                &["cota", "maestra"],
                (self.curvas.iter())
                    .flat_map(|c| {
                        let datos = vec![n(c.cota), t(if c.maestra { "sí" } else { "no" })];
                        c.lineas.iter().map(move |l| {
                            let v = l.iter().map(|[x, y]| en(*x, *y, c.cota)).collect();
                            (Geometria::Lineas(vec![v]), datos.clone())
                        })
                    })
                    .collect(),
            ),
            capa(
                "Breaklines",
                &[],
                (trazos(Clase::Breakline).filter(|v| v.len() > 1))
                    .map(|v| (Geometria::Lineas(vec![v]), Vec::new()))
                    .collect(),
            ),
            capa("Contornos", &[], cerradas(Clase::Contorno)),
            capa("Huecos", &[], cerradas(Clase::Hueco)),
            capa(
                "Plataformas",
                &["nombre"],
                (self.plataformas.iter())
                    .map(|o| {
                        let v = &o.forma.vertices;
                        let v = v.iter().map(|[x, y]| en(*x, *y, o.forma.cota_en([*x, *y]))).collect();
                        (poligono(v), vec![t(&o.nombre)])
                    })
                    .collect(),
            ),
            capa("Pies de talud", &["clase"], pies),
            capa(
                "Ejes",
                &["nombre", "largo"],
                (self.trazados.iter().zip(&self.ejes))
                    .map(|(r, e)| {
                        let v = (r.linea.iter())
                            .map(|[x, y]| {
                                let z = r.eje.proyectar([*x, *y]).map_or(0.0, |(s, _)| r.altura(s));
                                en(*x, *y, z)
                            })
                            .collect();
                        (Geometria::Lineas(vec![v]), vec![t(&e.nombre), n(r.eje.largo())])
                    })
                    .collect(),
            ),
            Capa {
                con_cota: false,
                ..capa(
                    "Lotes",
                    &["nombre", "superficie", "perimetro"],
                    (self.lotes.nombres.iter().enumerate())
                        .map(|(k, nombre)| {
                            let red = &self.lotes.red;
                            let v = red.poligono(k).into_iter().map(|[x, y]| en(x, y, 0.0)).collect();
                            (poligono(v), vec![t(nombre), n(red.area(k)), n(red.perimetro(k))])
                        })
                        .collect(),
                )
            },
            capa(
                "Tubos",
                &[
                    "red",
                    "clase",
                    "desde",
                    "hasta",
                    "tubo",
                    "largo",
                    "pendiente",
                    "fondo_sale",
                    "fondo_lleg",
                    "caudal_ls",
                ],
                (0..self.redes.len())
                    .flat_map(|k| {
                        let (r, resumen) = (&self.redes[k], self.resumen_de_red(k));
                        (r.tubos.iter().zip(resumen.tubos))
                            .map(|(q, s)| {
                                let punta = |c: usize, z: f64| {
                                    let [x, y] = r.camaras[c].lugar;
                                    en(x, y, z)
                                };
                                let linea = vec![punta(q.desde, q.cotas[0]), punta(q.hasta, q.cotas[1])];
                                let datos = vec![
                                    t(&r.nombre),
                                    t(nombre_de_clase(r.clase)),
                                    t(&s.desde),
                                    t(&s.hasta),
                                    t(&s.medida),
                                    n(s.largo),
                                    n(s.pendiente),
                                    n(q.cotas[0]),
                                    n(q.cotas[1]),
                                    n(s.caudal),
                                ];
                                (Geometria::Lineas(vec![linea]), datos)
                            })
                            .collect::<Vec<_>>()
                    })
                    .collect(),
            ),
            capa(
                "Cámaras",
                &["nombre", "red", "tapa", "fondo", "profundida", "piezas"],
                (0..self.redes.len())
                    .flat_map(|k| {
                        let r = self.resumen_de_red(k);
                        let o = |v: Option<f64>| v.map_or(Valor::Nada, Valor::Numero);
                        (r.camaras.into_iter())
                            .map(|c| {
                                let lugar = [c.este, c.norte, c.fondo.unwrap_or(0.0)];
                                let datos = vec![
                                    t(&c.nombre),
                                    t(&r.nombre),
                                    o(c.tapa),
                                    o(c.fondo),
                                    o(c.profundidad),
                                    t(&c.piezas.join(" + ")),
                                ];
                                (Geometria::Puntos(vec![lugar]), datos)
                            })
                            .collect::<Vec<_>>()
                    })
                    .collect(),
            ),
        ];
        v.into_iter().filter(|c| !c.rasgos.is_empty()).collect()
    }

    /// Un ZIP con un SHP por capa.
    pub fn shp(&self) -> Result<Vec<u8>, String> {
        shp::escribir_zip(&self.capas_gis())
    }

    pub fn geojson(&self) -> Result<Vec<u8>, String> {
        geojson::escribir(&self.capas_en_grados("GeoJSON")?)
    }

    fn capas_en_grados(&self, formato: &str) -> Result<Vec<Capa>, String> {
        if sistema::utm(&self.sistema).is_none() {
            return Err(format!(
                "Un {formato} va en latitud y longitud: elegí primero el sistema de coordenadas del proyecto."
            ));
        }
        let mut capas = self.capas_gis();
        for c in &mut capas {
            c.a_geograficas()?;
        }
        Ok(capas)
    }

    /// Para ver la obra sobre la imagen satelital.
    pub fn kml(&self) -> Result<Vec<u8>, String> {
        let capas = self.capas_en_grados("KML")?;
        let carpetas: Vec<kml::Carpeta> = (capas.iter())
            .map(|c| kml::Carpeta {
                capa: c,
                // Son miles de marcas, y taparían la obra.
                visible: !["Puntos", "Breaklines"].contains(&c.nombre.as_str()),
                rotulos: ["Lotes", "Plataformas"].contains(&c.nombre.as_str()),
                dibujos: (c.rasgos.iter().zip(1..))
                    .map(|(r, i)| (nombre_en_mapa(c, r, i), estilo_en_mapa(c, r)))
                    .collect(),
            })
            .collect();
        kml::escribir(&self.nombre, &carpetas)
    }

    /// Los lotes del proyecto con las parcelas de un SHP, un ZIP, un GeoJSON, un KML o un LandXML.
    pub fn traer_parcelas(&self, ruta: &Path) -> Result<Parcelas, String> {
        let mut avisos = Vec::new();
        let (nombres, bordes): (Vec<String>, Vec<Vec<[f64; 2]>>) = match abrir(ruta)? {
            Some(a) => {
                avisos.extend(a.avisos);
                self.parcelas_de(a.capas, &mut avisos)?
            }
            None => {
                let texto = decodificar(&leer(ruta)?);
                if !landxml::es_landxml(&texto) {
                    return Err(
                        "Las parcelas se traen de un SHP, un ZIP con SHP, un GeoJSON, un KML, un KMZ o un LandXML."
                            .to_owned(),
                    );
                }
                let (v, malas) = landxml_parcelas::leer(&texto)?;
                avisos.extend(malas);
                if v.iter().any(|p| p.con_curvas) {
                    avisos
                        .push("Los lados curvos se reemplazaron por tramos rectos, con 5 mm de diferencia.".to_owned());
                }
                let local = |[norte, este]: [f64; 2]| [este - self.origen[0], norte - self.origen[1]];
                (v.into_iter())
                    .map(|p| (p.nombre, p.borde.into_iter().map(local).collect()))
                    .unzip()
            }
        };
        if bordes.is_empty() {
            avisos.push("El archivo no trae parcelas.".to_owned());
            return Err(avisos.join("\n"));
        }
        if bordes.iter().flatten().flatten().any(|v| v.abs() > 1.0e6) {
            return Err(
                "Las parcelas están a más de mil kilómetros del terreno: el archivo está en otro sistema.".to_owned(),
            );
        }
        let mut lotes = Lotes::clone(&self.lotes);
        let habia = lotes.nombres.len();
        let entraron = lotes.red.agregar_todos(&bordes, VECINO);
        for i in &entraron {
            let base = match nombres[*i].trim() {
                "" => format!("Parcela {}", i + 1),
                n => n.chars().take(40).collect(),
            };
            let mut nombre = base.clone();
            let mut k = 2;
            while lotes.nombres.contains(&nombre) {
                nombre = format!("{base} ({k})");
                k += 1;
            }
            lotes.nombres.push(nombre);
        }
        let faltan = bordes.len() - entraron.len();
        if faltan > 0 {
            let cuales: Vec<String> = (0..bordes.len())
                .filter(|i| !entraron.contains(i))
                .take(5)
                .map(|i| match nombres[i].trim() {
                    "" => format!("la {}", i + 1),
                    n => format!("«{n}»"),
                })
                .collect();
            avisos.push(format!(
                "Quedaron afuera {} de {} parcelas, porque se cruzan o se pisan con otras: {}{}.",
                num(faltan as f64, 0),
                num(bordes.len() as f64, 0),
                cuales.join(", "),
                if faltan > cuales.len() { " y más" } else { "" }
            ));
        }
        if entraron.is_empty() {
            return Err(avisos.join("\n"));
        }
        lotes.revisar()?;
        // Sin nada en común con el terreno, casi seguro el sistema es otro.
        let cerca = (0..2).all(|k| {
            let nuevos = || bordes.iter().flatten().map(|p| p[k]);
            let [a, b] = [nuevos().fold(f64::MAX, f64::min), nuevos().fold(f64::MIN, f64::max)];
            b >= self.esquina[k] && a <= self.esquina[k] + self.extension[k]
        });
        if !cerca {
            avisos.push(
                "Las parcelas quedan fuera del terreno. Revisá que el archivo y el proyecto digan bien en qué sistema \
                 están."
                    .to_owned(),
            );
        }
        Ok(Parcelas {
            cuantas: lotes.nombres.len() - habia,
            lotes,
            avisos,
        })
    }

    #[allow(clippy::type_complexity)] // nombres y bordes
    fn parcelas_de(
        &self,
        mut capas: Vec<Capa>,
        avisos: &mut Vec<String>,
    ) -> Result<(Vec<String>, Vec<Vec<[f64; 2]>>), String> {
        // Un archivo de Solum trae también las plataformas y los contornos.
        if capas.iter().any(|c| c.nombre == "Lotes") {
            capas.retain(|c| c.nombre == "Lotes");
        }
        let destino = sistema::utm(&self.sistema);
        let (mut nombres, mut bordes) = (Vec::new(), Vec::new());
        let mut huecos = 0;
        for mut c in capas {
            let son = c.rasgos.iter().any(|r| matches!(r.geometria, Geometria::Poligonos(_)));
            if !son {
                continue;
            }
            match (&c.sistema, destino) {
                (Sistema::Utm(_) | Sistema::Geografico(_), Some(u)) => c.a_utm(u)?,
                (Sistema::Geografico(_), None) => {
                    return Err(
                        "El archivo está en latitud y longitud: elegí primero el sistema de coordenadas del proyecto."
                            .to_owned(),
                    );
                }
                (Sistema::Utm(u), None) => avisos.push(format!(
                    "El archivo está en {} y el proyecto no dice en cuál está: no se convirtió.",
                    u.nombre()
                )),
                (Sistema::SinDefinir, _) => avisos.push(format!(
                    "«{}» no dice en qué sistema está: se tomó el del proyecto.",
                    c.nombre
                )),
                (Sistema::Otro(s), _) => avisos.push(format!(
                    "«{}» está en un sistema que Solum no conoce ({s}): no se convirtió.",
                    c.nombre
                )),
            }
            let campo = c.campo(&NOMBRE);
            for r in &c.rasgos {
                let Geometria::Poligonos(v) = &r.geometria else {
                    continue;
                };
                for p in v {
                    huecos += p.huecos.len();
                    nombres.push(campo.map_or_else(String::new, |i| r.valores[i].texto()));
                    let local = |q: &Lugar| [q[0] - self.origen[0], q[1] - self.origen[1]];
                    bordes.push(p.borde.iter().map(local).collect());
                }
            }
        }
        if huecos > 0 {
            avisos.push(
                "Hay parcelas con huecos, y un lote de Solum no los lleva: su superficie los incluye.".to_owned(),
            );
        }
        Ok((nombres, bordes))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use anahi_formato::slm::{Fuente, Origen};
    use anahi_geom::Repetidos;

    use super::*;

    fn obra() -> Proyecto {
        let mut p = Proyecto::ejemplo().unwrap();
        let mut l = Lotes::default();
        for (x, nombre) in [(110.0, "Norteña"), (150.0, "B")] {
            l.agregar(&[[x, 120.0], [x + 40.0, 120.0], [x + 40.0, 180.0], [x, 180.0]])
                .unwrap();
            *l.nombres.last_mut().unwrap() = nombre.to_owned();
        }
        p.poner_lotes(l).unwrap();
        p
    }

    fn guardar(nombre: &str, datos: &[u8]) -> std::path::PathBuf {
        let ruta = std::env::temp_dir().join(format!("solum-{}-{nombre}", std::process::id()));
        std::fs::write(&ruta, datos).unwrap();
        ruta
    }

    fn armar(ruta: &Path) -> (Proyecto, Vec<Uso>) {
        let t = Terreno::nuevo(abrir(ruta).unwrap().unwrap()).unwrap();
        let d = t.dibujo();
        let capas = d.capas();
        let usos = t.usos(&capas);
        let traido = t.traer(&d, |c| usos[capas.iter().position(|r| r.capa == c).unwrap()]);
        let fuente = Fuente {
            archivo: "obra.shp".to_owned(),
            original: Vec::new(),
            origen: Origen::Gis,
            sistema_original: None,
            puntos: traido.lectura.puntos.into(),
            caras: Vec::new(),
        };
        let sistema = t.sistema.map_or_else(String::new, anahi_coord::Utm::nombre);
        let p = Proyecto::importado(fuente, Vec::new(), traido.lineas, Repetidos::Promedio, &sistema).unwrap();
        (p, usos)
    }

    #[test]
    fn el_terreno_exportado_vuelve_igual() {
        let p = obra();
        for (nombre, datos, tolera) in [
            ("a.zip", p.shp().unwrap(), 1e-3),
            ("a.geojson", p.geojson().unwrap(), 0.05),
            ("a.kml", p.kml().unwrap(), 0.05),
        ] {
            let ruta = guardar(nombre, &datos);
            let (q, usos) = armar(&ruta);
            std::fs::remove_file(&ruta).unwrap();
            let cuantos = |u: Uso| usos.iter().filter(|v| **v == u).count();
            assert_eq!(
                (cuantos(Uso::Puntos), cuantos(Uso::Breaklines), cuantos(Uso::Curvas)),
                (1, 1, 0)
            );
            assert_eq!(q.sistema, p.sistema);
            // En el borde recto, el décimo de milímetro que redondea un GeoJSON arma triángulos muy finos.
            assert!((q.resumen.area - p.resumen.area).abs() < tolera, "{nombre}");
            for i in 1..12 {
                let [x, y] = [f64::from(i) * 12.0 + 101.0, f64::from(i) * 6.0 + 115.0];
                let lugar = [x + p.origen[0] - q.origen[0], y + p.origen[1] - q.origen[1]];
                let (a, b) = (p.tin.cota(x, y).unwrap(), q.tin.cota(lugar[0], lugar[1]).unwrap());
                assert!((a - b).abs() < 1e-3, "{nombre}: {a} {b}");
            }
            let ficha = |p: &Proyecto| {
                let f = p.fichas.iter().find(|f| f.nombre == "7").unwrap();
                (f.codigo.clone(), (f.cota * 1e3).round())
            };
            assert_eq!(ficha(&q), ficha(&p));
        }
    }

    #[test]
    fn los_lotes_van_y_vuelven() {
        let p = obra();
        let vacio = Proyecto::ejemplo().unwrap();
        for (nombre, datos) in [
            ("b.zip", p.shp().unwrap()),
            ("b.geojson", p.geojson().unwrap()),
            ("b.kml", p.kml().unwrap()),
            ("b.xml", p.landxml(["2026-12-24", "10:00:00"]).into_bytes()),
        ] {
            let ruta = guardar(nombre, &datos);
            let t = vacio.traer_parcelas(&ruta).unwrap();
            assert_eq!((t.cuantas, t.avisos.len()), (2, 0), "{nombre}: {:?}", t.avisos);
            assert_eq!(t.lotes.nombres, p.lotes.nombres);
            for k in 0..2 {
                assert!((t.lotes.red.area(k) - 2400.0).abs() < 0.02);
            }
            // El lindero del medio sigue siendo uno solo.
            assert_eq!(t.lotes.red.vertices.len(), 6);
            // Traerlas otra vez no las duplica.
            let mut q = Proyecto::ejemplo().unwrap();
            q.poner_lotes(t.lotes).unwrap();
            assert!(q.traer_parcelas(&ruta).unwrap_err().contains("2 de 2"));
            std::fs::remove_file(&ruta).unwrap();
        }
    }

    #[test]
    fn curvas_con_la_cota_en_la_tabla() {
        let u = sistema::utm("SIRGAS 2000 / UTM 21S").unwrap();
        let curva = |i: i32| {
            let x = 435_000.0 + f64::from(i) * 10.0;
            Rasgo {
                geometria: Geometria::Lineas(vec![vec![[x, 7.24e6, 0.0], [x, 7.24e6 + 50.0, 0.0]]]),
                valores: vec![Valor::Texto(format!("{},5", 100 + i))],
            }
        };
        let capa = Capa {
            nombre: "relevamiento_5m".to_owned(),
            sistema: Sistema::Utm(u),
            con_cota: false,
            campos: vec!["ELEV".to_owned()],
            rasgos: (0..4).map(curva).collect(),
        };
        let ruta = guardar("c.zip", &shp::escribir_zip(&[capa]).unwrap());
        let (p, usos) = armar(&ruta);
        std::fs::remove_file(&ruta).unwrap();
        assert_eq!(usos, [Uso::Curvas]);
        assert_eq!((p.cota_min, p.cota_max), (100.5, 103.5));
        assert!((p.resumen.area - 1500.0).abs() < 1e-6);
    }

    #[test]
    fn un_poligono_de_google_earth_es_un_lote() {
        let p = obra();
        let u = sistema::utm(&p.sistema).unwrap();
        let grados = |x: f64, y: f64| {
            let g = u
                .a_geografica(anahi_coord::Plana {
                    norte: p.origen[1] + y,
                    este: p.origen[0] + x,
                })
                .unwrap();
            format!("{:.12},{:.12},0", g.longitud, g.latitud)
        };
        let v = [
            [200.0, 120.0],
            [230.0, 120.0],
            [230.0, 160.0],
            [200.0, 160.0],
            [200.0, 120.0],
        ];
        let v = v.map(|[x, y]| grados(x, y)).join(" ");
        let texto = format!(
            "<kml><Document><Folder><name>Obra</name><Placemark><name>Manzana 4</name><Polygon><outerBoundaryIs>\
             <LinearRing><coordinates>{v}</coordinates></LinearRing></outerBoundaryIs></Polygon></Placemark>\
             <GroundOverlay/></Folder></Document></kml>"
        );
        let ruta = guardar("d.kml", texto.as_bytes());
        let t = p.traer_parcelas(&ruta).unwrap();
        assert_eq!((t.cuantas, t.lotes.nombres[2].as_str()), (1, "Manzana 4"));
        // 30 por 40.
        assert!((t.lotes.red.area(2) - 1200.0).abs() < 0.01);
        assert!(t.avisos.len() == 1 && t.avisos[0].contains("imágenes"));
        std::fs::write(&ruta, "<kml><NetworkLink/></kml>").unwrap();
        assert!(abrir(&ruta).unwrap_err().contains("enlaces a otros archivos"));
        std::fs::remove_file(&ruta).unwrap();
        let mut p = p;
        sistema::LOCALES.clone_into(&mut p.sistema);
        assert!(p.kml().unwrap_err().contains("sistema de coordenadas"));
    }
}

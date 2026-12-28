// SPDX-License-Identifier: GPL-3.0-or-later
//! KML 2.2, según la norma OGC 07-147r2, y KMZ, que es un ZIP con un KML adentro.
//!
//! Los lugares van siempre en longitud, latitud WGS 84 y altura en metros sobre el nivel del mar. De la
//! extensión `gx` de Google se leen los recorridos (`gx:Track`).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{Cursor, Read};

use ::zip::ZipArchive;
use anahi_coord::Datum;
use quick_xml::Reader;
use quick_xml::escape::{escape, unescape};
use quick_xml::events::{BytesStart, Event};

use crate::shp::TOPE;
use crate::{Capa, Geometria, Lugar, Poligono, Rasgo, Sistema, Valor, abrir, anillo, area};

/// Una carpeta dentro de otra dentro de otra llenaría la pila.
const NIVELES: usize = 100;
/// Con esto empieza el identificador del punto que solo está para mostrar el nombre de un polígono.
const ROTULO: &str = "solum-rotulo-";
const CIRCULO: &str = "http://maps.google.com/mapfiles/kml/shapes/placemark_circle.png";

#[derive(Clone, Debug, PartialEq)]
pub struct Lectura {
    /// Una por carpeta, y una por clase si la carpeta mezcla puntos, líneas y polígonos.
    pub capas: Vec<Capa>,
    /// Lo que el archivo trae y no se leyó.
    pub avisos: Vec<String>,
}

pub fn es_kmz(datos: &[u8]) -> bool {
    datos.starts_with(b"PK\x03\x04")
}

/// El KML que lleva adentro un KMZ, y cuántos otros hay. La norma pide leer el primero.
pub fn sacar(kmz: &[u8]) -> Result<(Vec<u8>, usize), String> {
    let malo = |e: ::zip::result::ZipError| format!("No pude abrir el KMZ: {e}");
    let mut z = ZipArchive::new(Cursor::new(kmz)).map_err(malo)?;
    let mut primero = None;
    let mut otros = 0;
    for i in 0..z.len() {
        let f = z.by_index(i).map_err(malo)?;
        let nombre = f.name().map_err(malo)?.to_lowercase();
        if !nombre.ends_with(".kml") {
            continue;
        }
        if primero.is_some() {
            otros += 1;
            continue;
        }
        let mut datos = Vec::new();
        f.take(TOPE)
            .read_to_end(&mut datos)
            .map_err(|e| format!("No pude leer {nombre}: {e}"))?;
        if datos.len() as u64 == TOPE {
            return Err("El KMZ es demasiado grande.".to_owned());
        }
        primero = Some(datos);
    }
    primero
        .map(|d| (d, otros))
        .ok_or_else(|| "El KMZ no trae ningún KML.".to_owned())
}

#[derive(Default)]
struct Nodo {
    nombre: String,
    atributos: Vec<(String, String)>,
    texto: String,
    hijos: Vec<Nodo>,
    /// Lugar en el archivo, para decir la línea.
    desde: u64,
}

impl Nodo {
    fn nuevo(e: &BytesStart, desde: u64) -> Self {
        Self {
            nombre: e.local_name().as_ref().to_owned(),
            atributos: (e.attributes().flatten())
                .map(|a| {
                    let v = unescape(&a.value).map_or_else(|_| a.value.to_string(), |s| s.into_owned());
                    (a.key.local_name().as_ref().to_owned(), v)
                })
                .collect(),
            desde,
            ..Self::default()
        }
    }

    fn hijo(&self, nombre: &str) -> Option<&Self> {
        self.hijos.iter().find(|h| h.nombre == nombre)
    }

    fn todos<'a>(&'a self, nombre: &'a str) -> impl Iterator<Item = &'a Self> {
        self.hijos.iter().filter(move |h| h.nombre == nombre)
    }

    fn dato(&self, nombre: &str) -> Option<&str> {
        self.hijo(nombre).map(|h| h.texto.trim()).filter(|s| !s.is_empty())
    }

    fn atributo(&self, nombre: &str) -> Option<&str> {
        (self.atributos.iter()).find_map(|(n, v)| (n == nombre).then_some(v.as_str()))
    }
}

fn linea(texto: &str, desde: u64) -> usize {
    let hasta = usize::try_from(desde).unwrap_or(usize::MAX).min(texto.len());
    1 + texto.as_bytes()[..hasta].iter().filter(|b| **b == b'\n').count()
}

fn arbol(texto: &str) -> Result<Nodo, String> {
    let mut xml = Reader::from_str(texto);
    // Un «&» suelto en un nombre es común en los archivos hechos a mano.
    xml.config_mut().allow_dangling_amp = true;
    let mut pila = vec![Nodo::default()];
    loop {
        let desde = xml.buffer_position();
        let suceso = xml
            .read_event()
            .map_err(|e| format!("El KML está dañado en la línea {}: {e}", linea(texto, desde)))?;
        let Some(ultimo) = pila.last_mut() else { break };
        match suceso {
            Event::Start(e) => {
                if pila.len() > NIVELES {
                    return Err(format!(
                        "El KML tiene demasiadas carpetas una dentro de otra, en la línea {}.",
                        linea(texto, desde)
                    ));
                }
                pila.push(Nodo::nuevo(&e, desde));
            }
            Event::Empty(e) => ultimo.hijos.push(Nodo::nuevo(&e, desde)),
            Event::End(_) => {
                if let Some(n) = pila.pop()
                    && let Some(padre) = pila.last_mut()
                {
                    padre.hijos.push(n);
                }
            }
            Event::Text(t) => ultimo.texto.push_str(&t),
            Event::CData(t) => ultimo.texto.push_str(&t),
            Event::GeneralRef(r) => {
                let crudo = format!("&{};", &*r);
                match unescape(&crudo) {
                    Ok(s) => ultimo.texto.push_str(&s),
                    Err(_) => ultimo.texto.push_str(&crudo),
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if pila.len() > 1 {
        let abierto = pila.pop().unwrap_or_default();
        return Err(format!(
            "El KML está cortado: falta cerrar «{}», de la línea {}.",
            abierto.nombre,
            linea(texto, abierto.desde)
        ));
    }
    Ok(pila.pop().unwrap_or_default())
}

struct Lector<'a> {
    texto: &'a str,
    nombre: &'a str,
    capas: Vec<Capa>,
    sin_leer: BTreeMap<&'static str, usize>,
    /// Dibujos con la altura medida desde el suelo.
    relativos: usize,
    /// Dibujos sin puntos suficientes, con su línea.
    incompletos: Vec<usize>,
}

/// Lo que se va juntando de un mismo dibujo.
#[derive(Default)]
struct Piezas {
    puntos: Vec<Lugar>,
    lineas: Vec<Vec<Lugar>>,
    poligonos: Vec<Poligono>,
    con_cota: bool,
    relativo: bool,
    incompleto: bool,
    modelo: bool,
}

impl Lector<'_> {
    fn malo(&self, n: &Nodo, que: &str) -> String {
        format!("En la línea {} del KML, {que}.", linea(self.texto, n.desde))
    }

    fn lugar(&self, n: &Nodo, partes: &[&str]) -> Result<(Lugar, bool), String> {
        let v: Option<Vec<f64>> = (partes.iter())
            .map(|p| p.trim().parse().ok().filter(|v: &f64| v.is_finite()))
            .collect();
        let (p, con_cota) = match v.as_deref() {
            Some([x, y]) => ([*x, *y, 0.0], false),
            Some([x, y, z]) => ([*x, *y, *z], true),
            _ => return Err(self.malo(n, &format!("no se entiende la coordenada «{}»", partes.join(",")))),
        };
        if p[0].abs() > 180.0 || p[1].abs() > 90.0 {
            let que = format!("longitud {}, latitud {} no es un lugar de la Tierra", p[0], p[1]);
            return Err(self.malo(n, &que));
        }
        Ok((p, con_cota))
    }

    /// Los lugares de `coordinates`: van separados por espacios, y sus números, por comas.
    fn coordenadas(&self, n: &Nodo, z: &mut Piezas) -> Result<Vec<Lugar>, String> {
        let Some(c) = n.hijo("coordinates") else {
            return Ok(Vec::new());
        };
        let mut grupos: Vec<String> = Vec::new();
        for t in c.texto.split_whitespace() {
            // La norma no deja poner espacios junto a las comas, pero hay programas que los ponen.
            match grupos.last_mut() {
                Some(g) if g.ends_with(',') || t.starts_with(',') => g.push_str(t),
                _ => grupos.push(t.to_owned()),
            }
        }
        let relativo = es_relativo(n);
        (grupos.iter())
            .map(|g| {
                let partes: Vec<&str> = g.split(',').collect();
                self.lugar(c, &partes).map(|p| z.anotar(p, relativo))
            })
            .collect()
    }

    fn geometria(&mut self, n: &Nodo, z: &mut Piezas) -> Result<(), String> {
        match n.nombre.as_str() {
            "Point" if n.atributo("id").is_some_and(|i| i.starts_with(ROTULO)) => {}
            "Point" => match self.coordenadas(n, z)?[..] {
                [] => z.incompleto = true,
                [p] => z.puntos.push(p),
                _ => return Err(self.malo(n, "un punto trae más de una coordenada")),
            },
            "LineString" | "LinearRing" => {
                let v = self.coordenadas(n, z)?;
                z.linea(v);
            }
            "Track" => {
                let relativo = es_relativo(n);
                let mut v = Vec::new();
                for c in n.todos("coord") {
                    let partes: Vec<&str> = c.texto.split_whitespace().collect();
                    // Un recorrido puede tener momentos sin lugar.
                    if !partes.is_empty() {
                        v.push(z.anotar(self.lugar(c, &partes)?, relativo));
                    }
                }
                z.linea(v);
            }
            "Polygon" => {
                let relativo = es_relativo(n);
                let mut borde = Vec::new();
                let mut huecos = Vec::new();
                for b in &n.hijos {
                    let exterior = b.nombre == "outerBoundaryIs";
                    if !exterior && b.nombre != "innerBoundaryIs" {
                        continue;
                    }
                    for a in b.todos("LinearRing") {
                        // El modo de la altura lo dice el polígono, no el anillo.
                        let mut suyas = Piezas::default();
                        let mut v = abrir(self.coordenadas(a, &mut suyas)?);
                        if relativo {
                            z.relativo |= v.iter().any(|p| p[2] != 0.0);
                            v.iter_mut().for_each(|p| p[2] = 0.0);
                        } else {
                            z.con_cota |= suyas.con_cota;
                        }
                        if v.len() < 3 {
                            z.incompleto = true;
                        } else if exterior {
                            borde = v;
                        } else {
                            huecos.push(v);
                        }
                    }
                }
                if borde.is_empty() {
                    z.incompleto = true;
                } else {
                    z.poligonos.push(Poligono { borde, huecos });
                }
            }
            "MultiGeometry" | "MultiTrack" => {
                for h in &n.hijos {
                    self.geometria(h, z)?;
                }
            }
            "Model" => {
                z.modelo = true;
                *self.sin_leer.entry("modelos 3D").or_default() += 1;
            }
            _ => {}
        }
        Ok(())
    }

    fn recorrer(&mut self, n: &Nodo, carpeta: &str) -> Result<(), String> {
        for h in &n.hijos {
            match h.nombre.as_str() {
                "kml" | "Document" => self.recorrer(h, carpeta)?,
                "Folder" => self.recorrer(h, h.dato("name").unwrap_or(carpeta))?,
                "Placemark" => self.dibujo(h, carpeta)?,
                "NetworkLink" => *self.sin_leer.entry("enlaces a otros archivos").or_default() += 1,
                "GroundOverlay" | "PhotoOverlay" | "ScreenOverlay" => {
                    *self.sin_leer.entry("imágenes").or_default() += 1;
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn dibujo(&mut self, n: &Nodo, carpeta: &str) -> Result<(), String> {
        let mut z = Piezas::default();
        for h in &n.hijos {
            self.geometria(h, &mut z)?;
        }
        self.relativos += usize::from(z.relativo);
        if z.incompleto || (!z.modelo && z.puntos.is_empty() && z.lineas.is_empty() && z.poligonos.is_empty()) {
            self.incompletos.push(linea(self.texto, n.desde));
        }
        let datos = datos(n);
        let clases = [
            (!z.puntos.is_empty()).then_some(Geometria::Puntos(z.puntos)),
            (!z.lineas.is_empty()).then_some(Geometria::Lineas(z.lineas)),
            (!z.poligonos.is_empty()).then_some(Geometria::Poligonos(z.poligonos)),
        ];
        let k = (self.capas.iter().position(|c| c.nombre == carpeta)).unwrap_or_else(|| {
            self.capas.push(Capa {
                nombre: carpeta.to_owned(),
                sistema: Sistema::Geografico(Datum::Wgs84),
                con_cota: false,
                campos: Vec::new(),
                rasgos: Vec::new(),
            });
            self.capas.len() - 1
        });
        let capa = &mut self.capas[k];
        capa.con_cota |= z.con_cota;
        let mut valores = vec![Valor::Nada; capa.campos.len()];
        for (campo, v) in datos {
            match capa.campos.iter().position(|c| *c == campo) {
                Some(j) => valores[j] = v,
                None => {
                    capa.campos.push(campo);
                    valores.push(v);
                }
            }
        }
        capa.rasgos.extend(clases.into_iter().flatten().map(|geometria| Rasgo {
            geometria,
            valores: valores.clone(),
        }));
        Ok(())
    }
}

impl Piezas {
    fn anotar(&mut self, (mut p, con_cota): (Lugar, bool), relativo: bool) -> Lugar {
        if relativo {
            self.relativo |= p[2] != 0.0;
            p[2] = 0.0;
        } else {
            self.con_cota |= con_cota;
        }
        p
    }

    fn linea(&mut self, v: Vec<Lugar>) {
        if v.len() < 2 {
            self.incompleto = true;
        } else {
            self.lineas.push(v);
        }
    }
}

/// Si la altura se mide desde el suelo o desde el fondo del mar, no es una cota.
///
/// Con `clampToGround` el programa que muestra no la usa, pero muchos GPS la escriben igual y es buena.
fn es_relativo(n: &Nodo) -> bool {
    (n.dato("altitudeMode")).is_some_and(|m| m == "relativeToGround" || m == "relativeToSeaFloor")
}

/// El nombre, la descripción y la tabla de un dibujo.
fn datos(n: &Nodo) -> Vec<(String, Valor)> {
    let mut v: Vec<(String, Valor)> = Vec::new();
    let texto = |s: &str| Valor::Texto(s.to_owned());
    if let Some(s) = n.dato("name") {
        v.push(("nombre".to_owned(), texto(s)));
    }
    if let Some(s) = n.dato("description") {
        // Con formato es una página para leer, y no sirve como código de un punto.
        let campo = if s.contains('<') {
            "descripcion_html"
        } else {
            "descripcion"
        };
        v.push((campo.to_owned(), texto(s)));
    }
    let mut poner = |campo: Option<&str>, s: Option<&str>| {
        let (Some(campo), Some(s)) = (campo, s) else { return };
        let mut libre = campo.to_owned();
        let mut k = 2;
        while v.iter().any(|(c, _)| *c == libre) {
            libre = format!("{campo}_{k}");
            k += 1;
        }
        v.push((libre, texto(s)));
    };
    for e in n.todos("ExtendedData") {
        for d in e.todos("Data") {
            poner(d.atributo("name"), d.dato("value"));
        }
        for d in e.todos("SchemaData").flat_map(|s| s.todos("SimpleData")) {
            poner(d.atributo("name"), Some(d.texto.trim()).filter(|s| !s.is_empty()));
        }
    }
    v
}

/// Una capa con puntos, líneas y polígonos, en tres: cada clase se usa para algo distinto.
fn separar(c: Capa) -> Vec<Capa> {
    let clase = |g: &Geometria| match g {
        Geometria::Nada | Geometria::Puntos(_) => 0,
        Geometria::Lineas(_) => 1,
        Geometria::Poligonos(_) => 2,
    };
    let hay = |k: usize| c.rasgos.iter().any(|r| clase(&r.geometria) == k);
    if (0..3).filter(|k| hay(*k)).count() < 2 {
        return vec![c];
    }
    let mut v: Vec<Capa> = ["puntos", "líneas", "polígonos"]
        .iter()
        .map(|n| Capa {
            nombre: format!("{} ({n})", c.nombre),
            rasgos: Vec::new(),
            sistema: c.sistema.clone(),
            con_cota: c.con_cota,
            campos: c.campos.clone(),
        })
        .collect();
    for r in c.rasgos {
        v[clase(&r.geometria)].rasgos.push(r);
    }
    v.retain(|c| !c.rasgos.is_empty());
    v
}

/// Una capa por carpeta. Lo que no está en ninguna va en una que se llama `nombre`.
pub fn leer(nombre: &str, texto: &str) -> Result<Lectura, String> {
    let raiz = arbol(texto.trim_start_matches('\u{feff}'))?;
    if !(raiz.hijos.iter()).any(|h| ["kml", "Document", "Folder", "Placemark"].contains(&h.nombre.as_str())) {
        return Err("El archivo no es un KML.".to_owned());
    }
    let mut l = Lector {
        texto,
        nombre,
        capas: Vec::new(),
        sin_leer: BTreeMap::new(),
        relativos: 0,
        incompletos: Vec::new(),
    };
    l.recorrer(&raiz, l.nombre)?;
    let mut avisos: Vec<String> = (l.sin_leer.iter())
        .map(|(que, n)| format!("El KML trae {que} que Solum no lee: {n}."))
        .collect();
    if l.relativos > 0 {
        avisos.push(format!(
            "Hay dibujos con la altura medida desde el suelo, que no es una cota: {}. Se leen sin cota.",
            l.relativos
        ));
    }
    if let Some(primera) = l.incompletos.first() {
        avisos.push(format!(
            "Hay dibujos con partes sin puntos suficientes, que no se leen: {}. El primero está en la línea {primera}.",
            l.incompletos.len()
        ));
    }
    for c in &mut l.capas {
        // Un campo que aparece más adelante les falta a los primeros.
        for r in &mut c.rasgos {
            r.valores.resize(c.campos.len(), Valor::Nada);
        }
    }
    Ok(Lectura {
        capas: l.capas.into_iter().flat_map(separar).collect(),
        avisos,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estilo {
    /// Rojo, verde y azul.
    pub color: [u8; 3],
    /// De la línea, en píxeles.
    pub ancho: f64,
    /// Cuánto tapa el relleno de un polígono: de 0, nada, a 255.
    pub relleno: u8,
}

/// Una capa y cómo se ve.
pub struct Carpeta<'a> {
    pub capa: &'a Capa,
    /// Apagada, se prende desde la lista del programa.
    pub visible: bool,
    /// Muestra el nombre adentro de cada polígono.
    pub rotulos: bool,
    /// El nombre y el estilo de cada dibujo.
    pub dibujos: Vec<(String, Estilo)>,
}

/// Un lugar adentro del polígono: el medio del tramo más ancho a la altura de su centro.
fn adentro(p: &Poligono) -> Option<[f64; 2]> {
    let o = p.borde.first()?;
    let n = p.borde.len();
    let mut y = 0.0;
    for i in 0..n {
        let (a, b) = (p.borde[i], p.borde[(i + 1) % n]);
        let cruz = (a[0] - o[0]) * (b[1] - o[1]) - (b[0] - o[0]) * (a[1] - o[1]);
        y += cruz * (a[1] - o[1] + b[1] - o[1]);
    }
    let y = o[1] + y / (6.0 * area(&p.borde));
    let mut cruces = Vec::new();
    for v in std::iter::once(&p.borde).chain(&p.huecos) {
        for i in 0..v.len() {
            let (a, b) = (v[i], v[(i + 1) % v.len()]);
            if (a[1] > y) != (b[1] > y) {
                cruces.push(a[0] + (y - a[1]) * (b[0] - a[0]) / (b[1] - a[1]));
            }
        }
    }
    cruces.sort_by(f64::total_cmp);
    (cruces.chunks_exact(2))
        .max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])))
        .map(|c| [f64::midpoint(c[0], c[1]), y])
}

/// Sin los caracteres de control, que un XML no admite.
fn limpio(s: &str) -> String {
    let s: String = s.chars().filter(|c| !c.is_control()).collect();
    escape(s).into_owned()
}

fn numero(v: f64, decimales: i32) -> f64 {
    let k = 10_f64.powi(decimales);
    // Sumar cero saca el signo de «-0».
    (v * k).round() / k + 0.0
}

/// Todas las carpetas en un archivo. Las capas tienen que estar en longitud y latitud.
///
/// Los dibujos van apoyados en el suelo del programa que los muestra, que no es el del proyecto: a su cota
/// quedarían enterrados o en el aire. La cota va igual en cada coordenada.
pub fn escribir(nombre: &str, carpetas: &[Carpeta]) -> Result<Vec<u8>, String> {
    let mut estilos: Vec<(Estilo, bool)> = Vec::new();
    let mut cuerpo = String::new();
    let mut rotulo = 0;
    for f in carpetas {
        let c = f.capa;
        if !matches!(c.sistema, Sistema::Geografico(_)) {
            return Err("Un KML va en latitud y longitud.".to_owned());
        }
        let visible = u8::from(f.visible);
        // Escribir en un String no falla.
        let _ = writeln!(
            cuerpo,
            "<Folder><name>{}</name><visibility>{visible}</visibility>",
            limpio(&c.nombre)
        );
        let propio = c.campos.iter().position(|n| n == "nombre");
        for (r, (nombre, estilo)) in c.rasgos.iter().zip(&f.dibujos) {
            let de_punto = matches!(r.geometria, Geometria::Puntos(_));
            let k = (estilos.iter().position(|e| *e == (*estilo, de_punto))).unwrap_or_else(|| {
                estilos.push((*estilo, de_punto));
                estilos.len() - 1
            });
            let _ = write!(
                cuerpo,
                "<Placemark><name>{}</name><visibility>{visible}</visibility><styleUrl>#e{k}</styleUrl>",
                limpio(nombre)
            );
            escribir_datos(&mut cuerpo, c, r, propio);
            escribir_geometria(&mut cuerpo, c.con_cota, &r.geometria, f.rotulos, &mut rotulo);
            cuerpo.push_str("</Placemark>\n");
        }
        cuerpo.push_str("</Folder>\n");
    }
    let mut s = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<kml xmlns=\"http://www.opengis.net/kml/2.2\">\n\
         <Document><name>{}</name><open>1</open>\n",
        limpio(nombre)
    );
    for (k, (e, de_punto)) in estilos.iter().enumerate() {
        let [r, g, b] = e.color;
        // El color va al revés: opacidad, azul, verde y rojo.
        let color = format!("{b:02x}{g:02x}{r:02x}");
        // En una línea o un polígono el punto es solo el lugar del nombre.
        let icono = if *de_punto { 0.6 } else { 0.0 };
        let _ = writeln!(
            s,
            "<Style id=\"e{k}\"><IconStyle><color>ff{color}</color><scale>{icono}</scale><Icon><href>{CIRCULO}</href>\
             </Icon></IconStyle><LabelStyle><scale>0.8</scale></LabelStyle><LineStyle><color>ff{color}</color>\
             <width>{}</width></LineStyle><PolyStyle><color>{:02x}{color}</color></PolyStyle></Style>",
            e.ancho, e.relleno
        );
    }
    s.push_str(&cuerpo);
    s.push_str("</Document>\n</kml>\n");
    Ok(s.into_bytes())
}

/// La tabla. El campo del nombre ya va en su lugar.
fn escribir_datos(s: &mut String, c: &Capa, r: &Rasgo, propio: Option<usize>) {
    let datos: Vec<(&String, String)> = (c.campos.iter().zip(&r.valores).enumerate())
        .filter(|(i, (_, v))| Some(*i) != propio && **v != Valor::Nada)
        .map(|(_, (n, v))| match v {
            Valor::Numero(v) => (n, numero(*v, 6).to_string()),
            v => (n, v.texto()),
        })
        .collect();
    if datos.is_empty() {
        return;
    }
    s.push_str("<ExtendedData>");
    for (n, v) in datos {
        let _ = write!(s, "<Data name=\"{}\"><value>{}</value></Data>", limpio(n), limpio(&v));
    }
    s.push_str("</ExtendedData>");
}

fn escribir_geometria(s: &mut String, con_cota: bool, g: &Geometria, rotulos: bool, rotulo: &mut usize) {
    let coordenadas = |v: &[Lugar]| {
        let v: Vec<String> = (v.iter())
            .map(|p| {
                // Una milmillonésima de grado es un décimo de milímetro.
                let [x, y] = [p[0], p[1]].map(|v| numero(v, 9));
                if con_cota {
                    format!("{x},{y},{}", numero(p[2], 4))
                } else {
                    format!("{x},{y}")
                }
            })
            .collect();
        format!("<coordinates>{}</coordinates>", v.join(" "))
    };
    let mut partes: Vec<String> = match g {
        Geometria::Nada => Vec::new(),
        Geometria::Puntos(v) => (v.iter())
            .map(|p| format!("<Point>{}</Point>", coordenadas(&[*p])))
            .collect(),
        Geometria::Lineas(v) => (v.iter())
            .map(|l| format!("<LineString><tessellate>1</tessellate>{}</LineString>", coordenadas(l)))
            .collect(),
        Geometria::Poligonos(v) => (v.iter())
            .map(|p| {
                let lado = |donde: &str, v: &[Lugar], contra_reloj| {
                    let v = coordenadas(&anillo(v, contra_reloj));
                    format!("<{donde}><LinearRing>{v}</LinearRing></{donde}>")
                };
                let huecos: String = p.huecos.iter().map(|h| lado("innerBoundaryIs", h, false)).collect();
                format!(
                    "<Polygon><tessellate>1</tessellate>{}{huecos}</Polygon>",
                    lado("outerBoundaryIs", &p.borde, true)
                )
            })
            .collect(),
    };
    if rotulos
        && let Geometria::Poligonos(v) = g
        && let Some([x, y]) = v.first().and_then(adentro)
    {
        *rotulo += 1;
        partes.push(format!(
            "<Point id=\"{ROTULO}{rotulo}\"><coordinates>{},{}</coordinates></Point>",
            numero(x, 9),
            numero(y, 9)
        ));
    }
    match &partes[..] {
        [una] => s.push_str(una),
        [] => {}
        varias => {
            let _ = write!(s, "<MultiGeometry>{}</MultiGeometry>", varias.concat());
        }
    }
}

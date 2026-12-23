// SPDX-License-Identifier: GPL-3.0-or-later
//! Mediciones crudas de estación total: ángulos, distancias y alturas, antes de ser coordenadas.
//!
//! [`leer`] pasa un GSI (Leica), SDR (Sokkia) o JobXML (Trimble) a un [`Levantamiento`], que no depende
//! de la marca. [`calculo::calcular`] lo convierte en coordenadas. Entre los dos pasos se puede corregir
//! cualquier dato, por ejemplo una altura de prisma, y volver a calcular sin bajar de nuevo el archivo.
//!
//! Unidades: ángulos en grados sexagesimales decimales, en sentido horario; distancias y alturas en metros.

pub mod calculo;
pub mod gsi;
pub mod jobxml;
pub mod sdr;

pub use calculo::{Ajustes, Calculo, calcular};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Formato {
    Gsi,
    Sdr,
    JobXml,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coordenadas {
    pub norte: f64,
    pub este: f64,
    /// `None` si el equipo trabajó en planta.
    pub cota: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origen {
    /// Dato de partida: manda sobre lo medido.
    Ingresado,
    /// Resultado que calculó el equipo: sirve de control y de reemplazo.
    Equipo,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PuntoConocido {
    pub linea: usize,
    pub nombre: String,
    pub coordenadas: Coordenadas,
    pub codigo: String,
    pub origen: Origen,
}

/// Cómo se pasa del círculo horizontal al acimut.
#[derive(Clone, Debug, PartialEq)]
pub enum Orientacion {
    /// El operador orientó el equipo: el círculo ya marca el acimut.
    CirculoOrientado,
    /// Grados que se suman al círculo en directa.
    Correccion(f64),
    /// Visual a un punto de atrás. Lo que falta sale de las coordenadas y de las visuales a ese punto.
    Referencia {
        punto: String,
        acimut: Option<f64>,
        /// Círculo en directa.
        circulo: Option<f64>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Distancia {
    Inclinada(f64),
    Horizontal(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Visual {
    pub linea: usize,
    pub punto: String,
    pub codigo: String,
    /// Círculo horizontal tal como se leyó, sin reducir la inversa.
    pub circulo: Option<f64>,
    /// Ángulo desde el cenit. Más de 180° es posición inversa.
    pub cenital: Option<f64>,
    pub distancia: Option<Distancia>,
    /// Constante de prisma y corrección atmosférica que el archivo deja sin aplicar.
    pub constante_prisma: f64,
    pub ppm: f64,
    pub altura_prisma: Option<f64>,
    /// Posición inversa según el archivo; solo decide si falta el cenital.
    pub inversa: bool,
    /// El equipo ya la llevó de marca a marca y con acimut: no se le aplican alturas ni orientación.
    pub reducida: bool,
    /// Lleva un desplazamiento que no se interpreta, así que solo valen las coordenadas del equipo.
    pub desplazada: bool,
    /// Coordenadas que el equipo calculó para esta visual.
    pub equipo: Option<Coordenadas>,
}

impl Visual {
    pub fn nueva(linea: usize, punto: &str) -> Self {
        Self {
            linea,
            punto: punto.to_owned(),
            codigo: String::new(),
            circulo: None,
            cenital: None,
            distancia: None,
            constante_prisma: 0.0,
            ppm: 0.0,
            altura_prisma: None,
            inversa: false,
            reducida: false,
            desplazada: false,
            equipo: None,
        }
    }
}

/// Un estacionamiento: la misma estaca ocupada dos veces son dos.
#[derive(Clone, Debug, PartialEq)]
pub struct Estacion {
    pub linea: usize,
    pub nombre: String,
    /// `None` si hay que buscarlas entre los puntos conocidos o los ya medidos.
    pub coordenadas: Option<Coordenadas>,
    pub altura_instrumento: Option<f64>,
    pub orientacion: Orientacion,
    /// Factor sobre la distancia inclinada, como el de una estación libre.
    pub factor_distancia: f64,
    /// Factor sobre la distancia horizontal, como el de una proyección.
    pub factor_escala: f64,
    pub visuales: Vec<Visual>,
}

impl Estacion {
    pub fn nueva(linea: usize, nombre: &str) -> Self {
        Self {
            linea,
            nombre: nombre.to_owned(),
            coordenadas: None,
            altura_instrumento: None,
            orientacion: Orientacion::CirculoOrientado,
            factor_distancia: 1.0,
            factor_escala: 1.0,
            visuales: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Levantamiento {
    pub formato: Formato,
    pub estaciones: Vec<Estacion>,
    pub conocidos: Vec<PuntoConocido>,
    /// Línea y motivo de cada dato que no se pudo leer.
    pub errores: Vec<(usize, String)>,
    /// Línea y texto de lo que se leyó con una suposición que conviene revisar.
    pub avisos: Vec<(usize, String)>,
}

impl Levantamiento {
    fn nuevo(formato: Formato) -> Self {
        Self {
            formato,
            estaciones: Vec::new(),
            conocidos: Vec::new(),
            errores: Vec::new(),
            avisos: Vec::new(),
        }
    }
}

/// Reconoce el formato por el contenido, porque las extensiones varían según el programa que bajó los datos.
pub fn reconocer(texto: &str) -> Option<Formato> {
    let primera = texto.lines().find(|l| !l.trim().is_empty())?;
    if primera.starts_with("00NM") {
        Some(Formato::Sdr)
    } else if primera.trim_start().starts_with('<') {
        texto.contains("<JOBFile").then_some(Formato::JobXml)
    } else {
        gsi::es_gsi(primera).then_some(Formato::Gsi)
    }
}

/// Lee cualquiera de los formatos. El texto sale de [`anahi_formato::decodificar`].
pub fn leer(texto: &str) -> Result<Levantamiento, String> {
    let l = match reconocer(texto) {
        Some(Formato::Gsi) => gsi::leer(texto),
        Some(Formato::Sdr) => sdr::leer(texto)?,
        Some(Formato::JobXml) => jobxml::leer(texto)?,
        None => return Err("El archivo no es GSI, SDR ni JobXML.".to_owned()),
    };
    if l.estaciones.is_empty() && l.conocidos.is_empty() && l.errores.is_empty() {
        return Err("El archivo no trae estaciones, visuales ni coordenadas.".to_owned());
    }
    Ok(l)
}

/// Ángulo entre 0 y 360.
pub(crate) fn normalizar(grados: f64) -> f64 {
    let g = grados.rem_euclid(360.0);
    // rem_euclid de un negativo ínfimo redondea a 360.
    if g >= 360.0 { 0.0 } else { g }
}

/// Número finito, o `None` si el campo está vacío. El error es el texto que no se pudo leer.
pub(crate) fn numero(campo: &str) -> Result<Option<f64>, String> {
    let campo = campo.trim();
    if campo.is_empty() {
        return Ok(None);
    }
    match campo.parse::<f64>() {
        Ok(v) if v.is_finite() => Ok(Some(v)),
        _ => Err(format!("«{campo}» no es un número")),
    }
}

/// Los equipos rellenan los números de punto con ceros a la izquierda; el nombre es lo que queda.
pub(crate) fn sin_relleno(nombre: &str) -> String {
    let nombre = nombre.trim();
    let corto = nombre.trim_start_matches('0').trim_start();
    if corto.is_empty() && !nombre.is_empty() {
        "0".to_owned()
    } else {
        corto.to_owned()
    }
}

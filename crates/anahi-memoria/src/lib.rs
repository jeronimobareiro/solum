// SPDX-License-Identifier: GPL-3.0-or-later
//! Memoria de cálculo en PDF.
//!
//! El crate no calcula nada: recibe los resultados en una [`Memoria`] y los dibuja con [`escribir`]. Todo número
//! entra como [`Celda::Numero`], con los decimales que se muestran, así se escribe igual en todo el documento.
//!
//! La fecha, el sistema de coordenadas, los parámetros, los factores y las entradas excluidas son campos propios de la
//! memoria y no capítulos sueltos, para que ningún informe salga sin decirlos.

mod caratula;
pub mod lamina;
mod letra;
mod lienzo;
mod numero;
mod pagina;
mod planta;
mod revision;

pub use letra::Letras;
pub use numero::numero;

/// Un informe completo. [`escribir`] lo pasa a PDF.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Memoria {
    /// Qué documento es: `Memoria de movimiento de tierras`.
    pub titulo: String,
    pub proyecto: String,
    /// Ubicación, comitente, autor, revisión: lo que se sepa, en el orden en que se muestra.
    pub datos: Vec<(String, String)>,
    pub fecha: Fecha,
    /// Sistema de coordenadas, con su datum y zona.
    pub sistema: String,
    /// Programa y versión que hicieron el cálculo.
    pub generador: String,
    /// Texto de la carátula sobre quién responde por el cálculo. Puede ir vacío.
    pub responsabilidad: String,
    /// Método, tolerancias, tamaño de celda: todo lo que cambia el resultado.
    pub parametros: Vec<Dato>,
    pub factores: Vec<Factor>,
    pub excluidas: Vec<Excluida>,
    /// Lo que hay que saber antes de usar los resultados. Van primero y la carátula dice cuántos son.
    pub avisos: Vec<String>,
    pub capitulos: Vec<Capitulo>,
}

/// Momento en que se hizo la memoria, en la hora del lugar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fecha {
    pub anio: u16,
    pub mes: u8,
    pub dia: u8,
    pub hora: u8,
    pub minuto: u8,
    /// Diferencia con UTC en minutos: −180 en Paraguay.
    pub desfase: i16,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Celda {
    Texto(String),
    /// Valor y decimales que se muestran.
    Numero(f64, usize),
}

impl From<&str> for Celda {
    fn from(s: &str) -> Self {
        Self::Texto(s.to_owned())
    }
}

impl From<String> for Celda {
    fn from(s: String) -> Self {
        Self::Texto(s)
    }
}

/// Un valor con su nombre. La unidad puede ir vacía.
#[derive(Clone, Debug, PartialEq)]
pub struct Dato {
    pub nombre: String,
    pub valor: Celda,
    pub unidad: String,
}

/// Factores de un material, como los usa `anahi-proyecto`. `None` si ese factor no se usó.
#[derive(Clone, Debug, PartialEq)]
pub struct Factor {
    pub material: String,
    /// Metros cúbicos sueltos de cada metro cúbico cortado.
    pub esponjamiento: Option<f64>,
    /// Metros cúbicos de corte que pide cada metro cúbico de relleno.
    pub compactacion: Option<f64>,
}

/// Datos de entrada que el cálculo no usó.
#[derive(Clone, Debug, PartialEq)]
pub struct Excluida {
    /// Qué se excluyó: `Puntos`, `Líneas del archivo`.
    pub entrada: String,
    pub cantidad: usize,
    pub motivo: String,
    /// Cuáles son. Puede ir vacío.
    pub detalle: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Capitulo {
    pub titulo: String,
    pub bloques: Vec<Bloque>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Bloque {
    /// Entra en el índice, un nivel por debajo del capítulo.
    Subtitulo(String),
    Parrafo(String),
    Aviso(String),
    Datos(Vec<Dato>),
    Tabla(Tabla),
    Planta(Planta),
    Imagen(Imagen),
}

/// Si no entra en una página sigue en la otra y repite el encabezado.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tabla {
    pub titulo: String,
    pub columnas: Vec<String>,
    pub filas: Vec<Vec<Celda>>,
    /// Última fila, destacada. La suma la trae quien llama.
    pub total: Option<Vec<Celda>>,
    /// Aclaración debajo de la tabla. Puede ir vacía.
    pub nota: String,
}

/// Dibujo en planta, a la mayor escala redonda que entra en la hoja, con el norte hacia arriba.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Planta {
    pub titulo: String,
    /// Va debajo de los trazos.
    pub mapa: Option<Mapa>,
    /// Se dibujan en este orden.
    pub trazos: Vec<Trazo>,
    pub rotulos: Vec<Rotulo>,
}

/// Línea en coordenadas `[este, norte]`, en metros.
#[derive(Clone, Debug, PartialEq)]
pub struct Trazo {
    pub clase: Clase,
    pub puntos: Vec<[f64; 2]>,
    pub cerrado: bool,
}

/// Qué representa un trazo. Decide el color y el nombre en las referencias.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clase {
    Triangulo,
    Curva,
    CurvaMaestra,
    Breakline,
    Contorno,
    Hueco,
    Plataforma,
    PieCorte,
    PieRelleno,
    /// Borde de una banqueta o de una franja.
    Banqueta,
    /// Eje de un camino.
    Eje,
    /// Borde de calzada, banquina o cuneta.
    BordeDeCamino,
    Muro,
    /// Lindero de un lote.
    Lote,
    /// Eje de los tubos de cada red.
    RedCloacal,
    RedPluvial,
    RedDeAgua,
    RedDeIncendio,
    Seccion,
    /// Cada vértice es un punto del levantamiento.
    Punto,
    PuntoExcluido,
}

/// Texto centrado en un lugar de la planta, con el color de su clase.
#[derive(Clone, Debug, PartialEq)]
pub struct Rotulo {
    pub clase: Clase,
    pub en: [f64; 2],
    pub texto: Celda,
    /// Grados en sentido antihorario.
    pub giro: f64,
}

/// Diferencia entre la superficie final y el terreno en los nodos de una grilla: positiva en relleno.
#[derive(Clone, Debug, PartialEq)]
pub struct Mapa {
    /// Nodo del suroeste, `[este, norte]`.
    pub esquina: [f64; 2],
    pub paso: f64,
    pub columnas: usize,
    /// Por filas, de sur a norte. `None` donde no hay dato.
    pub dz: Vec<Option<f64>>,
    /// Diferencia en metros que lleva el color pleno.
    pub tope: f64,
}

/// Imagen de 8 bits por canal: rojo, verde, azul y opacidad, por filas desde arriba.
#[derive(Clone, Debug, PartialEq)]
pub struct Imagen {
    pub titulo: String,
    pub ancho: u32,
    pub alto: u32,
    pub rgba: Vec<u8>,
}

/// El PDF de la memoria, en A4. Si falta algo o un número no es válido dice qué es y dónde está.
pub fn escribir(m: &Memoria, letras: &Letras) -> Result<Vec<u8>, String> {
    revision::revisar(m)?;
    let ficha = lienzo::Ficha {
        titulo: format!("{} · {}", m.proyecto, m.titulo),
        generador: m.generador.clone(),
        fecha: m.fecha,
    };
    pagina::armar(m, letras)?.pdf(&ficha, letras)
}

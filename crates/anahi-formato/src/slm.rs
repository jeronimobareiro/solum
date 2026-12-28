// SPDX-License-Identifier: GPL-3.0-or-later
//! Proyecto `.slm`: un ZIP con manifiesto JSON y módulos versionados. Ver `docs/formato-slm.md`.
//!
//! Se guarda lo que la persona aportó o decidió. Triángulos, curvas y volúmenes se recalculan
//! al abrir, así que un archivo nunca trae un resultado que no corresponda a sus datos.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read, Write};
use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::PuntoLeido;
use crate::texto::{Ajuste, Longitud, Separador, columnas_a_letras, columnas_de_letras};

const FORMATO: &str = "solum.proyecto";
const MIMETYPE: &str = "application/x-solum-proyecto";
const ESQUEMA: u32 = 1;
/// Módulos que esta versión entiende y hasta qué versión de cada uno.
const PROPIOS: [(&str, u32); 8] = [
    ("proyecto", 1),
    ("fuentes", 5),
    ("terreno", 3),
    ("explanacion", 3),
    ("comparacion", 5),
    ("ejes", 1),
    ("lotes", 1),
    ("redes", 2),
];
/// Tope de lo que se descomprime: un archivo hostil de pocos KB puede declarar terabytes.
const TOPE: u64 = 1 << 30;

/// De qué clase de archivo salió una fuente.
#[derive(Clone, Debug, PartialEq)]
pub enum Origen {
    Texto(Ajuste),
    LandXml,
    Dxf,
    /// Ángulos y distancias de una estación total.
    Medicion {
        /// Lo que se corrigió a mano antes de calcular, una por línea.
        correcciones: Vec<String>,
    },
    /// Nube de puntos aligerada. El original no se guarda, porque puede pesar gigabytes: en su lugar va
    /// una ficha en JSON.
    Nube,
    /// Grilla de alturas, recortada y con los nodos elegidos. Lleva una ficha igual que la nube.
    Grilla,
    /// Capas de un SHP, de un GeoJSON o de un KML.
    Gis,
}

/// Archivo importado, con sus bytes y lo que se leyó de él.
#[derive(Clone, Debug, PartialEq)]
pub struct Fuente {
    pub archivo: String,
    pub original: Vec<u8>,
    pub origen: Origen,
    /// Sistema en que venía, si los puntos se convirtieron al del proyecto.
    pub sistema_original: Option<String>,
    pub puntos: Arc<Vec<PuntoLeido>>,
    /// Triángulos, si el archivo trae una superficie ya hecha.
    pub caras: Vec<[usize; 3]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Superficie {
    pub nombre: String,
    /// `promedio`, `primero`, `ultimo`, `minima` o `maxima`.
    pub duplicados: String,
    pub lado_maximo: Option<f64>,
    pub equidistancia: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plataforma {
    pub nombre: String,
    /// Norte y este de cada vértice. El último se une con el primero.
    pub vertices: Vec<[f64; 2]>,
    pub cota: f64,
    /// Horizontal:vertical.
    pub talud_corte: f64,
    pub talud_relleno: f64,
    /// Lo que sigue, desde la versión 3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caida: Option<Caida>,
    /// Lo que cada vértice está por encima de `cota`, si cada uno tiene la suya.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub desniveles: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub franjas: Vec<Franja>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub banqueta_corte: Option<Banqueta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub banqueta_relleno: Option<Banqueta>,
}

impl Plataforma {
    fn es_simple(&self) -> bool {
        self.caida.is_none()
            && self.desniveles.is_empty()
            && self.franjas.is_empty()
            && self.banqueta_corte.is_none()
            && self.banqueta_relleno.is_none()
    }
}

/// Pendiente de una plataforma: tangente, y hacia dónde baja, en grados desde el norte.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Caida {
    pub pendiente: f64,
    pub acimut: f64,
}

/// Escalón horizontal cada tantos metros de altura de un talud.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Banqueta {
    pub cada: f64,
    pub ancho: f64,
}

/// Obra que rodea una plataforma antes de los taludes, de adentro hacia afuera.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Franja {
    HastaCota { cota: f64, talud: f64 },
    Desnivel { sube: f64, talud: f64 },
    Ancho { ancho: f64, pendiente: f64 },
}

/// Eje de un camino, un canal o una zanja, con lo que se dibuja y se mide a lo largo de él.
///
/// Lo que se ubica a lo largo del eje va por distancia desde el comienzo y no por progresiva: así
/// cambiar la numeración no mueve nada.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Eje {
    pub nombre: String,
    pub vertices: Vec<VerticeDeEje>,
    /// Progresiva del comienzo.
    #[serde(default)]
    pub inicio: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ecuaciones: Vec<Ecuacion>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rasante: Vec<VerticeDeRasante>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bordes: Vec<Borde>,
    pub secciones: Secciones,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tipo: Option<SeccionTipo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diseno: Option<Diseno>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peralte: Option<Peralte>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sobreancho: Option<Sobreancho>,
    #[serde(default, skip_serializing_if = "Guias::vacias")]
    pub guias: Guias,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acarreo: Option<Acarreo>,
}

/// Líneas que sigue el borde de la calzada, en norte y este. Son una copia: borrar la línea de donde salieron
/// no cambia el camino.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Guias {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub izquierda: Vec<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub derecha: Vec<[f64; 2]>,
}

impl Guias {
    pub fn vacias(&self) -> bool {
        self.izquierda.is_empty() && self.derecha.is_empty()
    }
}

/// Cómo se reparte la tierra a lo largo del eje, en el diagrama de masas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Acarreo {
    /// Línea de compensación, en m³. Si falta, la que pide menos transporte.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linea: Option<f64>,
    /// Distancia que no se paga aparte.
    #[serde(default)]
    pub libre: f64,
}

/// Cuánto se ensancha la calzada en las curvas, según la tabla.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sobreancho {
    /// En km/h.
    pub velocidad: f64,
    /// En cuánto se gana antes de cada arco. Si la clotoide es más corta, en la clotoide.
    pub largo: f64,
}

/// Cómo se inclina la calzada en las curvas.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Peralte {
    pub red: Red,
    /// Pendiente del borde de la calzada respecto del eje, mientras gira. Tangente.
    pub borde: f64,
    /// Parte del peralte que se da en la recta si la curva no tiene clotoide.
    pub en_recta: f64,
}

/// Qué tabla da el peralte de cada radio.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Red {
    /// Red secundaria y terciaria.
    Caminos,
    /// Red primaria.
    Carreteras,
}

/// Lo que el eje tiene que cumplir. Los límites van escritos acá, no solo el nombre de la norma, para que el
/// proyecto diga siempre contra qué se controló. Lo que falta no se controla.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Diseno {
    /// De dónde salen los límites. Vacío si se escribieron a mano.
    pub norma: String,
    /// km/h.
    pub velocidad: f64,
    pub radio: Option<f64>,
    /// Largo mínimo de cada clotoide.
    pub clotoide: Option<f64>,
    /// Parámetro A mínimo de cada clotoide.
    pub clotoide_a: Option<f64>,
    /// A entre un tercio del radio y el radio, y medio metro de retranqueo en los radios holgados.
    pub guiado_optico: bool,
    /// Desde este radio no hace falta clotoide.
    pub radio_sin_clotoide: Option<f64>,
    /// Tangentes.
    pub pendiente_maxima: Option<f64>,
    pub pendiente_minima: Option<f64>,
    /// Metros por cada 1 % de cambio de pendiente.
    pub k_convexa: Option<f64>,
    pub k_concava: Option<f64>,
    /// Largo mínimo de cada curva vertical.
    pub curva_vertical: Option<f64>,
    pub peralte_maximo: Option<f64>,
    /// Pendiente máxima del borde mientras la calzada gira.
    pub borde_maximo: Option<f64>,
    /// Largo mínimo con el peralte completo.
    pub completo_minimo: Option<f64>,
    /// Pendiente de la rasante combinada con el peralte.
    pub linea_maxima: Option<f64>,
    /// Distancia de frenado en horizontal, para controlar la visibilidad en las curvas.
    pub frenado: Option<f64>,
    /// Fricción con que se calculó, para corregir la distancia por la pendiente.
    pub friccion: Option<f64>,
}

impl Diseno {
    fn limites(&self) -> [Option<f64>; 15] {
        [
            self.radio,
            self.clotoide,
            self.clotoide_a,
            self.radio_sin_clotoide,
            self.pendiente_maxima,
            self.pendiente_minima,
            self.k_convexa,
            self.k_concava,
            self.curva_vertical,
            self.peralte_maximo,
            self.borde_maximo,
            self.completo_minimo,
            self.linea_maxima,
            self.frenado,
            self.friccion,
        ]
    }
}

/// Otra inclinación para los taludes que no pasan de una altura.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TaludBajo {
    pub hasta: f64,
    /// Horizontal:vertical.
    pub talud: f64,
}

/// Lo que se construye a lo largo del eje, a la cota de la rasante.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SeccionTipo {
    /// Del eje hacia afuera.
    pub izquierda: Vec<Parte>,
    pub derecha: Vec<Parte>,
    /// Horizontal:vertical.
    pub talud_corte: f64,
    pub talud_relleno: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corte_bajo: Option<TaludBajo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relleno_bajo: Option<TaludBajo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub banqueta_corte: Option<Banqueta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub banqueta_relleno: Option<Banqueta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub muro_corte: Option<Muro>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub muro_relleno: Option<Muro>,
    /// Los taludes llegan al terreno natural aunque haya una plataforma en el medio.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub al_natural: bool,
    /// De arriba hacia abajo.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capas: Vec<Capa>,
}

/// Muro donde el talud pasaría de una distancia al eje.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Muro {
    pub limite: f64,
    /// Horizontal:vertical.
    pub cara: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Parte {
    pub nombre: String,
    pub ancho: f64,
    /// Tangente hacia afuera: −0,02 baja 2 %.
    pub pendiente: f64,
    /// Lleva las capas del paquete estructural.
    pub paquete: bool,
    /// Solo donde ese lado queda en corte, como una cuneta.
    pub solo_corte: bool,
    /// Gira con el peralte.
    #[serde(default)]
    pub gira: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Capa {
    pub nombre: String,
    pub espesor: f64,
}

/// Donde se cortan las dos rectas que une una curva.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct VerticeDeEje {
    pub norte: f64,
    pub este: f64,
    /// Cero es un quiebre sin curva.
    #[serde(default)]
    pub radio: f64,
    /// Largo de la clotoide de entrada y de la de salida.
    #[serde(default)]
    pub clotoides: [f64; 2],
    /// Tangente. Si falta, el que da la tabla del peralte del eje.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peralte: Option<f64>,
    /// Si falta, el que da la tabla para el radio, la velocidad y el ancho de la calzada.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sobreancho: Option<f64>,
}

/// En el lugar que se leía `atras`, la progresiva sigue desde `adelante`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ecuacion {
    pub atras: f64,
    pub adelante: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct VerticeDeRasante {
    pub distancia: f64,
    pub cota: f64,
    /// Largo de la curva vertical.
    #[serde(default)]
    pub largo: f64,
}

/// Línea que acompaña al eje. A la derecha, el desvío es positivo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Borde {
    pub desvio: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ensanches: Vec<Ensanche>,
}

/// Entre `desde` y `hasta` el borde se aparta `ancho` metros más. Llega a eso en `transicion` metros,
/// antes y después.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ensanche {
    pub desde: f64,
    pub hasta: f64,
    pub ancho: f64,
    pub transicion: f64,
}

/// Cada cuánto se corta y cuánto se ve a cada lado.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Secciones {
    pub cada: f64,
    pub izquierda: f64,
    pub derecha: f64,
}

impl Eje {
    fn vale(&self) -> bool {
        let numeros = (self.vertices.iter()).flat_map(|v| [v.norte, v.este, v.radio, v.clotoides[0], v.clotoides[1]]);
        let bordes = self.bordes.iter().flat_map(|b| {
            let ensanches = b
                .ensanches
                .iter()
                .flat_map(|e| [e.desde, e.hasta, e.ancho, e.transicion]);
            ensanches.chain([b.desvio])
        });
        let s = self.secciones;
        let tipo_vale = self.tipo.iter().all(|t| {
            let positivo = |v: f64| v.is_finite() && v > 0.0;
            let partes = t.izquierda.iter().chain(&t.derecha);
            positivo(t.talud_corte)
                && positivo(t.talud_relleno)
                && partes
                    .into_iter()
                    .all(|p| p.ancho.is_finite() && p.ancho >= 0.0 && p.pendiente.is_finite())
                && t.capas.iter().all(|c| c.espesor.is_finite() && c.espesor >= 0.0)
        });
        let diseno_vale = (self.diseno.iter()).all(|d| {
            let mut limites = d.limites().into_iter().flatten().chain([d.velocidad]);
            limites.all(|v| v.is_finite() && v >= 0.0)
        });
        let peralte_vale = (self.peralte.iter())
            .all(|p| p.borde > 0.0 && p.borde.is_finite() && (0.0..=1.0).contains(&p.en_recta))
            && (self.vertices.iter().filter_map(|v| v.peralte)).all(|e| (0.0..=1.0).contains(&e));
        let sobreancho_vale = (self.sobreancho.iter())
            .all(|s| s.velocidad.is_finite() && s.velocidad >= 0.0 && s.largo.is_finite() && s.largo > 0.0)
            && (self.vertices.iter().filter_map(|v| v.sobreancho)).all(|a| (0.0..=20.0).contains(&a));
        tipo_vale
            && diseno_vale
            && sobreancho_vale
            && peralte_vale
            && numeros
                .chain(self.ecuaciones.iter().flat_map(|e| [e.atras, e.adelante]))
                .chain(self.rasante.iter().flat_map(|r| [r.distancia, r.cota, r.largo]))
                .chain(bordes)
                .chain(
                    [&self.guias.izquierda, &self.guias.derecha]
                        .into_iter()
                        .flatten()
                        .flatten()
                        .copied(),
                )
                .chain([self.inicio, s.cada, s.izquierda, s.derecha])
                .all(f64::is_finite)
    }
}

/// Cómo cambia de volumen la tierra al moverla. Los dos multiplican.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Factores {
    /// Volumen suelto de cada m³ cortado: es lo que se carga en camiones.
    pub esponjamiento: f64,
    /// Corte, medido en el terreno, que pide cada m³ de relleno compactado.
    pub compactacion: f64,
}

impl Default for Factores {
    fn default() -> Self {
        Self {
            esponjamiento: 1.0,
            compactacion: 1.0,
        }
    }
}

/// Plataforma de la versión 1 del módulo: un rectángulo con los lados al norte y al este.
#[derive(Deserialize)]
struct Rectangulo {
    nombre: String,
    norte: f64,
    este: f64,
    largo: f64,
    ancho: f64,
    cota: f64,
    talud_corte: f64,
    talud_relleno: f64,
}

impl From<Rectangulo> for Plataforma {
    fn from(r: Rectangulo) -> Self {
        let (a, b) = (r.largo / 2.0, r.ancho / 2.0);
        Self {
            vertices: [[-b, -a], [-b, a], [b, a], [b, -a]]
                .map(|[n, e]| [r.norte + n, r.este + e])
                .to_vec(),
            nombre: r.nombre,
            cota: r.cota,
            talud_corte: r.talud_corte,
            talud_relleno: r.talud_relleno,
            caida: None,
            desniveles: Vec::new(),
            franjas: Vec::new(),
            banqueta_corte: None,
            banqueta_relleno: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clase {
    Breakline,
    /// Polígono: el terreno llega hasta ahí.
    Contorno,
    /// Polígono sin terreno adentro, como un edificio.
    Hueco,
}

impl Clase {
    const TODAS: [(Self, &'static str); 3] = [
        (Self::Breakline, "breakline"),
        (Self::Contorno, "contorno"),
        (Self::Hueco, "hueco"),
    ];
}

/// Cómo actúa una línea sobre el terreno.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Tipo {
    /// Una breakline con la cota de sus vértices, o un polígono que recorta.
    #[default]
    Normal,
    /// Breakline que pasa por el punto medido más cercano a cada vértice.
    Proximidad,
    /// Breakline al pie de un muro: del otro lado el terreno está `alto` metros más arriba.
    Muro {
        alto: f64,
        /// El lado alto queda a la izquierda yendo del primer vértice al último.
        izquierda: bool,
    },
    /// Breakline que sigue el terreno tal como está.
    SobreTerreno,
    /// Polígono que solo dice qué se dibuja: no cambia el cálculo.
    SoloVista,
}

impl Tipo {
    fn vale(self, clase: Clase) -> bool {
        match self {
            Self::Normal => true,
            Self::Proximidad | Self::SobreTerreno => clase == Clase::Breakline,
            Self::Muro { alto, .. } => clase == Clase::Breakline && alto.is_finite() && alto > 0.0,
            Self::SoloVista => clase != Clase::Breakline,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertice {
    pub norte: f64,
    pub este: f64,
    /// En contornos y huecos no se usa y va en 0.
    pub cota: f64,
    /// Punto de la fuente del que salió. Si se lo excluye, la línea lo saltea.
    pub punto: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Linea {
    pub clase: Clase,
    pub tipo: Tipo,
    pub vertices: Vec<Vertice>,
}

/// Con qué modelo se pasaron las cotas del GPS a cotas sobre el nivel del mar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Geoide {
    pub modelo: String,
    pub sha256: String,
    /// Lo que se le restó a cada punto de la fuente.
    pub ondulaciones: Vec<f64>,
}

impl Geoide {
    /// Promedio de lo que se restó, sin contar los puntos que no tenían lugar en el modelo.
    pub fn media(&self) -> f64 {
        let v = self.ondulaciones.iter().filter(|n| **n != 0.0);
        v.clone().sum::<f64>() / v.count().max(1) as f64
    }
}

/// Lo que se cambió a mano sobre los puntos importados.
///
/// Un punto se nombra por su lugar: primero los de la fuente y después los agregados.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Edicion {
    pub agregados: Vec<PuntoLeido>,
    /// Desde la versión 3.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub geoide: Option<Geoide>,
    /// Cotas corregidas, en orden de punto.
    pub cotas: Vec<(usize, f64)>,
    /// Lo que se subió o bajó cada punto de la fuente que no tiene una cota corregida.
    pub desplazamiento: f64,
    /// Lados de triángulo elegidos a mano: norte y este de cada punta.
    pub lados: Vec<[[f64; 2]; 2]>,
    /// Puntos que se dejaron de usar al simplificar, en orden.
    pub simplificados: Vec<usize>,
    /// Error vertical que se aceptó al simplificar.
    pub error_simplificado: Option<f64>,
}

/// Contenido de otros programas o de versiones futuras: se conserva sin interpretarlo.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ajeno {
    modulos: BTreeMap<String, Value>,
    miembros: Vec<(String, Vec<u8>)>,
}

/// Otro levantamiento de la misma obra, para medir lo que se movió.
#[derive(Clone, Debug, PartialEq)]
pub struct Comparado {
    pub fuente: Fuente,
    pub excluidos: Vec<usize>,
    pub duplicados: String,
}

/// Lo que la memoria dice de la obra y no sale del cálculo.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Caratula {
    pub obra: String,
    pub ubicacion: String,
    pub comitente: String,
    pub profesional: String,
    pub con_puntos: bool,
    pub laminas: Laminas,
}

/// Cómo se imprimen las láminas. Cero deja que la escala se elija sola.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Laminas {
    pub papel: Papel,
    /// Planta y perfil de un camino: 500 es 1:500.
    pub camino: u32,
    /// Cuántas veces se estira el perfil en vertical.
    pub vertical: u32,
    pub secciones: u32,
    pub tablas: Tablas,
}

/// Qué tablas van en las láminas y en el DXF. Lo que dicen no se guarda: sale del modelo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tablas {
    pub volumenes: bool,
    pub curvas: bool,
    pub materiales: bool,
    pub lotes: bool,
    pub puntos: bool,
}

impl Default for Tablas {
    fn default() -> Self {
        Self {
            volumenes: true,
            curvas: true,
            materiales: true,
            lotes: true,
            // Puede ser más larga que todo lo demás junto.
            puntos: false,
        }
    }
}

impl Tablas {
    pub fn ninguna() -> Self {
        Self {
            volumenes: false,
            curvas: false,
            materiales: false,
            lotes: false,
            puntos: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Papel {
    A4,
    #[default]
    A3,
    A2,
    A1,
    A0,
}

/// Lotes que comparten sus vértices, en norte y este: mover uno mueve a todos los que lo usan.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Lotes {
    pub vertices: Vec<[f64; 2]>,
    pub lotes: Vec<Lote>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lote {
    pub nombre: String,
    /// Lugares en la lista de vértices, en sentido contrario al reloj y sin repetir el primero.
    pub vertices: Vec<usize>,
}

/// Redes de tuberías. Los lugares de las cámaras van en norte y este.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Redes {
    pub redes: Vec<anahi_redes::Red>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Documento {
    /// Sistema de coordenadas, como lo eligió la persona.
    pub sistema: String,
    pub caratula: Caratula,
    pub fuente: Fuente,
    pub edicion: Arc<Edicion>,
    /// Lugar de los puntos que no se usan.
    pub excluidos: Vec<usize>,
    pub lineas: Vec<Linea>,
    pub superficie: Superficie,
    pub plataformas: Vec<Plataforma>,
    pub factores: Factores,
    pub ejes: Vec<Eje>,
    pub lotes: Lotes,
    pub redes: Redes,
    pub comparado: Option<Comparado>,
    pub ajeno: Ajeno,
}

#[derive(Serialize, Deserialize)]
struct Manifiesto {
    formato: String,
    schema_version: u32,
    generador: Value,
    modulos: BTreeMap<String, Value>,
}

#[derive(Serialize, Deserialize)]
struct Modulo {
    version: u32,
    miembros: Vec<String>,
    requerido: bool,
}

#[derive(Serialize, Deserialize)]
struct DatosProyecto {
    sistema: String,
    unidad: String,
    #[serde(default)]
    caratula: Caratula,
}

#[derive(Serialize, Deserialize)]
struct IndiceFuentes {
    fuentes: Vec<DatosFuente>,
}

#[derive(Serialize, Deserialize)]
struct DatosFuente {
    sha256: String,
    archivo: String,
    lectura: LecturaDe,
    puntos: Bloque,
    /// Cantidad de triángulos en `caras.json`. Desde la versión 2.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    caras: Option<usize>,
    /// Desde la versión 3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sistema_original: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct DatosComparado {
    fuente: DatosFuente,
    excluidos: Vec<usize>,
    duplicados: String,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "formato", rename_all = "snake_case")]
enum LecturaDe {
    Texto {
        separador: String,
        decimal_coma: bool,
        encabezado: usize,
        columnas: String,
        /// Falta si el archivo está en metros.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unidad: Option<String>,
    },
    Landxml,
    // Desde la versión 3.
    Dxf,
    Medicion {
        #[serde(default)]
        correcciones: Vec<String>,
    },
    Nube,
    // Desde la versión 4.
    Grilla,
    // Desde la versión 5.
    Gis,
}

/// Bloque binario: columnas seguidas, en little-endian.
#[derive(Serialize, Deserialize)]
struct Bloque {
    tipo: String,
    columnas: Vec<String>,
    cantidad: usize,
    sha256: String,
}

#[derive(Serialize, Deserialize)]
struct Terreno {
    operaciones: Vec<Operacion>,
    lineas: Vec<DatosLinea>,
    superficies: Vec<Superficie>,
    /// Desde la versión 2.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    edicion: Option<Edicion>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
enum Operacion {
    Excluir { fuente: String, puntos: Vec<usize> },
}

#[derive(Serialize, Deserialize)]
struct DatosLinea {
    clase: String,
    /// Desde la versión 3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    detalle: Option<Tipo>,
    vertices: Vec<[f64; 3]>,
    /// Punto de la fuente de cada vértice; falta si ninguno sale de un punto.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    puntos: Vec<Option<usize>>,
}

#[derive(Serialize, Deserialize)]
struct Explanacion {
    plataformas: Vec<Plataforma>,
    factores: Factores,
}

#[derive(Serialize, Deserialize)]
struct DatosEjes {
    ejes: Vec<Eje>,
}

#[derive(Deserialize)]
struct Explanacion1 {
    plataformas: Vec<Rectangulo>,
}

fn huella(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|b| format!("{b:02x}")).collect()
}

/// Nombre y contenido de un miembro del ZIP.
type Miembro = (String, Vec<u8>);

/// Descripción de una fuente y los miembros que van en `carpeta/<sha256>/`.
fn escribir_fuente(f: &Fuente, carpeta: &str) -> Result<(DatosFuente, Vec<Miembro>), String> {
    let id = huella(&f.original);
    let columna = |eje: fn(&PuntoLeido) -> f64| f.puntos.iter().flat_map(move |p| eje(p).to_le_bytes());
    let puntos: Vec<u8> = columna(|p| p.norte)
        .chain(columna(|p| p.este))
        .chain(columna(|p| p.cota))
        .collect();
    let fichas: Vec<(usize, &str, &str)> = f
        .puntos
        .iter()
        .map(|p| (p.linea, p.nombre.as_str(), p.codigo.as_str()))
        .collect();
    let error = |e: serde_json::Error| format!("No pude armar el archivo: {e}");
    let fichas = serde_json::to_vec(&fichas).map_err(error)?;
    let datos = DatosFuente {
        sha256: id.clone(),
        archivo: f.archivo.clone(),
        lectura: match &f.origen {
            Origen::Texto(a) => LecturaDe::Texto {
                separador: a.separador.clave().to_owned(),
                decimal_coma: a.decimal_coma,
                encabezado: a.encabezado,
                columnas: columnas_a_letras(&a.columnas),
                unidad: (a.unidad != Longitud::Metros).then(|| a.unidad.clave().to_owned()),
            },
            Origen::LandXml => LecturaDe::Landxml,
            Origen::Dxf => LecturaDe::Dxf,
            Origen::Medicion { correcciones } => LecturaDe::Medicion {
                correcciones: correcciones.clone(),
            },
            Origen::Nube => LecturaDe::Nube,
            Origen::Grilla => LecturaDe::Grilla,
            Origen::Gis => LecturaDe::Gis,
        },
        puntos: Bloque {
            tipo: "f64".to_owned(),
            columnas: ["norte", "este", "cota"].map(str::to_owned).to_vec(),
            cantidad: f.puntos.len(),
            sha256: huella(&puntos),
        },
        caras: (!f.caras.is_empty()).then_some(f.caras.len()),
        sistema_original: f.sistema_original.clone(),
    };
    let mut miembros = vec![
        (format!("{carpeta}/{id}/original"), f.original.clone()),
        (format!("{carpeta}/{id}/puntos.bin"), puntos),
        (format!("{carpeta}/{id}/fichas.json"), fichas),
    ];
    if !f.caras.is_empty() {
        let caras = serde_json::to_vec(&f.caras).map_err(error)?;
        miembros.push((format!("{carpeta}/{id}/caras.json"), caras));
    }
    Ok((datos, miembros))
}

/// Escribe el documento completo en memoria.
pub fn escribir(d: &Documento) -> Result<Vec<u8>, String> {
    let error = |e: &dyn std::fmt::Display| format!("No pude armar el archivo: {e}");
    let json = |v: serde_json::Result<Vec<u8>>| v.map_err(|e| error(&e));
    let (datos, miembros_fuente) = escribir_fuente(&d.fuente, "fuentes")?;
    let id = datos.sha256.clone();
    let indice = IndiceFuentes { fuentes: vec![datos] };
    let terreno = Terreno {
        operaciones: if d.excluidos.is_empty() {
            Vec::new()
        } else {
            vec![Operacion::Excluir {
                fuente: id.clone(),
                puntos: d.excluidos.clone(),
            }]
        },
        lineas: d
            .lineas
            .iter()
            .map(|l| DatosLinea {
                clase: Clase::TODAS
                    .iter()
                    .find(|(c, _)| *c == l.clase)
                    .map_or_else(String::new, |(_, n)| (*n).to_owned()),
                detalle: (l.tipo != Tipo::Normal).then_some(l.tipo),
                vertices: l.vertices.iter().map(|v| [v.norte, v.este, v.cota]).collect(),
                puntos: if l.vertices.iter().any(|v| v.punto.is_some()) {
                    l.vertices.iter().map(|v| v.punto).collect()
                } else {
                    Vec::new()
                },
            })
            .collect(),
        superficies: vec![d.superficie.clone()],
        edicion: (*d.edicion != Edicion::default()).then(|| Edicion::clone(&d.edicion)),
    };
    let modulo = |version: u32, miembros: &[&str]| {
        serde_json::to_value(Modulo {
            version,
            miembros: miembros.iter().map(|m| (*m).to_owned()).collect(),
            // Sin la comparación, los ejes, los lotes o las redes, el proyecto se entiende igual.
            requerido: !["comparacion.json", "ejes.json", "lotes.json", "redes.json"]
                .iter()
                .any(|m| miembros.contains(m)),
        })
        .map_err(|e| error(&e))
    };
    // Una versión anterior de Solum abre lo que no usa nada nuevo.
    let version = |f: &Fuente| match f.origen {
        Origen::Gis => 5,
        Origen::Grilla => 4,
        Origen::Texto(_) | Origen::LandXml if f.sistema_original.is_none() => 1 + u32::from(!f.caras.is_empty()),
        _ => 3,
    };
    let version_terreno = if terreno.lineas.iter().any(|l| l.detalle.is_some()) || d.edicion.geoide.is_some() {
        3
    } else {
        1 + u32::from(terreno.edicion.is_some())
    };
    let mut modulos = d.ajeno.modulos.clone();
    modulos.insert("proyecto".to_owned(), modulo(1, &["proyecto.json"])?);
    modulos.insert(
        "fuentes".to_owned(),
        modulo(version(&d.fuente), &["fuentes.json", "fuentes/"])?,
    );
    modulos.insert("terreno".to_owned(), modulo(version_terreno, &["terreno.json"])?);
    modulos.insert(
        "explanacion".to_owned(),
        modulo(
            2 + u32::from(!d.plataformas.iter().all(Plataforma::es_simple)),
            &["explanacion.json"],
        )?,
    );
    let comparado = match &d.comparado {
        Some(c) => {
            modulos.insert(
                "comparacion".to_owned(),
                modulo(version(&c.fuente), &["comparacion.json", "comparacion/"])?,
            );
            let (fuente, miembros) = escribir_fuente(&c.fuente, "comparacion")?;
            let datos = DatosComparado {
                fuente,
                excluidos: c.excluidos.clone(),
                duplicados: c.duplicados.clone(),
            };
            Some((json(serde_json::to_vec_pretty(&datos))?, miembros))
        }
        None => None,
    };
    if !d.ejes.is_empty() {
        modulos.insert("ejes".to_owned(), modulo(1, &["ejes.json"])?);
    }
    if !d.lotes.lotes.is_empty() {
        modulos.insert("lotes".to_owned(), modulo(1, &["lotes.json"])?);
    }
    if !d.redes.redes.is_empty() {
        // La 2 trae redes a presión, que la versión anterior de Solum no conoce.
        let version = 1 + u32::from(d.redes.redes.iter().any(|r| r.clase.a_presion()));
        modulos.insert("redes".to_owned(), modulo(version, &["redes.json"])?);
    }
    let manifiesto = Manifiesto {
        formato: FORMATO.to_owned(),
        schema_version: ESQUEMA,
        generador: serde_json::json!({"nombre": "Solum", "version": env!("CARGO_PKG_VERSION")}),
        modulos,
    };
    let proyecto = DatosProyecto {
        sistema: d.sistema.clone(),
        unidad: "m".to_owned(),
        caratula: d.caratula.clone(),
    };
    let explanacion = Explanacion {
        plataformas: d.plataformas.clone(),
        factores: d.factores,
    };
    let mut miembros = vec![
        ("solum.json".to_owned(), json(serde_json::to_vec_pretty(&manifiesto))?),
        ("proyecto.json".to_owned(), json(serde_json::to_vec_pretty(&proyecto))?),
        ("fuentes.json".to_owned(), json(serde_json::to_vec_pretty(&indice))?),
        ("terreno.json".to_owned(), json(serde_json::to_vec_pretty(&terreno))?),
        (
            "explanacion.json".to_owned(),
            json(serde_json::to_vec_pretty(&explanacion))?,
        ),
    ];
    miembros.extend(miembros_fuente);
    if !d.ejes.is_empty() {
        let ejes = DatosEjes { ejes: d.ejes.clone() };
        miembros.push(("ejes.json".to_owned(), json(serde_json::to_vec_pretty(&ejes))?));
    }
    if !d.lotes.lotes.is_empty() {
        miembros.push(("lotes.json".to_owned(), json(serde_json::to_vec_pretty(&d.lotes))?));
    }
    if !d.redes.redes.is_empty() {
        miembros.push(("redes.json".to_owned(), json(serde_json::to_vec_pretty(&d.redes))?));
    }
    if let Some((datos, suyos)) = comparado {
        miembros.push(("comparacion.json".to_owned(), datos));
        miembros.extend(suyos);
    }
    miembros.extend(d.ajeno.miembros.iter().cloned());

    let mut z = ZipWriter::new(Cursor::new(Vec::new()));
    let crudo = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let comprimido = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    // Primero y sin comprimir: así el tipo se reconoce por los primeros bytes.
    z.start_file("mimetype", crudo).map_err(|e| error(&e))?;
    z.write_all(MIMETYPE.as_bytes()).map_err(|e| error(&e))?;
    for (nombre, datos) in miembros {
        z.start_file(nombre, comprimido).map_err(|e| error(&e))?;
        z.write_all(&datos).map_err(|e| error(&e))?;
    }
    Ok(z.finish().map_err(|e| error(&e))?.into_inner())
}

/// Reemplaza el archivo de una vez: si algo falla a mitad de camino, el anterior queda intacto.
pub fn guardar(ruta: &Path, d: &Documento) -> Result<(), String> {
    // El reemplazo de abajo pisaría igual, según el sistema, un archivo marcado de solo lectura.
    if std::fs::metadata(ruta).is_ok_and(|m| m.permissions().readonly()) {
        return Err(format!(
            "{} es de solo lectura. Guardalo con otro nombre.",
            ruta.display()
        ));
    }
    let datos = escribir(d)?;
    let mut nombre = ruta
        .file_name()
        .ok_or("La ruta no tiene nombre de archivo.")?
        .to_owned();
    nombre.push(format!(".{}.tmp", std::process::id()));
    let temporal = ruta.with_file_name(nombre);
    let escrito = std::fs::File::create(&temporal)
        .and_then(|mut a| a.write_all(&datos).and_then(|()| a.sync_all()))
        .and_then(|()| std::fs::rename(&temporal, ruta));
    escrito.map_err(|e| {
        // El temporal es nuestro; si no se puede borrar, el error que importa es el primero.
        let _ = std::fs::remove_file(&temporal);
        format!("No pude escribir {}: {e}", ruta.display())
    })
}

pub fn abrir(ruta: &Path) -> Result<Documento, String> {
    let datos = std::fs::read(ruta).map_err(|e| format!("No pude leer {}: {e}", ruta.display()))?;
    leer(&datos)
}

fn descomprimir(datos: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut z = ZipArchive::new(Cursor::new(datos))
        .map_err(|_| "El archivo no es un proyecto de Solum o está dañado.".to_owned())?;
    let mut miembros = BTreeMap::new();
    let mut resto = TOPE;
    for i in 0..z.len() {
        let m = z.by_index(i).map_err(|e| format!("El archivo está dañado: {e}"))?;
        let nombre = m
            .name()
            .map_err(|e| format!("El archivo está dañado: {e}"))?
            .into_owned();
        if m.is_dir() {
            continue;
        }
        let sana = !nombre.contains('\\') && nombre.split('/').all(|p| !p.is_empty() && p != "." && p != "..");
        if !sana {
            return Err(format!("El archivo trae una ruta no permitida: «{nombre}»."));
        }
        let mut b = Vec::new();
        // El tamaño declarado puede mentir: el tope se aplica a lo que sale de verdad.
        m.take(resto + 1)
            .read_to_end(&mut b)
            .map_err(|e| format!("El archivo está dañado en «{nombre}»: {e}"))?;
        resto = resto
            .checked_sub(b.len() as u64)
            .ok_or("El proyecto ocupa más de 1 GB descomprimido y no se abre por seguridad.")?;
        if miembros.insert(nombre.clone(), b).is_some() {
            return Err(format!("El archivo trae «{nombre}» dos veces."));
        }
    }
    Ok(miembros)
}

fn sacar(m: &mut BTreeMap<String, Vec<u8>>, nombre: &str) -> Result<Vec<u8>, String> {
    m.remove(nombre)
        .ok_or_else(|| format!("Al archivo le falta «{nombre}»."))
}

fn sacar_json<T: DeserializeOwned>(m: &mut BTreeMap<String, Vec<u8>>, nombre: &str) -> Result<T, String> {
    serde_json::from_slice(&sacar(m, nombre)?).map_err(|e| format!("«{nombre}» está dañado: {e}"))
}

/// Lee un proyecto. Rechaza lo dañado y lo que pide una versión más nueva; nunca abre a medias.
pub fn leer(datos: &[u8]) -> Result<Documento, String> {
    let mut m = descomprimir(datos)?;
    let nueva = "El proyecto se guardó con una versión más nueva de Solum.";
    if !m.contains_key("solum.json") {
        return Err("El archivo no es un proyecto de Solum.".to_owned());
    }
    let manifiesto: Manifiesto = sacar_json(&mut m, "solum.json")?;
    if sacar(&mut m, "mimetype")? != MIMETYPE.as_bytes() || manifiesto.formato != FORMATO {
        return Err("El archivo no es un proyecto de Solum.".to_owned());
    }
    if manifiesto.schema_version > ESQUEMA {
        return Err(nueva.to_owned());
    }
    let mut ajeno = Ajeno::default();
    let mut version_explanacion = 1;
    let (mut hay_comparado, mut hay_ejes, mut hay_lotes, mut hay_redes) = (false, false, false, false);
    for (nombre, v) in manifiesto.modulos {
        let modulo: Modulo =
            serde_json::from_value(v.clone()).map_err(|e| format!("El módulo «{nombre}» está dañado: {e}"))?;
        if let Some((_, hasta)) = PROPIOS.iter().find(|(n, _)| *n == nombre) {
            hay_comparado |= nombre == "comparacion";
            hay_ejes |= nombre == "ejes";
            hay_lotes |= nombre == "lotes";
            hay_redes |= nombre == "redes";
            if nombre == "explanacion" {
                version_explanacion = modulo.version;
            }
            if modulo.version > *hasta {
                return Err(format!("{nueva} Módulo «{nombre}», versión {}.", modulo.version));
            }
        } else if modulo.requerido {
            return Err(format!("{nueva} Usa el módulo «{nombre}», que esta no conoce."));
        } else {
            ajeno.modulos.insert(nombre, v);
        }
    }

    let proyecto: DatosProyecto = sacar_json(&mut m, "proyecto.json")?;
    if proyecto.unidad != "m" {
        return Err(format!(
            "El proyecto está en «{}» y Solum trabaja en metros.",
            proyecto.unidad
        ));
    }
    let indice: IndiceFuentes = sacar_json(&mut m, "fuentes.json")?;
    let [df] = <[DatosFuente; 1]>::try_from(indice.fuentes).map_err(|v| {
        format!(
            "El proyecto trae {} archivos de puntos y esta versión abre uno.",
            v.len()
        )
    })?;
    let id = df.sha256.clone();
    let fuente = leer_fuente(&mut m, df, "fuentes")?;

    let terreno: Terreno = sacar_json(&mut m, "terreno.json")?;
    let edicion = terreno.edicion.unwrap_or_default();
    let cantidad = fuente.puntos.len() + edicion.agregados.len();
    let geoide_valido =
        |g: &Geoide| g.ondulaciones.len() == fuente.puntos.len() && g.ondulaciones.iter().all(|n| n.is_finite());
    if !edicion_valida(&edicion, cantidad) || !edicion.geoide.as_ref().is_none_or(geoide_valido) {
        return Err("Los cambios hechos a mano en el terreno están dañados.".to_owned());
    }
    let mut excluidos = BTreeSet::new();
    for Operacion::Excluir { fuente: de, puntos } in terreno.operaciones {
        if de != id || puntos.iter().any(|i| *i >= cantidad) {
            return Err("El proyecto excluye puntos que no existen.".to_owned());
        }
        excluidos.extend(puntos);
    }
    let [superficie] = <[Superficie; 1]>::try_from(terreno.superficies)
        .map_err(|v| format!("El proyecto trae {} superficies y esta versión abre una.", v.len()))?;
    let mut lineas = Vec::new();
    for l in terreno.lineas {
        let Some((clase, _)) = Clase::TODAS.into_iter().find(|(_, n)| *n == l.clase) else {
            return Err(format!("{nueva} Trae líneas de clase «{}».", l.clase));
        };
        let tipo = l.detalle.unwrap_or_default();
        if !tipo.vale(clase) {
            return Err("El proyecto trae una línea de un tipo que no corresponde.".to_owned());
        }
        let sin_puntos = l.puntos.is_empty();
        if !sin_puntos && l.puntos.len() != l.vertices.len() || l.puntos.iter().flatten().any(|i| *i >= cantidad) {
            return Err("El proyecto trae una línea que usa puntos que no existen.".to_owned());
        }
        let punto = |i: usize| if sin_puntos { None } else { l.puntos[i] };
        lineas.push(Linea {
            clase,
            tipo,
            vertices: l
                .vertices
                .iter()
                .enumerate()
                .map(|(i, [norte, este, cota])| Vertice {
                    norte: *norte,
                    este: *este,
                    cota: *cota,
                    punto: punto(i),
                })
                .collect(),
        });
    }
    let explanacion = if version_explanacion == 1 {
        let vieja: Explanacion1 = sacar_json(&mut m, "explanacion.json")?;
        if vieja.plataformas.iter().any(|r| r.largo.min(r.ancho) <= 0.0) {
            return Err("El proyecto trae una medida que no es válida.".to_owned());
        }
        Explanacion {
            plataformas: vieja.plataformas.into_iter().map(Plataforma::from).collect(),
            factores: Factores::default(),
        }
    } else {
        sacar_json(&mut m, "explanacion.json")?
    };
    let positivo = |v: f64| v.is_finite() && v > 0.0;
    let bien = positivo(superficie.equidistancia)
        && superficie.lado_maximo.is_none_or(positivo)
        && explanacion.plataformas.iter().all(|p| {
            p.vertices.len() >= 3
                && p.vertices.iter().flatten().chain([&p.cota]).all(|v| v.is_finite())
                && (p.desniveles.is_empty() || p.desniveles.len() == p.vertices.len())
                && p.desniveles.iter().all(|z| z.is_finite())
                && positivo(p.talud_corte)
                && positivo(p.talud_relleno)
                && (p.caida.iter()).all(|c| c.acimut.is_finite() && (0.0..=1.0).contains(&c.pendiente))
                && (p.banqueta_corte.iter().chain(&p.banqueta_relleno)).all(|b| positivo(b.cada) && positivo(b.ancho))
                && p.franjas.iter().all(|f| match *f {
                    Franja::HastaCota { cota, talud } => cota.is_finite() && positivo(talud),
                    Franja::Desnivel { sube, talud } => sube.is_finite() && positivo(talud),
                    Franja::Ancho { ancho, pendiente } => ancho.is_finite() && ancho >= 0.0 && pendiente.is_finite(),
                })
        })
        && positivo(explanacion.factores.esponjamiento)
        && positivo(explanacion.factores.compactacion);
    if !bien {
        return Err("El proyecto trae una medida que no es válida.".to_owned());
    }
    let comparado = if hay_comparado {
        let c: DatosComparado = sacar_json(&mut m, "comparacion.json")?;
        let fuente = leer_fuente(&mut m, c.fuente, "comparacion")?;
        if c.excluidos.iter().any(|i| *i >= fuente.puntos.len()) {
            return Err("El proyecto excluye puntos que no existen.".to_owned());
        }
        Some(Comparado {
            fuente,
            excluidos: c.excluidos,
            duplicados: c.duplicados,
        })
    } else {
        None
    };
    let ejes = if hay_ejes {
        sacar_json::<DatosEjes>(&mut m, "ejes.json")?.ejes
    } else {
        Vec::new()
    };
    if !ejes.iter().all(Eje::vale) {
        return Err("El proyecto trae un eje con una medida que no es válida.".to_owned());
    }
    let lotes: Lotes = if hay_lotes {
        sacar_json(&mut m, "lotes.json")?
    } else {
        Lotes::default()
    };
    let redes: Redes = if hay_redes {
        sacar_json(&mut m, "redes.json")?
    } else {
        Redes::default()
    };
    ajeno.miembros = m.into_iter().collect();
    Ok(Documento {
        sistema: proyecto.sistema,
        caratula: proyecto.caratula,
        fuente,
        edicion: Arc::new(edicion),
        excluidos: excluidos.into_iter().collect(),
        lineas,
        superficie,
        plataformas: explanacion.plataformas,
        factores: explanacion.factores,
        ejes,
        lotes,
        redes,
        comparado,
        ajeno,
    })
}

fn edicion_valida(e: &Edicion, cantidad: usize) -> bool {
    e.cotas.is_sorted_by(|a, b| a.0 < b.0)
        && e.cotas.last().is_none_or(|(i, _)| *i < cantidad)
        && e.simplificados.is_sorted_by(|a, b| a < b)
        && e.simplificados.last().is_none_or(|i| *i < cantidad)
        && (e.agregados.iter().flat_map(|p| [p.norte, p.este, p.cota]))
            .chain(e.cotas.iter().map(|(_, z)| *z))
            .chain(e.lados.iter().flatten().flatten().copied())
            .chain([e.desplazamiento, e.error_simplificado.unwrap_or(0.0)])
            .all(f64::is_finite)
}

fn leer_fuente(m: &mut BTreeMap<String, Vec<u8>>, d: DatosFuente, carpeta: &str) -> Result<Fuente, String> {
    let danado = || "Los puntos del proyecto están dañados.".to_owned();
    let original = sacar(m, &format!("{carpeta}/{}/original", d.sha256))?;
    let bloque = sacar(m, &format!("{carpeta}/{}/puntos.bin", d.sha256))?;
    let fichas: Vec<(usize, String, String)> = sacar_json(m, &format!("{carpeta}/{}/fichas.json", d.sha256))?;
    let caras: Vec<[usize; 3]> = match d.caras {
        Some(_) => sacar_json(m, &format!("{carpeta}/{}/caras.json", d.sha256))?,
        None => Vec::new(),
    };
    let n = d.puntos.cantidad;
    if huella(&original) != d.sha256
        || huella(&bloque) != d.puntos.sha256
        || d.puntos.tipo != "f64"
        || d.puntos.columnas != ["norte", "este", "cota"]
        || n.checked_mul(24) != Some(bloque.len())
        || fichas.len() != n
        || caras.len() != d.caras.unwrap_or(0)
        || caras.iter().flatten().any(|i| *i >= n)
    {
        return Err(danado());
    }
    let numeros: Vec<f64> = bloque
        .chunks_exact(8)
        .map(|c| c.try_into().map(f64::from_le_bytes))
        .collect::<Result<_, _>>()
        .map_err(|_| danado())?;
    if numeros.iter().any(|v| !v.is_finite()) {
        return Err(danado());
    }
    let origen = match d.lectura {
        LecturaDe::Landxml => Origen::LandXml,
        LecturaDe::Dxf => Origen::Dxf,
        LecturaDe::Medicion { correcciones } => Origen::Medicion { correcciones },
        LecturaDe::Nube => Origen::Nube,
        LecturaDe::Grilla => Origen::Grilla,
        LecturaDe::Gis => Origen::Gis,
        LecturaDe::Texto {
            separador,
            decimal_coma,
            encabezado,
            columnas,
            unidad,
        } => Origen::Texto(Ajuste {
            separador: Separador::de_clave(&separador).ok_or_else(danado)?,
            decimal_coma,
            encabezado,
            columnas: columnas_de_letras(&columnas).ok_or_else(danado)?,
            unidad: match unidad {
                Some(u) => Longitud::de_clave(&u).ok_or_else(danado)?,
                None => Longitud::Metros,
            },
        }),
    };
    let puntos = fichas
        .into_iter()
        .enumerate()
        .map(|(i, (linea, nombre, codigo))| PuntoLeido {
            linea,
            nombre,
            norte: numeros[i],
            este: numeros[n + i],
            cota: numeros[2 * n + i],
            codigo,
        })
        .collect();
    Ok(Fuente {
        archivo: d.archivo,
        original,
        origen,
        sistema_original: d.sistema_original,
        puntos: Arc::new(puntos),
        caras,
    })
}

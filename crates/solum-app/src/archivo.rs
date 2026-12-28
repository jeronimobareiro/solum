// SPDX-License-Identifier: GPL-3.0-or-later
//! Dónde está guardado el proyecto y si tiene cambios.

use std::path::PathBuf;

use crate::estilo::{NORMAL, SEMI};
use anahi_proyecto::historial::Historial;
use anahi_proyecto::{Estado, Proyecto, fecha};

/// Lo que se quiso hacer y puede esperar a que se guarden los cambios.
pub enum Accion {
    Cerrar,
    /// Sin ruta, se elige en el momento.
    Abrir(Option<PathBuf>),
    Importar(Option<PathBuf>),
    /// Un proyecto nuevo con la superficie final como terreno.
    Terminar,
}

/// Lo que se puede exportar.
#[derive(Clone, Copy)]
pub enum Salidas {
    Memoria,
    Laminas,
    Dxf,
    LandXml,
    Ifc,
    Shp,
    GeoJson,
    Kml,
    Puntos,
    Volumenes,
    Lotes,
    Redes,
    Json,
}

impl Salidas {
    pub const TODAS: [Self; 13] = [
        Self::Memoria,
        Self::Laminas,
        Self::Dxf,
        Self::LandXml,
        Self::Ifc,
        Self::Shp,
        Self::GeoJson,
        Self::Kml,
        Self::Puntos,
        Self::Volumenes,
        Self::Lotes,
        Self::Redes,
        Self::Json,
    ];

    /// Nombre, explicación, extensión y agregado al nombre del archivo.
    fn ficha(self) -> [&'static str; 4] {
        match self {
            Self::Memoria => [
                "Memoria en PDF…",
                "Bases del cálculo, volúmenes y planos a escala, para entregar",
                "pdf",
                " memoria",
            ],
            Self::Laminas => [
                "Láminas en PDF…",
                "Planta general, planta y perfil de los caminos y sus secciones, a escala y con rótulo",
                "pdf",
                " láminas",
            ],
            Self::Dxf => [
                "Plano en DXF…",
                "Curvas, triángulos, plataformas, taludes, ejes, lotes, redes, líneas y puntos, en capas separadas. Las de triángulos y puntos van apagadas",
                "dxf",
                "",
            ],
            Self::LandXml => [
                "LandXML…",
                "Puntos, superficies, capas, lotes, redes y ejes con su rasante y sus secciones, para otros programas",
                "xml",
                "",
            ],
            Self::Ifc => [
                "Modelo IFC…",
                "Terreno, corte y relleno en sólidos, caminos, lotes y redes en 3D y ubicados, para programas BIM",
                "ifc",
                "",
            ],
            Self::Shp => [
                "SHP para GIS…",
                "Puntos, curvas, líneas, plataformas, ejes, lotes y redes, una capa por archivo y todas en un ZIP",
                "zip",
                " SHP",
            ],
            Self::GeoJson => [
                "GeoJSON…",
                "Las mismas capas en latitud y longitud, para mapas en línea y programas GIS",
                "geojson",
                "",
            ],
            Self::Kml => [
                "KML para Google Earth…",
                "La obra sobre la imagen satelital, una carpeta por capa. Los puntos y las breaklines van apagados",
                "kml",
                "",
            ],
            Self::Puntos => ["Puntos en CSV…", "Los puntos en uso, sin redondear", "csv", " puntos"],
            Self::Volumenes => [
                "Volúmenes en CSV…",
                "La tabla de volúmenes, sin redondear",
                "csv",
                " volúmenes",
            ],
            Self::Lotes => [
                "Lotes en CSV…",
                "Superficie, rumbos y distancias de cada lote, sin redondear",
                "csv",
                " lotes",
            ],
            Self::Redes => [
                "Redes en CSV…",
                "Cotas, pendiente, tapada, zanja y caudal de cada tubo, sin redondear",
                "csv",
                " redes",
            ],
            Self::Json => [
                "Resultados en JSON…",
                "Todos los números del proyecto",
                "json",
                " resultados",
            ],
        }
    }

    pub fn nombre(self) -> &'static str {
        self.ficha()[0]
    }

    pub fn ayuda(self) -> &'static str {
        self.ficha()[1]
    }

    pub fn datos(self, p: &mut Proyecto) -> Result<Vec<u8>, String> {
        // Excel solo reconoce los acentos de un CSV si empieza con la marca de UTF-8.
        let csv = |s: String| ("\u{feff}".to_owned() + &s).into_bytes();
        Ok(match self {
            Self::Memoria => {
                let letras = anahi_memoria::Letras::nuevas(NORMAL, SEMI)?;
                anahi_memoria::escribir(&p.memoria(fecha::local()), &letras)?
            }
            Self::Laminas => {
                let letras = anahi_memoria::Letras::nuevas(NORMAL, SEMI)?;
                anahi_memoria::lamina::escribir(&p.laminas(fecha::local())?, &letras)?
            }
            Self::Dxf => p.dxf()?,
            Self::LandXml => {
                let [dia, hora] = fecha::ahora();
                p.landxml([&dia, &hora]).into_bytes()
            }
            Self::Ifc => {
                let [dia, hora] = fecha::ahora();
                p.ifc([&dia, &hora]).into_bytes()
            }
            Self::Shp => p.shp()?,
            Self::GeoJson => p.geojson()?,
            Self::Kml => p.kml()?,
            Self::Puntos => csv(p.csv_puntos()),
            Self::Volumenes => csv(p.csv_volumenes()),
            Self::Lotes if p.lotes.vacio() => return Err("El proyecto no tiene lotes.".to_owned()),
            Self::Lotes => csv(p.csv_lotes()),
            Self::Redes if p.redes.is_empty() => return Err("El proyecto no tiene redes.".to_owned()),
            Self::Redes => csv(p.csv_redes()),
            Self::Json => serde_json::to_vec_pretty(&p.resultados()).map_err(|e| e.to_string())?,
        })
    }
}

pub struct Archivo {
    pub ruta: Option<PathBuf>,
    pub pendiente: Option<Accion>,
    /// Ya se decidió cerrar: la ventana no vuelve a preguntar.
    pub cerrando: bool,
    /// Estado del último guardado; `None` si nunca se guardó.
    en_disco: Option<Estado>,
    pub historial: Historial,
}

impl Archivo {
    /// Proyecto que todavía no tiene nada que perder, como el ejemplo.
    pub fn nuevo(e: Estado) -> Self {
        Self {
            en_disco: Some(e.clone()),
            ..Self::sin_guardar(e)
        }
    }

    pub fn sin_guardar(e: Estado) -> Self {
        Self {
            ruta: None,
            pendiente: None,
            cerrando: false,
            en_disco: None,
            historial: Historial::nuevo(e),
        }
    }

    pub fn de(ruta: PathBuf, e: Estado) -> Self {
        Self {
            ruta: Some(ruta),
            ..Self::nuevo(e)
        }
    }

    pub fn guardado(&mut self, ruta: PathBuf, e: Estado) {
        self.ruta = Some(ruta);
        self.en_disco = Some(e);
    }

    pub fn con_cambios(&self, e: &Estado) -> bool {
        self.en_disco.as_ref() != Some(e)
    }
}

fn dialogo() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter("Proyecto de Solum", &["slm"])
}

pub fn elegir_proyecto() -> Option<PathBuf> {
    dialogo().set_title("Abrir proyecto").pick_file()
}

pub fn elegir_ejes() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Traer ejes")
        .add_filter("LandXML", &["xml", "landxml"])
        .add_filter("Todos los archivos", &["*"])
        .pick_file()
}

pub fn elegir_redes() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Traer redes")
        .add_filter("LandXML", &["xml", "landxml"])
        .add_filter("Todos los archivos", &["*"])
        .pick_file()
}

pub fn elegir_parcelas() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Traer lotes")
        .add_filter(
            "SHP, GeoJSON, KML y LandXML",
            &["shp", "zip", "geojson", "json", "kml", "kmz", "xml", "landxml"],
        )
        .add_filter("Todos los archivos", &["*"])
        .pick_file()
}

pub fn elegir_destino(nombre: &str) -> Option<PathBuf> {
    // El nombre puede venir del archivo de puntos: sin su extensión.
    let base = std::path::Path::new(nombre).file_stem()?.to_string_lossy().into_owned();
    let mut ruta = dialogo()
        .set_title("Guardar proyecto")
        .set_file_name(format!("{base}.slm"))
        .save_file()?;
    if !ruta.extension().is_some_and(|e| e.eq_ignore_ascii_case("slm")) {
        // Agrega y no reemplaza: «loteo v1.2» no puede volverse «loteo v1.slm».
        ruta.as_mut_os_string().push(".slm");
    }
    Some(ruta)
}

pub fn elegir_salida(nombre: &str, s: Salidas) -> Option<PathBuf> {
    let [_, _, extension, agregado] = s.ficha();
    let base = std::path::Path::new(nombre).file_stem()?.to_string_lossy().into_owned();
    rfd::FileDialog::new()
        .set_title("Exportar")
        .add_filter(extension.to_uppercase(), &[extension])
        .set_file_name(format!("{base}{agregado}.{extension}"))
        .save_file()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn e(equidistancia: f64) -> Estado {
        Estado {
            edicion: Default::default(),
            excluidos: Vec::new(),
            lineas: Vec::new(),
            equidistancia,
            lado_maximo: None,
            plataformas: Vec::new(),
            factores: Default::default(),
            ejes: Vec::new(),
            lotes: Default::default(),
            redes: Default::default(),
            comparado: None,
            sistema: String::new(),
            caratula: Default::default(),
        }
    }

    #[test]
    fn cambios_sin_guardar() {
        let mut a = Archivo::nuevo(e(1.0));
        assert!(!a.con_cambios(&e(1.0)) && a.con_cambios(&e(2.0)));
        a.guardado("x.slm".into(), e(2.0));
        assert!(!a.con_cambios(&e(2.0)) && a.con_cambios(&e(1.0)));
        assert!(Archivo::sin_guardar(e(1.0)).con_cambios(&e(1.0)));
    }
}

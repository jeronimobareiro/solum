// SPDX-License-Identifier: GPL-3.0-or-later
//! Dónde está guardado el proyecto y si tiene cambios.

use std::path::PathBuf;

use anahi_proyecto::Estado;
use anahi_proyecto::historial::Historial;

/// Lo que se quiso hacer y puede esperar a que se guarden los cambios.
pub enum Accion {
    Cerrar,
    /// Sin ruta, se elige en el momento.
    Abrir(Option<PathBuf>),
    Importar(Option<PathBuf>),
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

#[cfg(test)]
mod pruebas {
    use super::*;

    fn e(equidistancia: f64) -> Estado {
        Estado {
            excluidos: Vec::new(),
            lineas: Vec::new(),
            equidistancia,
            lado_maximo: None,
            plataformas: Vec::new(),
            factores: Default::default(),
            comparado: None,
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

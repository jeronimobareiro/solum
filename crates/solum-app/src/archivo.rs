// SPDX-License-Identifier: GPL-3.0-or-later
//! Dónde está guardado el proyecto, si tiene cambios y sus pasos para deshacer.

use std::path::PathBuf;

use crate::datos::Estado;

/// Pasos que se recuerdan. Cada uno son unas decenas de números, más los puntos excluidos.
const PASOS: usize = 200;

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
    actual: Estado,
    atras: Vec<Estado>,
    adelante: Vec<Estado>,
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
            actual: e,
            atras: Vec::new(),
            adelante: Vec::new(),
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

    /// Registra el estado como un paso, si cambió desde el anterior.
    pub fn anotar(&mut self, e: Estado) {
        if e != self.actual {
            self.atras.push(std::mem::replace(&mut self.actual, e));
            if self.atras.len() > PASOS {
                self.atras.remove(0);
            }
            self.adelante.clear();
        }
    }

    pub fn puede(&self, adelante: bool) -> bool {
        !(if adelante { &self.adelante } else { &self.atras }).is_empty()
    }

    /// Un paso atrás o adelante; devuelve el estado al que hay que ir.
    pub fn mover(&mut self, adelante: bool) -> Option<Estado> {
        let (de, a) = if adelante {
            (&mut self.adelante, &mut self.atras)
        } else {
            (&mut self.atras, &mut self.adelante)
        };
        let e = de.pop()?;
        a.push(std::mem::replace(&mut self.actual, e));
        Some(self.actual.clone())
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
    fn deshacer_y_rehacer() {
        let mut a = Archivo::nuevo(e(1.0));
        a.anotar(e(1.0));
        assert!(!a.puede(false));
        a.anotar(e(2.0));
        a.anotar(e(5.0));
        assert_eq!(a.mover(false), Some(e(2.0)));
        assert_eq!(a.mover(false), Some(e(1.0)));
        assert_eq!(a.mover(false), None);
        assert_eq!(a.mover(true), Some(e(2.0)));
        // Volver a un estado no es un paso nuevo; un cambio de verdad borra lo rehacible.
        a.anotar(e(2.0));
        assert!(a.puede(true));
        a.anotar(e(10.0));
        assert!(!a.puede(true));
        assert_eq!(a.mover(false), Some(e(2.0)));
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

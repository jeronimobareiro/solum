// SPDX-License-Identifier: GPL-3.0-or-later
//! Archivos chicos que Solum recuerda de la persona, en la carpeta de configuración de cada sistema.

use std::path::PathBuf;

fn ruta(nombre: &str) -> Option<PathBuf> {
    let de = |v: &str| std::env::var_os(v).filter(|s| !s.is_empty()).map(PathBuf::from);
    let base = if cfg!(windows) {
        de("APPDATA")
    } else if cfg!(target_os = "macos") {
        de("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        de("XDG_CONFIG_HOME").or_else(|| de("HOME").map(|h| h.join(".config")))
    };
    base.map(|b| b.join("solum").join(nombre))
}

pub fn leer(nombre: &str) -> Option<String> {
    std::fs::read_to_string(ruta(nombre)?).ok()
}

pub fn escribir(nombre: &str, texto: &str) -> std::io::Result<()> {
    let ruta = ruta(nombre).ok_or_else(|| std::io::Error::other("no encontré la carpeta de configuración"))?;
    if let Some(c) = ruta.parent() {
        std::fs::create_dir_all(c)?;
    }
    std::fs::write(ruta, texto)
}

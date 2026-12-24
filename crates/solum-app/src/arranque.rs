// SPDX-License-Identifier: GPL-3.0-or-later
//! Abrir aunque falle un motor gráfico, y decir qué pasó cuando no se puede.
//!
//! En Windows el programa no tiene consola: sin esto, un error al arrancar no deja ningún rastro.

use std::cell::Cell;
use std::rc::Rc;

use eframe::wgpu::Backends;

use crate::config;

const ARCHIVO: &str = "ultimo-error.txt";

/// Primero elige wgpu. Si no llega a haber ventana, cada motor por separado.
const INTENTOS: [Option<Backends>; 4] = [None, Some(Backends::VULKAN), Some(Backends::DX12), Some(Backends::GL)];

/// Prueba los motores en orden. Si la ventana ya se abrió no reintenta: el error es de otra cosa.
pub fn probar<E: std::fmt::Display>(
    mut abrir: impl FnMut(Option<Backends>, Rc<Cell<bool>>) -> Result<(), E>,
) -> Result<(), String> {
    let mut fallas: Vec<String> = Vec::new();
    for motores in INTENTOS {
        let llego = Rc::new(Cell::new(false));
        let Err(e) = abrir(motores, llego.clone()) else {
            return Ok(());
        };
        let nombre = motores.map_or_else(|| "automático".to_owned(), |m| format!("{m:?}"));
        eprintln!("motor gráfico {nombre}: {e}");
        fallas.push(format!("{nombre}: {e}"));
        if llego.get() {
            break;
        }
    }
    Err(fallas.join("\n"))
}

pub fn avisar_que_no_abre(detalle: &str) {
    avisar(
        "Solum no pudo abrir la ventana",
        "Suele arreglarse actualizando el controlador de la placa de video.",
        detalle,
    );
}

/// Si el programa se corta por un error propio, lo guarda y lo muestra antes de cerrarse.
pub fn avisar_si_se_corta() {
    let anterior = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        anterior(info);
        // Los cálculos corren en otros hilos y su error ya se muestra en la ventana.
        if std::thread::current().name() == Some("main") {
            avisar(
                "Solum se cerró por un error",
                "Lo que no habías guardado se perdió.",
                &info.to_string(),
            );
        }
    }));
}

fn avisar(titulo: &str, consejo: &str, detalle: &str) {
    let texto = format!("Solum {}\n{titulo}\n{detalle}\n", env!("CARGO_PKG_VERSION"));
    let guardado = match config::escribir(ARCHIVO, &texto) {
        Ok(()) => format!("\n\nEl detalle quedó guardado en {ARCHIVO}, en la carpeta de configuración de Solum."),
        Err(_) => String::new(),
    };
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Solum")
        .set_description(format!("{titulo}.\n{consejo}\n\n{detalle}{guardado}"))
        .show();
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn prueba_otro_motor_solo_si_no_hubo_ventana() {
        let mut vistos = Vec::new();
        let r = probar(|m, llego| {
            vistos.push(m);
            if m == Some(Backends::VULKAN) {
                llego.set(true);
                return Ok(());
            }
            Err("sin placa")
        });
        assert_eq!((r, vistos.len()), (Ok(()), 2));

        let mut veces = 0;
        let r = probar(|_, llego| {
            veces += 1;
            llego.set(true);
            Err::<(), _>("se cortó")
        });
        assert_eq!((r, veces), (Err("automático: se cortó".to_owned()), 1));

        let r = probar(|_, _| Err::<(), _>("sin placa"));
        assert_eq!(r.unwrap_err().lines().count(), INTENTOS.len());
    }
}

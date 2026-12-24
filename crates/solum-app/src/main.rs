// SPDX-License-Identifier: GPL-3.0-or-later
//! Prueba de interfaz de la Fase 0: la pantalla de la maqueta en egui.

// En Windows, sin ventana de consola detrás.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod agua;
mod archivo;
mod calculos;
mod camino;
mod codigos;
mod config;
mod controles;
mod estilo;
mod iconos;
mod iconos_nervi;
mod importar;
mod importar_dxf;
mod importar_grilla;
mod importar_medicion;
mod importar_nube;
mod lotes;
mod masas;
mod perfil;
mod perfil_red;
mod planta;
mod redes;
mod retoques;
mod seccion;
mod secciones;
mod tematico;
mod trazo;
mod ventana;
mod vista3d;

use eframe::{egui, egui_wgpu, wgpu};

/// Opciones para capturas y mediciones: `--tema oscuro --vista 3d --etapa volumenes --medir 60`.
#[derive(Default)]
pub struct Opciones {
    pub oscuro: bool,
    pub en_3d: bool,
    pub etapa: usize,
    pub medir: Option<u32>,
    /// Lugar en la lista de colores del terreno.
    pub color: Option<usize>,
    pub importar: Option<std::path::PathBuf>,
    pub comparar: Option<std::path::PathBuf>,
    /// Proyecto pasado por el sistema al abrirlo con doble clic.
    pub abrir: Option<std::path::PathBuf>,
}

fn opciones() -> Opciones {
    let mut o = Opciones::default();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if !a.starts_with("--") {
            o.abrir = Some(a.into());
            continue;
        }
        let v = args.next().unwrap_or_default();
        match a.as_str() {
            "--tema" => o.oscuro = v == "oscuro",
            "--vista" => o.en_3d = v == "3d",
            "--etapa" => {
                o.etapa = [
                    "terreno",
                    "explanacion",
                    "caminos",
                    "lotes",
                    "redes",
                    "volumenes",
                    "memoria",
                ]
                .iter()
                .position(|e| *e == v)
                .unwrap_or(0)
            }
            "--comparar" => o.comparar = Some(v.into()),
            "--importar" => o.importar = Some(v.into()),
            "--color" => o.color = v.parse().ok(),
            "--medir" => o.medir = v.parse().ok(),
            _ => eprintln!("opción desconocida: {a}"),
        }
    }
    o
}

fn main() -> eframe::Result {
    let o = opciones();
    let nativas = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Solum")
            .with_app_id("solum")
            .with_inner_size([1500.0, 860.0])
            .with_min_inner_size([1000.0, 620.0])
            .with_decorations(false),
        depth_buffer: 32,
        multisampling: vista3d::MUESTRAS as u16,
        ..Default::default()
    };
    eframe::run_native(
        "Solum",
        nativas,
        Box::new(move |cc| {
            let estado: &egui_wgpu::RenderState = cc.wgpu_render_state.as_ref().ok_or("sin wgpu")?;
            let info: wgpu::AdapterInfo = estado.adapter.get_info();
            println!("adaptador: {} ({:?})", info.name, info.backend);
            vista3d::instalar(estado);
            estilo::instalar_letras(&cc.egui_ctx);
            iconos::instalar(&cc.egui_ctx);
            Ok(Box::new(ventana::Ventana::nueva(&cc.egui_ctx, o)?))
        }),
    )
}

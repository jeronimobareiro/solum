// SPDX-License-Identifier: GPL-3.0-or-later
//! `solum`: abre un proyecto, recalcula todo y escribe los resultados. No modifica el proyecto.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anahi_formato::slm;
use anahi_proyecto::numeros::{con_signo, num};
use anahi_proyecto::salidas::Resultados;
use anahi_proyecto::{Proyecto, fecha};

const AYUDA: &str = "\
solum: los cálculos de Solum sin abrir la ventana

  solum obra.slm                    resumen para leer
  solum obra.slm --json             todos los resultados, con todas sus cifras
  solum obra.slm --landxml sal.xml  puntos, terreno y superficie final
  solum obra.slm --ifc modelo.ifc   terreno, corte y relleno, caminos, lotes y redes, para BIM
  solum obra.slm --dxf plano.dxf    plano por capas; triángulos y puntos van apagados
  solum obra.slm --memoria mem.pdf  memoria de cálculo
  solum obra.slm --laminas lam.pdf  láminas a escala, para imprimir
  solum obra.slm --puntos sal.csv   puntos en uso
  solum obra.slm --volumenes s.csv  volúmenes por plataforma
  solum obra.slm --shp capas.zip    las mismas capas en SHP, para un programa GIS
  solum obra.slm --geojson obra.geojson  lo mismo, en latitud y longitud
  solum obra.slm --kml obra.kml     la obra sobre la imagen satelital, para Google Earth
  solum obra.slm --lotes lotes.csv  superficie, rumbos y distancias de cada lote
  solum obra.slm --redes redes.csv  tubos y cámaras, con lo que hay para corregir

Se pueden pedir varias salidas a la vez. El proyecto nunca se modifica.
Termina con 0 si todo salió bien, 1 si algo falló y 2 si la orden está mal escrita.
";

#[derive(Default)]
struct Orden {
    proyecto: PathBuf,
    json: bool,
    landxml: Option<PathBuf>,
    ifc: Option<PathBuf>,
    dxf: Option<PathBuf>,
    shp: Option<PathBuf>,
    geojson: Option<PathBuf>,
    kml: Option<PathBuf>,
    memoria: Option<PathBuf>,
    laminas: Option<PathBuf>,
    puntos: Option<PathBuf>,
    volumenes: Option<PathBuf>,
    lotes: Option<PathBuf>,
    redes: Option<PathBuf>,
}

fn leer_orden(args: impl Iterator<Item = std::ffi::OsString>) -> Result<Orden, String> {
    let mut o = Orden::default();
    let mut args = args;
    while let Some(a) = args.next() {
        let opcion = a.to_string_lossy();
        let mut ruta = || {
            args.next()
                .map(PathBuf::from)
                .ok_or_else(|| format!("Falta el archivo después de {opcion}."))
        };
        match opcion.as_ref() {
            "--json" => o.json = true,
            "--landxml" => o.landxml = Some(ruta()?),
            "--ifc" => o.ifc = Some(ruta()?),
            "--dxf" => o.dxf = Some(ruta()?),
            "--shp" => o.shp = Some(ruta()?),
            "--geojson" => o.geojson = Some(ruta()?),
            "--kml" => o.kml = Some(ruta()?),
            "--memoria" => o.memoria = Some(ruta()?),
            "--laminas" => o.laminas = Some(ruta()?),
            "--puntos" => o.puntos = Some(ruta()?),
            "--volumenes" => o.volumenes = Some(ruta()?),
            "--lotes" => o.lotes = Some(ruta()?),
            "--redes" => o.redes = Some(ruta()?),
            otra if otra.starts_with("--") => return Err(format!("No conozco la opción {otra}.")),
            _ if !o.proyecto.as_os_str().is_empty() => return Err("Se abre un proyecto por vez.".to_owned()),
            _ => o.proyecto = PathBuf::from(&a),
        }
    }
    if o.proyecto.as_os_str().is_empty() {
        return Err("Falta el proyecto .slm.".to_owned());
    }
    Ok(o)
}

fn hacer(o: &Orden) -> Result<String, String> {
    let nombre = o
        .proyecto
        .file_stem()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let mut p = Proyecto::desde(slm::abrir(&o.proyecto)?, &nombre)?;
    let escribir = |ruta: &Option<PathBuf>, datos: &dyn Fn() -> Result<Vec<u8>, String>| match ruta {
        Some(r) => guardar(r, &datos()?, &o.proyecto),
        None => Ok(()),
    };
    escribir(&o.landxml, &|| {
        let [dia, hora] = fecha::ahora();
        Ok(p.landxml([&dia, &hora]).into_bytes())
    })?;
    escribir(&o.ifc, &|| {
        let [dia, hora] = fecha::ahora();
        Ok(p.ifc([&dia, &hora]).into_bytes())
    })?;
    escribir(&o.dxf, &|| p.dxf())?;
    escribir(&o.shp, &|| p.shp())?;
    escribir(&o.geojson, &|| p.geojson())?;
    escribir(&o.kml, &|| p.kml())?;
    escribir(&o.puntos, &|| Ok(p.csv_puntos().into_bytes()))?;
    escribir(&o.volumenes, &|| Ok(p.csv_volumenes().into_bytes()))?;
    escribir(&o.lotes, &|| Ok(p.csv_lotes().into_bytes()))?;
    escribir(&o.redes, &|| Ok(p.csv_redes().into_bytes()))?;
    escribir(&o.laminas, &|| {
        anahi_memoria::lamina::escribir(&p.laminas(fecha::local())?, &letras()?)
    })?;
    if let Some(ruta) = &o.memoria {
        guardar(
            ruta,
            &anahi_memoria::escribir(&p.memoria(fecha::local()), &letras()?)?,
            &o.proyecto,
        )?;
    }
    let r = p.resultados();
    if o.json {
        serde_json::to_string_pretty(&r)
            .map(|s| s + "\n")
            .map_err(|e| format!("No pude armar los resultados: {e}"))
    } else {
        Ok(resumen(&r))
    }
}

fn letras() -> Result<anahi_memoria::Letras, String> {
    anahi_memoria::Letras::nuevas(
        include_bytes!("../../solum-app/recursos/Inter-Regular.otf").as_slice(),
        include_bytes!("../../solum-app/recursos/Inter-SemiBold.otf").as_slice(),
    )
}

fn guardar(ruta: &Path, datos: &[u8], proyecto: &Path) -> Result<(), String> {
    // Un descuido al escribir la orden no puede borrar el trabajo.
    if ruta
        .canonicalize()
        .is_ok_and(|r| proyecto.canonicalize().is_ok_and(|p| p == r))
    {
        return Err("La salida no puede ser el mismo archivo del proyecto.".to_owned());
    }
    std::fs::write(ruta, datos).map_err(|e| format!("No pude escribir {}: {e}", ruta.display()))
}

fn resumen(r: &Resultados) -> String {
    let mut s = format!(
        "{}\nTerreno: {} triángulos, {} m², cotas de {} a {} m\n",
        r.proyecto,
        num(r.terreno.triangulos as f64, 0),
        num(r.terreno.area, 1),
        num(r.terreno.cota_minima, 2),
        num(r.terreno.cota_maxima, 2)
    );
    if !r.plataformas.is_empty() || r.obra.is_some() {
        s += &format!(
            "\n{:<20}{:>12}{:>14}{:>14}{:>16}\n",
            "Parte", "Cota m", "Corte m³", "Relleno m³", "Sobra o falta"
        );
        let mut fila = |nombre: &str, cota: String, corte: f64, relleno: f64, neto: String| {
            s += &format!(
                "{nombre:<20}{cota:>12}{:>14}{:>14}{neto:>16}\n",
                num(corte, 1),
                num(relleno, 1)
            );
        };
        for f in &r.plataformas {
            let v = f.volumen;
            let cota = f
                .cotas
                .map_or_else(|| num(f.cota, 2), |[a, b]| format!("{} a {}", num(a, 2), num(b, 2)));
            fila(&f.nombre, cota, v.corte, v.relleno, con_signo(v.neto, 1));
        }
        if let Some(o) = &r.obra {
            let v = o.comun;
            if v.corte + v.relleno > 0.0 {
                fila("En común", String::new(), -v.corte, -v.relleno, con_signo(-v.neto, 1));
            }
            for (nombre, v) in &o.caminos {
                fila(nombre, String::new(), v.corte, v.relleno, con_signo(v.neto, 1));
            }
        }
        let v = r.obra.as_ref().map_or(r.total, |o| o.total);
        fila("Total", String::new(), v.corte, v.relleno, con_signo(v.neto, 1));
        if let Some(c) = r.control {
            fila(
                "Control de plataformas",
                String::new(),
                c.corte,
                c.relleno,
                String::new(),
            );
        }
    }
    if let Some(c) = &r.comparacion {
        s += &format!(
            "\nHasta {}: corte {} m³, relleno {} m³ en {} m²\n",
            c.archivo,
            num(c.corte, 1),
            num(c.relleno, 1),
            num(c.area_comun, 1)
        );
    }
    if !r.lotes.is_empty() {
        s += &format!("\n{:<20}{:>14}{:>14}\n", "Lote", "Superficie m²", "Perímetro m");
        for l in &r.lotes {
            s += &format!("{:<20}{:>14}{:>14}\n", l.nombre, num(l.area, 2), num(l.perimetro, 2));
        }
        let total: f64 = r.lotes.iter().map(|l| l.area).sum();
        s += &format!("{:<20}{:>14}\n", "Total", num(total, 2));
    }
    if !r.redes.is_empty() {
        s += &format!(
            "\n{:<20}{:>12}{:>12}{:>12}{:>14}\n",
            "Red", "Tubos", "Uniones", "Largo m", "Zanja m³"
        );
        for q in &r.redes {
            s += &format!(
                "{:<20}{:>12}{:>12}{:>12}{:>14}\n",
                q.nombre,
                num(q.tubos.len() as f64, 0),
                num(q.camaras.len() as f64, 0),
                num(q.largo, 2),
                num(q.zanja, 1)
            );
        }
    }
    for a in &r.avisos {
        s += &format!("\nAviso: {a}\n");
    }
    s
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.iter().any(|a| a == "--ayuda" || a == "--help" || a == "-h") {
        print!("{AYUDA}");
        return ExitCode::SUCCESS;
    }
    let o = match leer_orden(args.into_iter()) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}\n\n{AYUDA}");
            return ExitCode::from(2);
        }
    };
    match hacer(&o) {
        // Si quien lee cierra antes, como `head`, no es un error de Solum.
        Ok(s) => {
            let _ = std::io::stdout().write_all(s.as_bytes());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later
#![allow(clippy::unwrap_used)]
use std::process::{Command, Output};

use anahi_formato::{landxml, slm};
use anahi_proyecto::Proyecto;

fn solum(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_solum")).args(args).output().unwrap()
}

#[test]
fn da_lo_mismo_que_la_ventana_bit_a_bit() {
    let c = std::env::temp_dir().join(format!("solum-consola-{}", std::process::id()));
    std::fs::create_dir_all(&c).unwrap();
    let (obra, xml, csv) = (c.join("obra.slm"), c.join("obra.xml"), c.join("vol.csv"));
    // La ventana usa este mismo `Proyecto`.
    let mut p = Proyecto::ejemplo().unwrap();
    slm::guardar(&obra, &p.documento()).unwrap();
    let antes = std::fs::read(&obra).unwrap();
    p.nombre = "obra".to_owned();

    let s = solum(&[
        obra.as_ref(),
        "--json".as_ref(),
        "--landxml".as_ref(),
        xml.as_ref(),
        "--volumenes".as_ref(),
        csv.as_ref(),
    ]);
    assert!(s.status.success(), "{}", String::from_utf8_lossy(&s.stderr));
    let r = p.resultados();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&s.stdout).unwrap(),
        serde_json::to_value(&r).unwrap()
    );
    let j: serde_json::Value = serde_json::from_slice(&s.stdout).unwrap();
    assert_eq!(
        j["total"]["corte"].as_f64().unwrap().to_bits(),
        p.volumen().corte.to_bits()
    );
    assert_eq!(std::fs::read_to_string(&csv).unwrap(), p.csv_volumenes());
    let l = landxml::leer(&std::fs::read_to_string(&xml).unwrap()).unwrap();
    assert_eq!(l.superficie.unwrap().caras.len(), p.tin.caras.len());

    let s = solum(&[obra.as_ref()]);
    assert!(String::from_utf8(s.stdout).unwrap().contains("Control de plataformas"));
    // Pisar el proyecto con una salida no se permite.
    let s = solum(&[obra.as_ref(), "--puntos".as_ref(), obra.as_ref()]);
    assert_eq!(s.status.code(), Some(1));
    assert_eq!(std::fs::read(&obra).unwrap(), antes);
    assert_eq!(solum(&["no-existe.slm".as_ref()]).status.code(), Some(1));
    assert_eq!(solum(&[]).status.code(), Some(2));
    assert_eq!(solum(&[obra.as_ref(), "--otra".as_ref()]).status.code(), Some(2));
    std::fs::remove_dir_all(&c).unwrap();
}

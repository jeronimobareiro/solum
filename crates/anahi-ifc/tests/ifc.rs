// SPDX-License-Identifier: GPL-3.0-or-later
#![allow(clippy::unwrap_used)]

use anahi_ifc::{Clase, Elemento, Forma, Modelo, Sistema, Valor, escribir};

fn cubo(caras: usize) -> Modelo {
    // Un tetraedro, entero o sin una cara.
    let e = |nombre: &str| Elemento {
        clase: Clase::Obra,
        nombre: nombre.to_owned(),
        tipo: "Relleno".to_owned(),
        forma: Forma::Malla {
            vertices: vec![[0.0; 3], [3.0, 0.0, 0.0], [0.0, 3.0, 0.0], [0.0, 0.0, 1e-7]],
            caras: [[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]][..caras].to_vec(),
        },
        color: [255, 0, 128],
        transparencia: 0.0,
        red: None,
        propiedades: vec![("Área", Valor::Area(12.0))],
    };
    Modelo {
        nombre: "L'Ñandú \\ 😀".to_owned(),
        descripcion: String::new(),
        fecha: "2026-12-24T10:00:00".to_owned(),
        programa: ["Solum".to_owned(), "1".to_owned()],
        origen: [435_000.0, 7_240_000.0],
        sistema: Sistema {
            lugar: Some([-25.282_197_222, -57.635_1]),
            ..Sistema::default()
        },
        redes: Vec::new(),
        elementos: vec![e("P1"), e("P1")],
    }
}

#[test]
fn numeros_y_textos_como_pide_el_formato() {
    let s = escribir(&cubo(4));
    assert!(s.is_ascii());
    assert!(
        s.contains(r"'L''\X2\00D1\X0\and\X2\00FA\X0\ \\ \X2\D83DDE00\X0\'"),
        "{s}"
    );
    assert!(s.contains("(0.,0.,0.0000001)") && s.contains("IFCAREAMEASURE(12.)"));
    assert!(s.contains("435000.,7240000.,0.,1.,0.,1.)"));
    assert!(s.contains("(-25,-16,-55,-909999),(-57,-38,-6,-360000)"), "{s}");
}

#[test]
fn dice_si_un_solido_cierra() {
    assert!(escribir(&cubo(4)).contains(",$,.T.,"));
    assert!(escribir(&cubo(3)).contains(",$,.F.,"));
}

#[test]
fn los_identificadores_son_siempre_los_mismos_y_no_se_repiten() {
    let ids = |s: &str| -> Vec<String> {
        (s.lines())
            .filter_map(|l| l.split_once("('")?.1.split_once("',$,"))
            .map(|(id, _)| id.to_owned())
            .filter(|id| id.len() == 22)
            .collect()
    };
    let v = ids(&escribir(&cubo(4)));
    assert_eq!(v, ids(&escribir(&cubo(3))));
    assert_eq!(v.len(), 10);
    let mut w = v.clone();
    w.sort();
    w.dedup();
    assert_eq!(w.len(), v.len());
    // El primero solo lleva dos bits.
    assert!(v.iter().all(|id| ('0'..='3').contains(&id.chars().next().unwrap())));
}

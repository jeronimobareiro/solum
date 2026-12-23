// SPDX-License-Identifier: GPL-3.0-or-later
//! Filtro de puntos por número, código, cota y zona. Un campo vacío no filtra.

use crate::PuntoLeido;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filtro {
    /// Nombres separados por coma, rangos y comienzos: `12, 100-250, BM*`.
    pub nombres: String,
    pub codigo: Option<String>,
    pub desde: Option<f64>,
    pub hasta: Option<f64>,
    /// Polígono: norte y este de cada vértice.
    pub zona: Option<Vec<[f64; 2]>>,
}

fn nombre_en(lista: &str, nombre: &str) -> bool {
    let mut partes = lista.split([',', ';']).map(str::trim).filter(|p| !p.is_empty());
    partes.any(|p| {
        if p.eq_ignore_ascii_case(nombre) {
            return true;
        }
        if let Some(comienzo) = p.strip_suffix('*') {
            return nombre.to_lowercase().starts_with(&comienzo.to_lowercase());
        }
        // Un guion también puede ser parte del nombre: es rango solo entre dos números.
        let rango = p
            .split_once('-')
            .and_then(|(a, b)| Some((a.trim().parse::<u64>().ok()?, b.trim().parse::<u64>().ok()?)));
        match (rango, nombre.parse::<u64>()) {
            (Some((a, b)), Ok(n)) => (a.min(b)..=a.max(b)).contains(&n),
            _ => false,
        }
    })
}

impl Filtro {
    pub fn activo(&self) -> bool {
        !self.nombres.trim().is_empty()
            || self.codigo.is_some()
            || self.desde.is_some()
            || self.hasta.is_some()
            || self.zona.is_some()
    }

    pub fn incluye(&self, p: &PuntoLeido) -> bool {
        (self.nombres.trim().is_empty() || nombre_en(&self.nombres, &p.nombre))
            && self.codigo.as_ref().is_none_or(|c| *c == p.codigo)
            && self.desde.is_none_or(|z| p.cota >= z)
            && self.hasta.is_none_or(|z| p.cota <= z)
            && self
                .zona
                .as_ref()
                .is_none_or(|z| anahi_geom::dentro(z, [p.norte, p.este]))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn por_nombre_codigo_cota_y_zona() {
        let p = |nombre: &str, codigo: &str, cota: f64| PuntoLeido {
            linea: 1,
            nombre: nombre.to_owned(),
            norte: 10.0,
            este: 20.0,
            cota,
            codigo: codigo.to_owned(),
        };
        let nombres = |s: &str| Filtro {
            nombres: s.to_owned(),
            ..Filtro::default()
        };
        assert!(!nombres(" ").activo() && nombres(" ").incluye(&p("1", "", 0.0)));
        for (lista, nombre, si) in [
            ("12", "12", true),
            ("12", "120", false),
            ("3, 10-20", "15", true),
            ("20-10", "15", true),
            ("10-20", "21", false),
            ("10-20", "15A", false),
            ("bm*", "BM-3", true),
            ("P-1", "p-1", true),
            ("P-1", "P-2", false),
            (",", "7", false),
        ] {
            assert_eq!(nombres(lista).incluye(&p(nombre, "", 0.0)), si, "{lista} {nombre}");
        }
        let f = Filtro {
            codigo: Some("TN".to_owned()),
            desde: Some(100.0),
            hasta: Some(101.0),
            zona: Some(vec![[0.0, 0.0], [30.0, 0.0], [30.0, 30.0], [0.0, 30.0]]),
            ..Filtro::default()
        };
        assert!(f.incluye(&p("1", "TN", 100.0)) && f.incluye(&p("1", "TN", 101.0)));
        assert!(!f.incluye(&p("1", "BM", 100.5)) && !f.incluye(&p("1", "TN", 99.9)));
        let otra = Filtro {
            zona: Some(vec![[0.0, 0.0], [5.0, 0.0], [5.0, 30.0]]),
            ..f
        };
        assert!(!otra.incluye(&p("1", "TN", 100.5)));
    }
}

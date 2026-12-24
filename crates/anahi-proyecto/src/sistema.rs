// SPDX-License-Identifier: GPL-3.0-or-later
//! Sistema de coordenadas del proyecto. Se guarda por su nombre.

use anahi_coord::{Datum, Hemisferio, Plana, Utm};
use anahi_formato::PuntoLeido;
use anahi_formato::slm::Linea;
use serde::Serialize;

use crate::Proyecto;

pub const SIN_DEFINIR: &str = "Sistema sin definir";
pub const LOCALES: &str = "Coordenadas locales";

/// Relación entre lo que se mide en el plano UTM y lo que se mide con cinta, en el centro del terreno.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Cuadricula {
    pub factor_escala: f64,
    pub factor_altura: f64,
    /// Una distancia de la cuadrícula dividida por esto da la del terreno.
    pub factor_combinado: f64,
    /// Cota media, que es la altura que se usó.
    pub altura: f64,
}

/// Sistemas que se ofrecen: primero los de Paraguay, después el resto de América.
pub fn lista() -> Vec<String> {
    let nombres = |datum, zonas: &[u8], h| -> Vec<String> {
        (zonas.iter())
            .filter_map(|z| Utm::nuevo(datum, *z, h).ok())
            .map(Utm::nombre)
            .collect()
    };
    let datums = [Datum::Sirgas2000, Datum::Wgs84];
    let mut v = vec![SIN_DEFINIR.to_owned()];
    v.extend(datums.iter().flat_map(|d| nombres(*d, &[21, 20, 22], Hemisferio::Sur)));
    v.push(LOCALES.to_owned());
    for d in datums {
        v.extend(nombres(d, &[17, 18, 19, 23, 24, 25], Hemisferio::Sur));
        v.extend(nombres(
            d,
            &[11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22],
            Hemisferio::Norte,
        ));
    }
    v
}

/// El sistema UTM que tiene ese nombre.
pub fn utm(nombre: &str) -> Option<Utm> {
    // Las primeras versiones guardaban la zona sin el datum. WGS 84 y SIRGAS 2000 difieren en menos de 1 m.
    let nombre = match nombre.strip_prefix("UTM ") {
        Some(zona) => format!("WGS 84 / UTM {zona}"),
        None => nombre.to_owned(),
    };
    [Datum::Wgs84, Datum::Sirgas2000]
        .into_iter()
        .flat_map(|d| [Hemisferio::Sur, Hemisferio::Norte].map(|h| (d, h)))
        .flat_map(|(d, h)| (1..=60).filter_map(move |z| Utm::nuevo(d, z, h).ok()))
        .find(|u| u.nombre() == nombre)
}

/// Pasa puntos y líneas de un sistema a otro.
///
/// Un punto que no se usa puede no tener lugar en el sistema, como uno en 0,0: ese queda como vino.
pub fn convertir(
    puntos: &mut [PuntoLeido],
    usar: &[bool],
    lineas: &mut [Linea],
    de: Utm,
    a: Utm,
) -> Result<(), String> {
    let pasar = |norte: &mut f64, este: &mut f64| -> Result<(), String> {
        let p = de.convertir(
            a,
            Plana {
                norte: *norte,
                este: *este,
            },
        )?;
        (*norte, *este) = (p.norte, p.este);
        Ok(())
    };
    for (p, usa) in puntos.iter_mut().zip(usar) {
        if let Err(e) = pasar(&mut p.norte, &mut p.este)
            && *usa
        {
            return Err(format!("El punto {} no se puede convertir: {e}.", p.nombre));
        }
    }
    for v in lineas.iter_mut().flat_map(|l| &mut l.vertices) {
        match v.punto {
            Some(i) => (v.norte, v.este) = (puntos[i].norte, puntos[i].este),
            None => pasar(&mut v.norte, &mut v.este)?,
        }
    }
    Ok(())
}

impl Proyecto {
    pub fn cuadricula(&self) -> Option<Cuadricula> {
        let centro = Plana {
            norte: self.origen[1] + self.esquina[1] + self.extension[1] / 2.0,
            este: self.origen[0] + self.esquina[0] + self.extension[0] / 2.0,
        };
        let altura = f64::midpoint(self.cota_min, self.cota_max);
        // Si el terreno no cabe en el sistema que se eligió, no hay factor que mostrar.
        let f = anahi_coord::factor(utm(&self.sistema)?, centro, altura).ok()?;
        Some(Cuadricula {
            factor_escala: f.escala,
            factor_altura: f.altura,
            factor_combinado: f.combinado(),
            altura,
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use anahi_formato::slm::{Clase, Tipo, Vertice};

    use super::*;

    #[test]
    fn los_nombres_van_y_vuelven() {
        let l = lista();
        assert_eq!(l[1], "SIRGAS 2000 / UTM 21S");
        for n in &l {
            assert_eq!(
                utm(n).map(Utm::nombre),
                (n != SIN_DEFINIR && n != LOCALES).then(|| n.clone())
            );
        }
        assert_eq!(utm("UTM 21S").unwrap().nombre(), "WGS 84 / UTM 21S");
        assert_eq!(utm("UTM"), None);
    }

    #[test]
    fn convierte_de_zona_y_vuelve() {
        let (de, a) = (utm(&lista()[1]).unwrap(), utm(&lista()[2]).unwrap());
        let p = |nombre: &str, norte, este| PuntoLeido {
            linea: 1,
            nombre: nombre.to_owned(),
            norte,
            este,
            cota: 100.0,
            codigo: String::new(),
        };
        let mut v = [p("1", 7_201_350.0, 261_800.0), p("2", f64::MAX, 0.0)];
        let mut l = [Linea {
            clase: Clase::Breakline,
            tipo: Tipo::Normal,
            vertices: vec![
                Vertice {
                    norte: 0.0,
                    este: 0.0,
                    cota: 1.0,
                    punto: Some(0),
                },
                Vertice {
                    norte: 7_201_350.0,
                    este: 261_800.0,
                    cota: 1.0,
                    punto: None,
                },
            ],
        }];
        assert!(
            convertir(&mut v.clone(), &[true, true], &mut l.clone(), de, a)
                .unwrap_err()
                .contains("punto 2")
        );
        convertir(&mut v, &[true, false], &mut l, de, a).unwrap();
        // La zona 20 está 600 km al oeste: el este crece.
        assert!(v[0].este > 800_000.0 && v[1].norte == f64::MAX);
        assert_eq!(l[0].vertices[0].este, v[0].este);
        assert_eq!(l[0].vertices[1].este, v[0].este);
        convertir(&mut v, &[true, false], &mut [], a, de).unwrap();
        assert!((v[0].norte - 7_201_350.0).abs() < 1e-3 && (v[0].este - 261_800.0).abs() < 1e-3);
    }

    #[test]
    fn el_factor_sale_del_centro_del_terreno() {
        let mut p = Proyecto::ejemplo().unwrap();
        let c = p.cuadricula().unwrap();
        // A 65 km del meridiano central: K0 por 1 + d²/2R², menos la altura sobre R.
        let esperado = 0.9996 * (1.0 + (64_800.0_f64 / 6.371e6).powi(2) / 2.0) * (1.0 - c.altura / 6.371e6);
        assert!((c.factor_combinado - esperado).abs() < 1e-6, "{c:?} {esperado}");
        LOCALES.clone_into(&mut p.sistema);
        assert_eq!(p.cuadricula(), None);
    }
}

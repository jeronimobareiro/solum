// SPDX-License-Identifier: GPL-3.0-or-later
//! Los lotes del proyecto: cada uno con su nombre, sobre linderos compartidos.

use std::sync::Arc;

use anahi_cogo::{inversa, rumbo};
use anahi_formato::slm;
use anahi_parcelas::{Pedido, Red};
use serde::Serialize;

use crate::Proyecto;
use crate::numeros::num;

/// Más lotes que esto no se miran en una sola obra.
const TOPE: usize = 5000;

/// En coordenadas locales.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lotes {
    pub red: Red,
    /// Uno por lote, en el mismo orden.
    pub nombres: Vec<String>,
}

/// Un lado de un lote, como se escribe en un informe pericial.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Lindero {
    /// Norte y este.
    pub desde: [f64; 2],
    pub hasta: [f64; 2],
    pub distancia: f64,
    /// Grados desde el norte y en el sentido del reloj.
    pub acimut: f64,
    pub rumbo: String,
    /// Nombre del lote vecino. Nada, si da para afuera.
    pub linda_con: Option<String>,
}

impl Lotes {
    pub(crate) fn de_archivo(d: slm::Lotes, origen: [f64; 2]) -> Result<Self, String> {
        let (nombres, lotes) = d.lotes.into_iter().map(|l| (l.nombre, l.vertices)).unzip();
        let l = Self {
            red: Red {
                vertices: d.vertices.iter().map(|[n, e]| [e - origen[0], n - origen[1]]).collect(),
                lotes,
            },
            nombres,
        };
        l.revisar()
            .map_err(|m| format!("Los lotes del proyecto están dañados. {m}"))?;
        Ok(l)
    }

    pub(crate) fn a_archivo(&self, origen: [f64; 2]) -> slm::Lotes {
        slm::Lotes {
            vertices: (self.red.vertices.iter())
                .map(|[x, y]| [origen[1] + y, origen[0] + x])
                .collect(),
            lotes: (self.nombres.iter().zip(&self.red.lotes))
                .map(|(nombre, v)| slm::Lote {
                    nombre: nombre.clone(),
                    vertices: v.clone(),
                })
                .collect(),
        }
    }

    pub(crate) fn revisar(&self) -> Result<(), String> {
        if self.nombres.len() != self.red.lotes.len() {
            return Err("Hay un lote sin nombre.".to_owned());
        }
        if self.nombres.len() > TOPE {
            return Err(format!("Son demasiados lotes: hasta {}.", num(TOPE as f64, 0)));
        }
        if self.red.vertices.iter().flatten().any(|v| v.abs() > 1.0e6) {
            return Err("Hay un lote muy lejos del terreno.".to_owned());
        }
        self.red.revisar()
    }

    pub fn vacio(&self) -> bool {
        self.nombres.is_empty()
    }

    /// El número que sigue entre los que se llaman así: «Lote 12».
    fn siguiente(&self, clase: &str) -> usize {
        (self.nombres.iter())
            .filter_map(|n| n.strip_prefix(clase)?.trim().parse::<usize>().ok())
            .max()
            .unwrap_or(0)
            .saturating_add(1)
    }

    pub fn agregar(&mut self, v: &[[f64; 2]]) -> Result<usize, String> {
        let k = self.red.agregar(v)?;
        self.nombres.push(format!("Terreno {}", self.siguiente("Terreno")));
        Ok(k)
    }

    /// Pone los lotes en ese orden.
    fn ordenar(&mut self, orden: &[usize]) {
        self.red.lotes = orden.iter().map(|i| self.red.lotes[*i].clone()).collect();
        self.nombres = orden.iter().map(|i| self.nombres[*i].clone()).collect();
    }

    /// Divide un lote por una línea. Devuelve el lugar del nuevo, que va a continuación.
    pub fn cortar(&mut self, lote: usize, a: [f64; 2], b: [f64; 2]) -> Result<usize, String> {
        let k = self.red.cortar(lote, a, b)?;
        self.nombres.push(format!("Lote {}", self.siguiente("Lote")));
        let mut orden: Vec<usize> = (0..k).collect();
        orden.insert(lote + 1, k);
        self.ordenar(&orden);
        Ok(lote + 1)
    }

    /// Divide por una línea el lote donde está su parte del medio.
    pub fn cortar_en(&mut self, a: [f64; 2], b: [f64; 2]) -> Result<usize, String> {
        let medio = [f64::midpoint(a[0], b[0]), f64::midpoint(a[1], b[1])];
        let k = (self.red.en(medio)).ok_or("La línea tiene que pasar por adentro de un lote.")?;
        self.cortar(k, a, b)
    }

    /// Loteo de frente a un lado. Los nuevos quedan en orden donde estaba el terreno, y a continuación lo que queda al
    /// fondo, que conserva el nombre. Devuelve cuántos salieron.
    pub fn lotear(&mut self, lote: usize, lado: usize, p: &Pedido) -> Result<usize, String> {
        let terreno = self.nombres.get(lote).cloned().ok_or("Ese lote no está.")?;
        let antes = self.nombres.len();
        let l = self.red.lotear(lote, lado, p)?;
        let primero = self.siguiente("Lote");
        self.nombres.resize(self.red.lotes.len(), String::new());
        for (i, k) in l.nuevos.iter().enumerate() {
            self.nombres[*k] = format!("Lote {}", primero + i);
        }
        if let Some(k) = l.fondo {
            self.nombres[k] = terreno;
        }
        let orden: Vec<usize> = (0..lote)
            .chain(l.nuevos.iter().copied())
            .chain(l.fondo)
            .chain(lote + 1..antes)
            .collect();
        self.ordenar(&orden);
        Ok(l.nuevos.len())
    }

    /// Une dos vecinos, con el nombre del primero. Devuelve el lugar en que queda.
    pub fn unir(&mut self, a: usize, b: usize) -> Result<usize, String> {
        self.red.unir(a, b)?;
        self.nombres.remove(b);
        Ok(a - usize::from(b < a))
    }

    pub fn borrar(&mut self, lote: usize) {
        if lote < self.nombres.len() {
            self.red.borrar(lote);
            self.nombres.remove(lote);
        }
    }

    /// Los lados de un lote, empezando por el primero.
    pub fn linderos(&self, lote: usize, origen: [f64; 2]) -> Vec<Lindero> {
        let absoluto = |[x, y]: [f64; 2]| [origen[1] + y, origen[0] + x];
        (self.red.lados(lote).iter())
            .map(|l| {
                // El rumbo sale de las locales, que tienen más cifras.
                let i = inversa([l.desde[1], l.desde[0], 0.0], [l.hasta[1], l.hasta[0], 0.0]);
                let acimut = i.acimut.unwrap_or(0.0);
                Lindero {
                    desde: absoluto(l.desde),
                    hasta: absoluto(l.hasta),
                    distancia: i.distancia,
                    acimut,
                    rumbo: rumbo(acimut),
                    linda_con: l.vecino.and_then(|k| self.nombres.get(k).cloned()),
                }
            })
            .collect()
    }
}

/// Qué cambió, en una línea.
pub(crate) fn describir(a: &Lotes, b: &Lotes) -> String {
    let falta = |x: &Lotes, y: &Lotes| {
        let n = x.nombres.iter().find(|n| !y.nombres.contains(n));
        n.map_or_else(|| "un lote".to_owned(), Clone::clone)
    };
    let (n, m) = (a.nombres.len(), b.nombres.len());
    // Si la superficie total es la misma, los lotes se dividieron o se unieron.
    let misma = (a.red.total() - b.red.total()).abs() < 1e-3;
    match (m.cmp(&n), misma) {
        (std::cmp::Ordering::Greater, true) if m == n + 1 => format!("Dividir un lote: {}", falta(b, a)),
        (std::cmp::Ordering::Greater, true) => format!("Lotear: {} lotes", num((m - n + 1) as f64, 0)),
        (std::cmp::Ordering::Greater, false) => format!("Agregar {}", falta(b, a)),
        (std::cmp::Ordering::Less, true) => format!("Unir {} con su vecino", falta(a, b)),
        (std::cmp::Ordering::Less, false) => format!("Borrar {}", falta(a, b)),
        (std::cmp::Ordering::Equal, _) if a.nombres != b.nombres => {
            format!("Llamar {} a {}", falta(b, a), falta(a, b))
        }
        _ => "Mover un lindero".to_owned(),
    }
}

impl Proyecto {
    /// Los volúmenes no dependen de los lotes: no hay nada que recalcular.
    pub fn poner_lotes(&mut self, l: Lotes) -> Result<(), String> {
        if l.red == self.lotes.red && l.nombres.len() == self.lotes.nombres.len() {
            self.lotes = Arc::new(l);
            return Ok(());
        }
        l.revisar()?;
        self.lotes = Arc::new(l);
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use std::f64::consts::FRAC_PI_2;

    use anahi_parcelas::Reparto;

    use super::*;

    const MANZANA: [[f64; 2]; 4] = [[110.0, 120.0], [210.0, 120.0], [210.0, 180.0], [110.0, 180.0]];
    const PEDIDO: Pedido = Pedido {
        frente: 12.0,
        area: 360.0,
        fondo: Some(30.0),
        angulo: FRAC_PI_2,
        reparto: Reparto::Parejo,
    };

    fn loteado() -> Proyecto {
        let mut p = Proyecto::ejemplo().unwrap();
        let mut l = Lotes::default();
        l.agregar(&MANZANA).unwrap();
        assert_eq!(l.lotear(0, 0, &PEDIDO), Ok(8));
        p.poner_lotes(l).unwrap();
        p
    }

    #[test]
    fn nombres_y_vecinos() {
        let mut l = Lotes::clone(&loteado().lotes);
        let mut nombres: Vec<String> = (1..=8).map(|i| format!("Lote {i}")).collect();
        nombres.push("Terreno 1".to_owned());
        assert_eq!(l.nombres, nombres);
        let k = l.nombres.iter().position(|n| n == "Lote 3").unwrap();
        let v = l.linderos(k, [0.0; 2]);
        let vecinos: Vec<_> = v.iter().map(|l| l.linda_con.as_deref()).collect();
        assert_eq!(vecinos.len(), 4);
        for n in [None, Some("Lote 2"), Some("Lote 4"), Some("Terreno 1")] {
            assert!(vecinos.contains(&n), "{n:?} {vecinos:?}");
        }
        assert_eq!(
            v.iter().find(|l| l.linda_con.is_none()).unwrap().rumbo,
            "N 90° 00′ 00″ E"
        );
        // Unir y borrar no mezclan los nombres.
        let j = l.nombres.iter().position(|n| n == "Lote 4").unwrap();
        let u = l.unir(j, k).unwrap();
        assert_eq!(l.nombres[u], "Lote 4");
        assert!((l.red.area(u) - 750.0).abs() < 1e-3);
        let t = l.nombres.iter().position(|n| n == "Terreno 1").unwrap();
        l.borrar(t);
        assert!((l.red.total() - 3000.0).abs() < 1e-6 && !l.nombres.contains(&"Terreno 1".to_owned()));
        assert!(l.revisar().is_ok());
    }

    /// Partiendo de un vértice y siguiendo los rumbos y distancias escritos se vuelve al mismo lugar.
    #[test]
    fn el_poligono_de_cada_lote_cierra() {
        let mut p = loteado();
        let mut l = Lotes::clone(&p.lotes);
        l.cortar_en([100.0, 171.0], [230.0, 158.0]).unwrap();
        p.poner_lotes(l).unwrap();
        for k in 0..p.lotes.nombres.len() {
            let v = p.lotes.linderos(k, p.origen);
            let mut q = v[0].desde;
            for l in &v {
                assert!((q[0] - l.desde[0]).hypot(q[1] - l.desde[1]) < 1e-6);
                let escrita = (l.distancia * 1000.0).round() / 1000.0;
                q = anahi_cogo::radiar(q, anahi_cogo::leer(&l.rumbo).unwrap(), escrita);
                // Un segundo en 100 m es medio milímetro.
                assert!((q[0] - l.hasta[0]).hypot(q[1] - l.hasta[1]) < 0.002);
                q = l.hasta;
            }
            assert_eq!(q, v[0].desde);
        }
    }

    #[test]
    fn las_salidas_dicen_lo_mismo() {
        let mut p = loteado();
        let r = p.resultados();
        assert_eq!(r.lotes.len(), 9);
        assert!((r.lotes.iter().map(|l| l.area).sum::<f64>() - 6000.0).abs() < 1e-6);
        let csv = p.csv_lotes();
        assert_eq!(
            csv.lines().count(),
            1 + r.lotes.iter().map(|l| l.linderos.len()).sum::<usize>()
        );
        assert!(csv.contains("\"N 90° 00′ 00″ E\""));
        let xml = p.landxml(["2026-12-24", "12:00:00"]);
        assert_eq!(xml.matches("<Parcel ").count(), 9);
        let dxf = String::from_utf8_lossy(&p.dxf().unwrap()).into_owned();
        assert!(dxf.contains("SOLUM-LOTES\r\n") || dxf.contains("SOLUM-LOTES\n"));
        assert!(dxf.contains("Lote 8"));
        let fecha = crate::fecha::local();
        let m = p.memoria(fecha);
        let c = m.capitulos.iter().find(|c| c.titulo == "Lotes").unwrap();
        assert_eq!(c.bloques.len(), 3);
        assert!(p.laminas(fecha).is_ok());
    }

    #[test]
    fn se_guardan_y_se_deshacen() {
        let p = loteado();
        let q = Proyecto::desde(slm::leer(&slm::escribir(&p.documento()).unwrap()).unwrap(), "x").unwrap();
        assert_eq!(
            (&q.lotes.nombres, &q.lotes.red.lotes),
            (&p.lotes.nombres, &p.lotes.red.lotes)
        );
        for (a, b) in q.lotes.red.vertices.iter().zip(&p.lotes.red.vertices) {
            assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6);
        }
        let vacio = Lotes::default();
        let mut uno = Lotes::default();
        uno.agregar(&MANZANA).unwrap();
        assert_eq!(describir(&vacio, &uno), "Agregar Terreno 1");
        assert_eq!(describir(&uno, &p.lotes), "Lotear: 9 lotes");
        assert_eq!(describir(&uno, &vacio), "Borrar Terreno 1");
        let mut dos = uno.clone();
        dos.cortar_en([150.0, 100.0], [160.0, 200.0]).unwrap();
        assert_eq!(describir(&uno, &dos), "Dividir un lote: Lote 1");
        assert_eq!(describir(&dos, &uno), "Unir Lote 1 con su vecino");
        let mut otro = dos.clone();
        otro.nombres[1] = "Plaza".to_owned();
        assert_eq!(describir(&dos, &otro), "Llamar Plaza a Lote 1");
        // Un archivo tocado a mano no entra.
        let mut d = p.documento();
        d.lotes.lotes[0].vertices[0] = 999;
        assert!(Proyecto::desde(d, "x").is_err());
        let mut d = p.documento();
        let otra = d.lotes.lotes[0].clone();
        d.lotes.lotes.push(otra);
        assert!(Proyecto::desde(d, "x").is_err());
    }
}

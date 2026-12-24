// SPDX-License-Identifier: GPL-3.0-or-later
//! Cambios a mano sobre el terreno. Cada uno da un estado nuevo y la fuente nunca cambia.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use anahi_coord::Plana;
use anahi_formato::PuntoLeido;
use anahi_formato::slm::{self, Clase, Edicion, Fuente};
use anahi_geom::{Punto, Volteo, simplificar, suavizar};

use crate::sistema::utm;
use crate::{Estado, Proyecto};

/// Los puntos de la fuente con sus cambios, y después los agregados.
pub(crate) fn fichas(f: &Fuente, e: &Edicion) -> Arc<Vec<PuntoLeido>> {
    if e.geoide.is_none() && e.agregados.is_empty() && e.cotas.is_empty() && e.desplazamiento == 0.0 {
        return f.puntos.clone();
    }
    let mut v = Vec::with_capacity(f.puntos.len() + e.agregados.len());
    let resta = |i: usize| e.geoide.as_ref().map_or(0.0, |g| g.ondulaciones[i]);
    v.extend(f.puntos.iter().enumerate().map(|(i, p)| PuntoLeido {
        cota: p.cota - resta(i) + e.desplazamiento,
        ..p.clone()
    }));
    v.extend(e.agregados.iter().cloned());
    for (i, z) in &e.cotas {
        v[*i].cota = *z;
    }
    Arc::new(v)
}

/// Resultado de simplificar.
#[derive(Clone, Debug)]
pub struct Simplificado {
    pub estado: Estado,
    pub quedan: usize,
    /// La mayor diferencia entre un punto quitado y la superficie que queda.
    pub error: f64,
}

impl Proyecto {
    fn editado(&self, f: impl FnOnce(&mut Edicion)) -> Estado {
        let mut edicion = Edicion::clone(&self.edicion);
        f(&mut edicion);
        Estado {
            edicion: Arc::new(edicion),
            ..self.estado()
        }
    }

    /// Si el punto se dibuja: los que se quitaron al simplificar no, porque suelen ser casi todos.
    pub fn a_la_vista(&self, i: usize) -> bool {
        self.usado[i] || self.edicion.simplificados.binary_search(&i).is_err()
    }

    /// Usa o deja de usar esos puntos. Uno que se quitó al simplificar también vuelve.
    pub fn usar(&self, puntos: &[usize], si: bool) -> Estado {
        let cuales: HashSet<usize> = puntos.iter().copied().collect();
        let mut e = self.editado(|e| e.simplificados.retain(|i| !cuales.contains(i)));
        e.excluidos.retain(|i| !cuales.contains(i));
        if !si {
            e.excluidos.extend(&cuales);
            e.excluidos.sort_unstable();
        }
        e
    }

    pub fn agregar_puntos(&self, puntos: impl IntoIterator<Item = PuntoLeido>) -> Estado {
        self.editado(|e| {
            e.agregados
                .extend(puntos.into_iter().map(|p| PuntoLeido { linea: 0, ..p }));
        })
    }

    /// Nombre libre para un punto nuevo: el número que sigue al más alto.
    pub fn nombre_libre(&self) -> String {
        let usados = self.fichas.iter().filter_map(|p| p.nombre.parse::<u64>().ok());
        usados.max().unwrap_or(0).saturating_add(1).to_string()
    }

    pub fn cambiar_cotas(&self, cotas: impl IntoIterator<Item = (usize, f64)>) -> Estado {
        self.editado(|e| {
            let mut v: BTreeMap<usize, f64> = e.cotas.iter().copied().collect();
            v.extend(cotas);
            e.cotas = v.into_iter().collect();
        })
    }

    /// Sube todo el terreno, o lo baja si es negativo. Las plataformas y los contornos no cambian.
    pub fn subir(&self, metros: f64) -> Estado {
        // Sumar 0,1 tres veces no puede dejar 0,30000000000000004.
        let mas = |z: f64| ((z + metros) * 1e6).round() / 1e6;
        let mut e = self.editado(|e| {
            e.desplazamiento = mas(e.desplazamiento);
            for z in e
                .cotas
                .iter_mut()
                .map(|(_, z)| z)
                .chain(e.agregados.iter_mut().map(|p| &mut p.cota))
            {
                *z = mas(*z);
            }
        });
        for l in e.lineas.iter_mut().filter(|l| l.clase == Clase::Breakline) {
            for v in &mut l.vertices {
                v.cota = mas(v.cota);
            }
        }
        e
    }

    /// Pasa las cotas del GPS, que son sobre el elipsoide, a cotas sobre el nivel del mar. Si ya se
    /// había usado otro modelo, lo reemplaza. Las plataformas no cambian.
    pub fn con_geoide(&self, modelo: &anahi_grilla::Geoide) -> Result<Estado, String> {
        let utm =
            utm(&self.sistema).ok_or("Para usar un geoide hace falta saber en qué sistema UTM está el terreno.")?;
        let altura = |norte: f64, este: f64| -> Result<f64, String> {
            let g = utm.a_geografica(Plana { norte, este })?;
            modelo
                .ondulacion(g.latitud, g.longitud)
                // A la décima de milímetro: el modelo no da más.
                .map(|n| (n * 1e4).round() / 1e4)
                .ok_or_else(|| format!("el modelo {} no llega hasta ahí", modelo.nombre))
        };
        let mut n = Vec::with_capacity(self.fichas.len());
        for (p, usado) in self.fichas.iter().zip(&self.usado) {
            n.push(match altura(p.norte, p.este) {
                Ok(n) => n,
                // Uno en 0,0 no está en ningún lado, y tampoco se usa.
                Err(_) if !usado => 0.0,
                Err(e) => return Err(format!("El punto {} no se puede pasar: {e}.", p.nombre)),
            });
        }
        let mut e = self.sin_geoide();
        for v in e
            .lineas
            .iter_mut()
            .filter(|l| l.clase == Clase::Breakline)
            .flat_map(|l| &mut l.vertices)
        {
            v.cota -= match v.punto {
                Some(i) => n[i],
                None => altura(v.norte, v.este).map_err(|e| format!("Una breakline no se puede pasar: {e}."))?,
            };
        }
        let edicion = Arc::make_mut(&mut e.edicion);
        for (i, z) in &mut edicion.cotas {
            *z -= n[*i];
        }
        let de_la_fuente = self.fuente.puntos.len();
        for (p, n) in edicion.agregados.iter_mut().zip(&n[de_la_fuente..]) {
            p.cota -= n;
        }
        n.truncate(de_la_fuente);
        edicion.geoide = Some(slm::Geoide {
            modelo: modelo.nombre.clone(),
            sha256: modelo.sha256.clone(),
            ondulaciones: n,
        });
        Ok(e)
    }

    /// Vuelve a las cotas como vinieron del GPS.
    pub fn sin_geoide(&self) -> Estado {
        let mut e = self.estado();
        let Some(g) = Arc::make_mut(&mut e.edicion).geoide.take() else {
            return self.estado();
        };
        // Lo que se agregó después no tiene su altura guardada: en una obra la del punto más cercano es la misma.
        let cerca = |norte: f64, este: f64| {
            let lejos = |p: &PuntoLeido| (p.norte - norte).powi(2) + (p.este - este).powi(2);
            let puntos = self.fuente.puntos.iter().zip(&g.ondulaciones);
            puntos
                .min_by(|a, b| lejos(a.0).total_cmp(&lejos(b.0)))
                .map_or(0.0, |(_, n)| *n)
        };
        for v in e
            .lineas
            .iter_mut()
            .filter(|l| l.clase == Clase::Breakline)
            .flat_map(|l| &mut l.vertices)
        {
            v.cota += match v.punto.and_then(|i| g.ondulaciones.get(i)) {
                Some(n) => *n,
                None => cerca(v.norte, v.este),
            };
        }
        let edicion = Arc::make_mut(&mut e.edicion);
        for (i, z) in &mut edicion.cotas {
            let p = &self.fichas[*i];
            *z += g
                .ondulaciones
                .get(*i)
                .copied()
                .unwrap_or_else(|| cerca(p.norte, p.este));
        }
        for p in &mut edicion.agregados {
            p.cota += cerca(p.norte, p.este);
        }
        e
    }

    pub fn volteo(&self, lugar: [f64; 2]) -> Option<Volteo> {
        self.tin.volteo(lugar)
    }

    /// Cambia un lado por la otra diagonal de sus dos triángulos.
    pub fn voltear(&self, v: &Volteo) -> Estado {
        let absoluto = |l: [[f64; 2]; 2]| l.map(|[x, y]| [self.origen[1] + y, self.origen[0] + x]);
        let (actual, nuevo) = (absoluto(v.actual), absoluto(v.nuevo));
        self.editado(|e| {
            e.lados.retain(|[a, b]| ![[*a, *b], [*b, *a]].contains(&actual));
            e.lados.push(nuevo);
        })
    }

    /// Suaviza la parte del terreno que está adentro de un polígono, sin tocar las breaklines.
    pub fn suavizar(&self, zona: &[[f64; 2]]) -> Result<Estado, String> {
        let lugar = |p: &Punto| (p.x.to_bits(), p.y.to_bits());
        // Si varios puntos comparten el lugar, cambian juntos.
        let mut de: HashMap<_, Vec<usize>> = HashMap::new();
        for (i, p) in self.puntos.iter().enumerate().filter(|(i, _)| self.usado[*i]) {
            de.entry(lugar(p)).or_default().push(i);
        }
        let nuevas = suavizar(&self.tin, |p| {
            de.contains_key(&lugar(p)) && anahi_geom::dentro(zona, [p.x, p.y])
        });
        if nuevas.is_empty() {
            return Err("En esa zona no hay puntos para suavizar.".to_owned());
        }
        let cotas = nuevas.into_iter().flat_map(|(i, z)| {
            let puntos = &de[&lugar(&self.tin.vertices[i])];
            // Al milímetro, como un punto medido.
            puntos.iter().map(move |k| (*k, (z * 1000.0).round() / 1000.0))
        });
        Ok(self.cambiar_cotas(cotas))
    }

    /// Deja de usar los puntos que no hacen falta para que la superficie no cambie más que `error`.
    ///
    /// Quedan siempre los del borde, los de las líneas y los de los lados volteados.
    pub fn simplificar(&self, error: f64) -> Result<Simplificado, String> {
        let entero = if self.edicion.simplificados.is_empty() {
            None
        } else {
            Some(self.con_simplificados(Vec::new())?)
        };
        let p = entero.as_ref().unwrap_or(self);
        let lugar = |p: &Punto| (p.x.to_bits(), p.y.to_bits());
        let mut fijos: HashSet<_> = (p.tin.en_borde().chain(p.tin.en_breakline()))
            .map(|i| lugar(&p.tin.vertices[i]))
            .collect();
        let de_lineas = p.lineas.iter().flat_map(|l| &l.vertices).filter_map(|v| v.punto);
        fijos.extend(de_lineas.map(|i| lugar(&p.puntos[i])));
        let breaklines = crate::quiebres(&p.lineas, &p.trazos);
        fijos.extend(breaklines.iter().flatten().map(&lugar));
        for [n, e] in p.edicion.lados.iter().flatten() {
            fijos.insert(lugar(&Punto {
                x: e - p.origen[0],
                y: n - p.origen[1],
                z: 0.0,
            }));
        }
        let candidatos: Vec<usize> = (0..p.puntos.len())
            .filter(|i| p.usado[*i] && p.tin.cota(p.puntos[*i].x, p.puntos[*i].y).is_some())
            .collect();
        // Varios puntos en un mismo lugar ya son uno solo en la superficie: se compara con esa cota.
        let puntos: Vec<Punto> = (candidatos.iter())
            .filter_map(|i| {
                let q = p.puntos[*i];
                p.tin.cota(q.x, q.y).map(|z| Punto { z, ..q })
            })
            .collect();
        let fijo: Vec<bool> = puntos.iter().map(|q| fijos.contains(&lugar(q))).collect();
        let mut queda = simplificar(&puntos, &fijo, &breaklines, error).map_err(|e| e.to_string())?;
        // La superficie de verdad tiene además lados fijos y borde: se mide en ella y se agrega lo que falte.
        loop {
            let fuera = (candidatos.iter().zip(&queda)).filter(|(_, q)| !**q).map(|(i, _)| *i);
            let mut nuevo = p.con_simplificados(fuera.collect())?;
            let mut peor: f64 = 0.0;
            let mut faltan = 0;
            for (q, si) in puntos.iter().zip(&mut queda).filter(|(_, si)| !**si) {
                match nuevo.tin.cota(q.x, q.y).map(|z| (z - q.z).abs()) {
                    Some(e) if e <= error => peor = peor.max(e),
                    _ => (*si, faltan) = (true, faltan + 1),
                }
            }
            if faltan == 0 {
                Arc::make_mut(&mut nuevo.edicion).error_simplificado = Some(error);
                return Ok(Simplificado {
                    quedan: nuevo.en_uso(),
                    estado: Estado {
                        edicion: nuevo.edicion,
                        ..self.estado()
                    },
                    error: peor,
                });
            }
        }
    }

    /// Vuelve a usar los puntos que se quitaron al simplificar.
    pub fn sin_simplificar(&self) -> Estado {
        self.editado(|e| {
            e.simplificados.clear();
            e.error_simplificado = None;
        })
    }

    fn con_simplificados(&self, simplificados: Vec<usize>) -> Result<Self, String> {
        let edicion = Arc::new(Edicion {
            simplificados,
            error_simplificado: None,
            ..Edicion::clone(&self.edicion)
        });
        let mut p = Self::armar(
            self.fuente.clone(),
            edicion,
            self.excluidos.clone(),
            self.lineas.clone(),
            self.repetidos,
        )?;
        p.tin.limitar(self.lado_maximo);
        Ok(p)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {

    use super::*;
    use crate::historial::Historial;

    /// Aplica un cambio, lo deshace y lo rehace, y comprueba que las breaklines no se movieron.
    fn aplicar(p: &mut Proyecto, e: Estado) {
        let (antes, tin) = (p.estado(), (p.tin.vertices.clone(), p.tin.caras.clone()));
        let mut h = Historial::nuevo(antes.clone());
        p.aplicar(e).unwrap();
        assert!(p.estado() != antes);
        h.anotar(p.estado());
        p.aplicar(h.mover(false).unwrap()).unwrap();
        assert_eq!(p.estado(), antes);
        assert!((p.tin.vertices.clone(), p.tin.caras.clone()) == tin);
        p.aplicar(h.mover(true).unwrap()).unwrap();
        // Los lados de cada breakline siguen siendo lados de triángulos.
        for (l, t) in p.lineas.iter().zip(&p.trazos) {
            for w in t.windows(2).filter(|_| l.clase == Clase::Breakline) {
                let medio = [f64::midpoint(w[0].1.x, w[1].1.x), f64::midpoint(w[0].1.y, w[1].1.y)];
                let z = f64::midpoint(w[0].1.z, w[1].1.z);
                assert!((p.tin.cota(medio[0], medio[1]).unwrap() - z).abs() < 1e-6);
                assert!(p.volteo(medio).is_none());
            }
        }
        // Y el archivo guarda lo mismo.
        let q = Proyecto::desde(p.documento(), "x").unwrap();
        assert!(q.estado() == p.estado() && q.volumen() == p.volumen());
    }

    #[test]
    fn cada_cambio_se_deshace_y_respeta_las_breaklines() {
        let mut p = Proyecto::ejemplo().unwrap();
        let c = p.centro();
        // Agregar.
        let nuevo = PuntoLeido {
            linea: 9,
            nombre: p.nombre_libre(),
            norte: p.origen[1] + c[1] + 0.123,
            este: p.origen[0] + c[0] + 0.077,
            cota: 120.0,
            codigo: "X".to_owned(),
        };
        let e = p.agregar_puntos([nuevo]);
        aplicar(&mut p, e);
        assert_eq!((p.puntos.len(), p.fichas[1420].nombre.as_str()), (1421, "1421"));
        assert!((p.tin.cota(c[0] + 0.077, c[1] + 0.123).unwrap() - 120.0).abs() < 1e-6);
        // Corregir una cota y sacar un punto.
        let e = p.cambiar_cotas([(700, 130.0), (1420, 121.0)]);
        aplicar(&mut p, e);
        assert_eq!((p.puntos[700].z, p.puntos[1420].z), (130.0, 121.0));
        let e = p.usar(&[700, 1420], false);
        aplicar(&mut p, e);
        assert_eq!((p.excluidos.clone(), p.en_uso()), (vec![700, 1420], 1419));
        // Subir todo.
        let (z, area) = (p.tin.cota(c[0], c[1]).unwrap(), p.resumen.area_real);
        let e = p.subir(0.35);
        aplicar(&mut p, e);
        assert!((p.tin.cota(c[0], c[1]).unwrap() - z - 0.35).abs() < 1e-9);
        assert!((p.resumen.area_real - area).abs() < 1e-6);
        // Voltear, y volver a voltear el mismo lado.
        let v = p.volteo([c[0] + 5.0, c[1] + 3.0]).unwrap();
        let caras = p.tin.caras.len();
        let e = p.voltear(&v);
        aplicar(&mut p, e);
        let medio = |l: [[f64; 2]; 2]| [f64::midpoint(l[0][0], l[1][0]), f64::midpoint(l[0][1], l[1][1])];
        let w = p.volteo(medio(v.nuevo)).unwrap();
        assert!(w.distancia < 1e-6 && caras == p.tin.caras.len());
        let mismo = |a: [[f64; 2]; 2], b: [[f64; 2]; 2]| a == b || a == [b[1], b[0]];
        assert!(mismo(w.actual, v.nuevo) && mismo(w.nuevo, v.actual));
        let e = p.voltear(&w);
        aplicar(&mut p, e);
        // Suavizar baja la pendiente máxima y solo cambia la zona.
        let zona = [[-20.0, -20.0], [20.0, -20.0], [20.0, 20.0], [-20.0, 20.0]].map(|q| [c[0] + q[0], c[1] + q[1]]);
        let antes = p.puntos.clone();
        let e = p.suavizar(&zona).unwrap();
        aplicar(&mut p, e);
        let movidos = (antes.iter().zip(&p.puntos)).filter(|(a, b)| a != b);
        let movidos: Vec<_> = movidos.map(|(a, _)| *a).collect();
        assert!(movidos.len() > 30, "{}", movidos.len());
        assert!(movidos.iter().all(|q| anahi_geom::dentro(&zona, [q.x, q.y])));
        assert!(p.suavizar(&zona.map(|q| [q[0] + 1e4, q[1]])).is_err());
    }

    /// La memoria y el JSON dicen lo que se tocó.
    #[test]
    fn la_memoria_cuenta_los_cambios() {
        let mut p = Proyecto::ejemplo().unwrap();
        p.aplicar(p.cambiar_cotas([(3, 105.0)])).unwrap();
        p.aplicar(p.subir(-0.5)).unwrap();
        p.aplicar(p.simplificar(0.1).unwrap().estado).unwrap();
        let c = p.resultados().fuente.cambios;
        assert_eq!(
            (c.cotas_corregidas, c.desplazamiento_vertical),
            (vec!["4".to_owned()], -0.5)
        );
        assert!(c.simplificados > 500 && c.error_al_simplificar == Some(0.1));
        let datos = format!("{:?}", p.memoria(crate::fecha::local()).parametros);
        for que in [
            "Puntos con la cota corregida",
            "Desplazamiento vertical del terreno",
            "Error máximo al simplificar",
        ] {
            assert!(datos.contains(que), "{que}");
        }
        assert!(!datos.contains("agregados"));
    }

    #[test]
    fn simplificar_no_pasa_el_error() {
        let mut p = Proyecto::ejemplo().unwrap();
        let (area, n) = (p.resumen.area, p.en_uso());
        let tin = p.con_simplificados(Vec::new()).unwrap().tin;
        let mut anterior = n;
        for error in [0.02, 0.1, 0.5] {
            let s = p.simplificar(error).unwrap();
            assert!(
                s.error <= error && s.quedan < anterior,
                "{error}: {} {}",
                s.error,
                s.quedan
            );
            anterior = s.quedan;
            aplicar(&mut p, s.estado);
            assert_eq!(p.en_uso(), s.quedan);
            // Medido de nuevo en cada punto quitado, y el borde no se movió.
            let peor = (p.edicion.simplificados.iter().map(|i| p.puntos[*i]))
                .map(|q| (p.tin.cota(q.x, q.y).unwrap() - tin.cota(q.x, q.y).unwrap()).abs())
                .fold(0.0, f64::max);
            assert!(peor == s.error, "{peor} {}", s.error);
            assert!((p.resumen.area - area).abs() < 1e-6);
        }
        let e = p.usar(&[p.edicion.simplificados[0]], true);
        aplicar(&mut p, e);
        assert_eq!(p.en_uso(), anterior + 1);
        let e = p.sin_simplificar();
        aplicar(&mut p, e);
        assert_eq!(p.en_uso(), n);
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later
//! De estaciones y visuales a coordenadas.
//!
//! Distancia corregida `D = D₀ · (1 + ppm · 10⁻⁶) + constante`. Con curvatura y refracción, para
//! `Y = D · sen z` y `X = D · cos z`: horizontal `Y − A·X·Y` y desnivel `X + B·Y²`, donde
//! `A = (1 − k/2) / R` y `B = (1 − k) / 2R` (Leica TS03, manual de usuario, «Reduction Formulas»).

use std::collections::{HashMap, HashSet};

use anahi_formato::{Lectura, PuntoLeido};

use crate::{Coordenadas, Distancia, Estacion, Levantamiento, Orientacion, Origen, Visual, normalizar};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ajustes {
    /// Coeficiente de refracción; `None` calcula sobre un plano, sin curvatura ni refracción.
    pub refraccion: Option<f64>,
    pub radio_tierra: f64,
    /// Diferencia, en metros, desde la que dos mediciones de un punto no se promedian y se avisa.
    pub tolerancia: f64,
    /// Diferencia, en metros, con las coordenadas que calculó el equipo desde la que se avisa.
    pub tolerancia_equipo: f64,
}

impl Default for Ajustes {
    fn default() -> Self {
        Self {
            refraccion: Some(0.13),
            radio_tierra: 6.378e6,
            tolerancia: 0.05,
            tolerancia_equipo: 0.01,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Calculo {
    pub lectura: Lectura,
    /// Línea y texto de lo que conviene revisar aunque haya dado coordenadas.
    pub avisos: Vec<(usize, String)>,
}

/// Error de índice y colimación más grande que se acepta entre directa e inversa, en grados.
const ENTRE_CARAS: f64 = 0.1;

/// Visual ya reducida a directa.
#[derive(Clone, Copy)]
struct Directa {
    circulo: f64,
    cenital: f64,
    distancia: f64,
    horizontal: bool,
    altura_prisma: Option<f64>,
    inversa: bool,
    reducida: bool,
}

struct Resuelta {
    coordenadas: Coordenadas,
    correccion: Option<f64>,
}

struct Punto {
    linea: usize,
    nombre: String,
    codigo: String,
    coordenadas: Coordenadas,
}

fn es_inversa(v: &Visual) -> bool {
    v.cenital.map_or(v.inversa, |z| z > 180.0)
}

fn circulo_directo(v: &Visual) -> Option<f64> {
    v.circulo.map(|c| normalizar(if es_inversa(v) { c - 180.0 } else { c }))
}

fn directa(v: &Visual) -> Option<Directa> {
    if v.desplazada {
        return None;
    }
    let z = v.cenital?;
    let (distancia, horizontal) = match v.distancia? {
        Distancia::Inclinada(d) => (d * (1.0 + v.ppm * 1e-6) + v.constante_prisma, false),
        Distancia::Horizontal(d) => (d, true),
    };
    Some(Directa {
        circulo: circulo_directo(v)?,
        cenital: if z > 180.0 { 360.0 - z } else { z },
        distancia,
        horizontal,
        altura_prisma: if v.reducida { Some(0.0) } else { v.altura_prisma },
        inversa: es_inversa(v),
        reducida: v.reducida,
    })
}

/// Diferencia de ángulos con signo, entre −180 y 180.
fn diferencia(a: f64, b: f64) -> f64 {
    normalizar(a - b + 180.0) - 180.0
}

/// Promedio de ángulos cercanos, que puede cruzar el cero.
fn promedio_angular(angulos: &[f64]) -> Option<f64> {
    let primero = *angulos.first()?;
    let suma: f64 = angulos.iter().map(|a| diferencia(*a, primero)).sum();
    Some(normalizar(primero + suma / angulos.len() as f64))
}

/// Promedia primero cada posición y después las dos: así se cancelan los errores de índice y
/// colimación aunque haya más lecturas de un lado que del otro.
fn promediar(visuales: &[Directa]) -> Option<Directa> {
    let media = |vs: &[Directa]| -> Option<Directa> {
        let primera = *vs.first()?;
        let n = vs.len() as f64;
        let alturas: Option<Vec<f64>> = vs.iter().map(|v| v.altura_prisma).collect();
        Some(Directa {
            circulo: promedio_angular(&vs.iter().map(|v| v.circulo).collect::<Vec<_>>())?,
            cenital: vs.iter().map(|v| v.cenital).sum::<f64>() / n,
            distancia: vs.iter().map(|v| v.distancia).sum::<f64>() / n,
            altura_prisma: alturas.map(|a| a.iter().sum::<f64>() / n),
            ..primera
        })
    };
    let (inversas, directas): (Vec<Directa>, Vec<Directa>) = visuales.iter().partition(|v| v.inversa);
    let caras: Vec<Directa> = [media(&directas), media(&inversas)].into_iter().flatten().collect();
    media(&caras)
}

fn distancia_en_planta(a: Coordenadas, b: Coordenadas) -> f64 {
    (a.norte - b.norte).hypot(a.este - b.este)
}

/// La mayor entre la diferencia en planta y la de cota, si las dos la tienen.
fn separacion(a: Coordenadas, b: Coordenadas) -> f64 {
    let dz = a.cota.zip(b.cota).map_or(0.0, |(p, q)| (p - q).abs());
    distancia_en_planta(a, b).max(dz)
}

fn ubicar(v: Directa, estacion: &Estacion, r: &Resuelta, ajustes: &Ajustes) -> Option<Coordenadas> {
    let acimut = if v.reducida {
        v.circulo
    } else {
        v.circulo + r.correccion?
    };
    let (seno, coseno) = v.cenital.to_radians().sin_cos();
    let (mut horizontal, mut desnivel) = if v.horizontal {
        (v.distancia, v.distancia * coseno / seno)
    } else {
        let d = v.distancia * estacion.factor_distancia;
        (d * seno, d * coseno)
    };
    // Una visual reducida ya trae la curvatura; una distancia horizontal, la parte que le toca.
    if let Some(k) = ajustes.refraccion.filter(|_| !v.reducida) {
        let (x, y) = (desnivel, horizontal);
        desnivel = x + (1.0 - k) / (2.0 * ajustes.radio_tierra) * y * y;
        if !v.horizontal {
            horizontal = y - (1.0 - k / 2.0) / ajustes.radio_tierra * x * y;
        }
    }
    horizontal *= estacion.factor_escala;
    let alturas = if v.reducida {
        Some(0.0)
    } else {
        estacion.altura_instrumento.zip(v.altura_prisma).map(|(i, p)| i - p)
    };
    let (s, c) = acimut.to_radians().sin_cos();
    let coordenadas = Coordenadas {
        norte: r.coordenadas.norte + horizontal * c,
        este: r.coordenadas.este + horizontal * s,
        cota: r.coordenadas.cota.zip(alturas).map(|(z, a)| z + a + desnivel),
    };
    (coordenadas.norte.is_finite() && coordenadas.este.is_finite()).then_some(coordenadas)
}

/// Puntos ya disponibles mientras se resuelven las estaciones, del más al menos confiable.
#[derive(Default)]
struct Catalogo {
    ingresados: HashMap<String, Coordenadas>,
    calculados: HashMap<String, Coordenadas>,
    equipo: HashMap<String, Coordenadas>,
}

impl Catalogo {
    fn buscar(&self, nombre: &str, con_equipo: bool) -> Option<Coordenadas> {
        self.ingresados
            .get(nombre)
            .or_else(|| self.calculados.get(nombre))
            .or_else(|| self.equipo.get(nombre).filter(|_| con_equipo))
            .copied()
    }
}

/// `Err` dice qué falta; puede aparecer al resolver otra estación.
fn resolver(e: &Estacion, catalogo: &Catalogo, con_equipo: bool) -> Result<Resuelta, String> {
    let nombre = &e.nombre;
    let coordenadas = match e.coordenadas.or_else(|| catalogo.buscar(nombre, con_equipo)) {
        Some(c) => c,
        None if nombre.is_empty() => return Err("La visual no tiene una estación antes".to_owned()),
        None => return Err(format!("La estación {nombre} no tiene coordenadas")),
    };
    // Con visuales ya reducidas no hace falta orientar.
    let solo_reducidas = e.visuales.iter().all(|v| v.reducida);
    let correccion = match &e.orientacion {
        Orientacion::CirculoOrientado => Ok(0.0),
        Orientacion::Correccion(c) => Ok(*c),
        Orientacion::Referencia { punto, acimut, circulo } => {
            let lecturas: Vec<f64> = e
                .visuales
                .iter()
                .filter(|v| v.punto == *punto && !v.reducida && !v.desplazada)
                .filter_map(circulo_directo)
                .collect();
            let circulo = circulo
                .or_else(|| promedio_angular(&lecturas))
                .ok_or_else(|| format!("La estación {nombre} no tiene visual a su referencia {punto}"));
            let acimut = match acimut {
                Some(a) => Ok(*a),
                None => match catalogo.buscar(punto, con_equipo) {
                    Some(p) if distancia_en_planta(p, coordenadas) > 1e-3 => Ok((p.este - coordenadas.este)
                        .atan2(p.norte - coordenadas.norte)
                        .to_degrees()),
                    Some(_) => Err(format!(
                        "La estación {nombre} y su referencia {punto} están en el mismo lugar"
                    )),
                    None => Err(format!(
                        "La referencia {punto} de la estación {nombre} no tiene coordenadas"
                    )),
                },
            };
            circulo.and_then(|c| acimut.map(|a| a - c))
        }
    };
    match correccion {
        Ok(c) => Ok(Resuelta {
            coordenadas,
            correccion: Some(c),
        }),
        Err(_) if solo_reducidas => Ok(Resuelta {
            coordenadas,
            correccion: None,
        }),
        Err(motivo) => Err(motivo),
    }
}

/// Visuales de una estación juntas por punto, en el orden en que aparecen.
fn por_punto(e: &Estacion) -> Vec<Vec<&Visual>> {
    let mut lugar: HashMap<&str, usize> = HashMap::new();
    let mut grupos: Vec<Vec<&Visual>> = Vec::new();
    for v in &e.visuales {
        let i = *lugar.entry(v.punto.as_str()).or_insert_with(|| {
            grupos.push(Vec::new());
            grupos.len() - 1
        });
        grupos[i].push(v);
    }
    grupos
}

fn motivo(v: &Visual) -> &'static str {
    if v.desplazada {
        "tiene un desplazamiento que Solum no interpreta"
    } else if v.distancia.is_none() {
        "no tiene distancia"
    } else if v.cenital.is_none() {
        "no tiene ángulo vertical"
    } else {
        "no tiene ángulo horizontal"
    }
}

/// Dos visuales al mismo punto que se pueden promediar.
fn coinciden(a: (&Directa, Coordenadas), b: (&Directa, Coordenadas), tolerancia: f64) -> bool {
    if a.0.inversa == b.0.inversa {
        separacion(a.1, b.1) <= tolerancia
    } else {
        diferencia(a.0.circulo, b.0.circulo).abs() <= ENTRE_CARAS
            && (a.0.cenital - b.0.cenital).abs() <= ENTRE_CARAS
            && (a.0.distancia - b.0.distancia).abs() <= tolerancia
    }
}

#[derive(Default)]
struct Salida {
    medidos: Vec<Punto>,
    errores: Vec<(usize, String)>,
    avisos: Vec<(usize, String)>,
}

impl Salida {
    /// Sin cálculo posible quedan las coordenadas del equipo, si el archivo las trae.
    fn sin_calculo(&mut self, grupo: &[&Visual], motivo: impl Fn(&Visual) -> String) {
        if let Some((v, c)) = grupo.iter().find_map(|v| v.equipo.map(|c| (v, c))) {
            self.avisos.push((
                v.linea,
                format!("El punto {} usa las coordenadas del equipo: {}", v.punto, motivo(v)),
            ));
            self.medidos.push(Punto {
                linea: v.linea,
                nombre: v.punto.clone(),
                codigo: v.codigo.clone(),
                coordenadas: c,
            });
        } else {
            self.errores.extend(grupo.iter().map(|v| (v.linea, motivo(v))));
        }
    }
}

fn medir(e: &Estacion, r: &Resuelta, ajustes: &Ajustes, ingresados: &HashMap<String, Coordenadas>, s: &mut Salida) {
    let referencia = match &e.orientacion {
        Orientacion::Referencia { punto, .. } => Some(punto.as_str()),
        _ => None,
    };
    let mut peor: Option<(f64, &Visual)> = None;
    for grupo in por_punto(e) {
        let mut utiles: Vec<(&Visual, Directa, Coordenadas)> = grupo
            .iter()
            .filter_map(|v| directa(v).and_then(|d| ubicar(d, e, r, ajustes).map(|c| (*v, d, c))))
            .collect();
        // El mismo dato puede venir crudo y reducido; el crudo admite correcciones de altura.
        if utiles.iter().any(|(_, d, _)| !d.reducida) {
            utiles.retain(|(_, d, _)| !d.reducida);
        }
        if utiles.iter().any(|(_, d, _)| !d.horizontal) {
            utiles.retain(|(_, d, _)| !d.horizontal);
        }
        let Some((primera, directa_1, coordenadas_1)) = utiles.first() else {
            let nombre = grupo.first().map_or("", |v| v.punto.as_str());
            // Una visual de solo ángulos a un punto con coordenadas orienta o controla: no falta nada.
            let solo_angulos = grupo.iter().all(|v| v.distancia.is_none() && !v.desplazada);
            if !(solo_angulos && (referencia == Some(nombre) || ingresados.contains_key(nombre))) {
                s.sin_calculo(&grupo, |v| format!("La visual al punto {} {}", v.punto, motivo(v)));
            }
            continue;
        };
        let codigo = |v: &Visual| {
            let otro = grupo.iter().find(|o| !o.codigo.is_empty());
            if v.codigo.is_empty() {
                otro.map_or_else(String::new, |o| o.codigo.clone())
            } else {
                v.codigo.clone()
            }
        };
        let juntas = utiles
            .iter()
            .all(|(_, d, c)| coinciden((directa_1, *coordenadas_1), (d, *c), ajustes.tolerancia));
        let promedio = promediar(&utiles.iter().map(|(_, d, _)| *d).collect::<Vec<_>>())
            .filter(|_| juntas)
            .and_then(|d| ubicar(d, e, r, ajustes));
        let resultados: Vec<(&Visual, Coordenadas)> = match promedio {
            Some(c) => vec![(*primera, c)],
            None => {
                s.avisos.push((
                    primera.linea,
                    format!(
                        "El punto {} se midió {} veces desde {} y no coincide: quedan separados",
                        primera.punto,
                        utiles.len(),
                        e.nombre
                    ),
                ));
                utiles.iter().map(|(v, _, c)| (*v, *c)).collect()
            }
        };
        for (v, c) in resultados {
            if let Some(q) = v.equipo {
                let d = separacion(c, q);
                if d > ajustes.tolerancia_equipo && peor.is_none_or(|(p, _)| d > p) {
                    peor = Some((d, v));
                }
            }
            s.medidos.push(Punto {
                linea: v.linea,
                nombre: v.punto.clone(),
                codigo: codigo(v),
                coordenadas: c,
            });
        }
    }
    if let Some((d, v)) = peor {
        s.avisos.push((
            v.linea,
            format!(
                "Desde la estación {} hay hasta {} m de diferencia con las coordenadas del equipo (punto {})",
                e.nombre,
                metros(d),
                v.punto
            ),
        ));
    }
}

fn metros(v: f64) -> String {
    format!("{v:.3}").replace('.', ",")
}

/// Calcula las coordenadas de todo el levantamiento. Los errores de lectura pasan a la salida.
///
/// Los datos de partida mandan sobre lo medido, y lo medido sobre lo que calculó el equipo.
pub fn calcular(l: &Levantamiento, ajustes: &Ajustes) -> Calculo {
    let mut catalogo = Catalogo::default();
    for c in &l.conocidos {
        match c.origen {
            Origen::Ingresado => {
                catalogo.ingresados.entry(c.nombre.clone()).or_insert(c.coordenadas);
            }
            // La última es la definitiva: el equipo corrige a medida que avanza.
            Origen::Equipo => {
                catalogo.equipo.insert(c.nombre.clone(), c.coordenadas);
            }
        }
    }
    for e in l.estaciones.iter().filter(|e| !e.nombre.is_empty()) {
        if let Some(c) = e.coordenadas {
            catalogo.ingresados.entry(e.nombre.clone()).or_insert(c);
        }
    }

    let mut salida = Salida {
        errores: l.errores.clone(),
        avisos: l.avisos.clone(),
        ..Salida::default()
    };
    // Una estación puede apoyarse en otra que está más adelante en el archivo. Las coordenadas del
    // equipo entran recién cuando no queda otra, para que una corrección llegue a toda la poligonal.
    let mut pendientes: Vec<&Estacion> = l.estaciones.iter().collect();
    let mut con_equipo = false;
    while !pendientes.is_empty() {
        let hallada = pendientes
            .iter()
            .enumerate()
            .find_map(|(i, e)| resolver(e, &catalogo, con_equipo).ok().map(|r| (i, r)));
        if let Some((i, r)) = hallada {
            let e = pendientes.remove(i);
            let desde = salida.medidos.len();
            medir(e, &r, ajustes, &catalogo.ingresados, &mut salida);
            for p in &salida.medidos[desde..] {
                catalogo.calculados.entry(p.nombre.clone()).or_insert(p.coordenadas);
            }
            con_equipo = false;
        } else if con_equipo {
            break;
        } else {
            con_equipo = true;
        }
    }
    for e in pendientes {
        let falta = resolver(e, &catalogo, true).err().unwrap_or_default();
        if e.visuales.is_empty() {
            salida.errores.push((e.linea, falta));
            continue;
        }
        for grupo in por_punto(e) {
            salida.sin_calculo(&grupo, |v| {
                format!("El punto {} no se puede calcular. {falta}", v.punto)
            });
        }
    }
    reunir(l, &catalogo, salida, ajustes)
}

/// Junta datos de partida, estaciones, mediciones y coordenadas del equipo sin repetir puntos.
fn reunir(l: &Levantamiento, catalogo: &Catalogo, salida: Salida, ajustes: &Ajustes) -> Calculo {
    let Salida {
        medidos,
        errores,
        mut avisos,
    } = salida;
    let mut puntos: Vec<Punto> = Vec::new();
    let nuevo = |linea, nombre: &str, codigo: &str, coordenadas| Punto {
        linea,
        nombre: nombre.to_owned(),
        codigo: codigo.to_owned(),
        coordenadas,
    };
    for c in l.conocidos.iter().filter(|c| c.origen == Origen::Ingresado) {
        puntos.push(nuevo(c.linea, &c.nombre, &c.codigo, c.coordenadas));
    }
    for e in l.estaciones.iter().filter(|e| !e.nombre.is_empty()) {
        if let Some(c) = e.coordenadas {
            puntos.push(nuevo(e.linea, &e.nombre, "", c));
        }
    }
    let medidos_nombres: HashSet<String> = medidos.iter().map(|p| p.nombre.clone()).collect();
    for p in medidos {
        match catalogo.ingresados.get(&p.nombre) {
            Some(dato) => {
                let d = separacion(p.coordenadas, *dato);
                if d > ajustes.tolerancia {
                    avisos.push((
                        p.linea,
                        format!(
                            "El punto {} medido difiere {} m de sus coordenadas de partida, que son las que quedan",
                            p.nombre,
                            metros(d)
                        ),
                    ));
                }
                // En un dato de partida sin cota, la medida la completa.
                if dato.cota.is_none() && p.coordenadas.cota.is_some() {
                    let completas = Coordenadas {
                        cota: p.coordenadas.cota,
                        ..*dato
                    };
                    for q in puntos.iter_mut().filter(|q| q.nombre == p.nombre) {
                        if q.coordenadas.cota.is_none() {
                            q.coordenadas = completas;
                        }
                    }
                }
            }
            None => puntos.push(p),
        }
    }
    for c in l.conocidos.iter().filter(|c| c.origen == Origen::Equipo) {
        if !medidos_nombres.contains(&c.nombre) && !catalogo.ingresados.contains_key(&c.nombre) {
            puntos.push(nuevo(c.linea, &c.nombre, &c.codigo, c.coordenadas));
        }
    }

    puntos.sort_by_key(|p| p.linea);
    let mut calculo = Calculo {
        lectura: Lectura {
            errores,
            ..Lectura::default()
        },
        avisos,
    };
    let mut vistos: HashMap<String, Vec<Coordenadas>> = HashMap::new();
    for p in puntos {
        let previos = vistos.entry(p.nombre.clone()).or_default();
        // Medio milímetro: la misma coordenada escrita dos veces.
        if previos.iter().any(|q| separacion(*q, p.coordenadas) < 5e-4) {
            continue;
        }
        if !previos.is_empty() {
            calculo.avisos.push((
                p.linea,
                format!("El nombre {} está repetido con otras coordenadas", p.nombre),
            ));
        }
        previos.push(p.coordenadas);
        match p.coordenadas.cota {
            Some(cota) => calculo.lectura.puntos.push(PuntoLeido {
                linea: p.linea,
                nombre: p.nombre,
                norte: p.coordenadas.norte,
                este: p.coordenadas.este,
                cota,
                codigo: p.codigo,
            }),
            None => calculo.lectura.errores.push((
                p.linea,
                format!(
                    "El punto {} no tiene cota: falta la de su estación, la altura del instrumento o la del prisma",
                    p.nombre
                ),
            )),
        }
    }
    calculo.lectura.errores.sort_by_key(|e| e.0);
    calculo.avisos.sort_by_key(|a| a.0);
    calculo
}

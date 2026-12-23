// SPDX-License-Identifier: GPL-3.0-or-later
//! SDR de Sokkia, versiones SDR33 y SDR2x, que también exportan equipos de otras marcas.
//!
//! Fuentes: «Record Formats (SDR 2x/33)» del manual del Nikon DTM-350 (columnas y unidades) y *SDR Software
//! Reference Manual* de Sokkia (qué corrección lleva cada vista). Los registros son de ancho fijo: tipo (1-2),
//! origen del dato (3-4) y campos, de 16 columnas en SDR33 y de 10, con puntos de 4, en SDR2x.
//!
//! - `F1` y `F2`: directa e inversa, con prisma y atmósfera ya aplicados; faltan alturas y orientación.
//! - `MC`: medida y corregida, de marca a marca y con acimut.

use std::collections::BTreeMap;

use crate::{
    Coordenadas, Distancia, Estacion, Formato, Levantamiento, Orientacion, Origen, PuntoConocido, Visual, normalizar,
    numero, sin_relleno,
};

/// Recorre los campos de un registro. Los que faltan al final quedan vacíos.
struct Campos<'a> {
    resto: &'a [char],
    ancho_punto: usize,
    ancho_valor: usize,
}

impl Campos<'_> {
    fn texto(&mut self, ancho: usize) -> String {
        let (campo, resto) = self.resto.split_at(ancho.min(self.resto.len()));
        self.resto = resto;
        campo.iter().collect::<String>().trim().to_owned()
    }

    fn punto(&mut self) -> String {
        let nombre = self.texto(self.ancho_punto);
        if nombre.chars().all(|c| c.is_ascii_digit()) {
            sin_relleno(&nombre)
        } else {
            nombre
        }
    }

    fn valor(&mut self, que: &str) -> Result<Option<f64>, String> {
        let campo = self.texto(self.ancho_valor);
        numero(&campo).map_err(|e| format!("{que}: {e}"))
    }

    fn coordenadas(&mut self) -> Result<Coordenadas, String> {
        let norte = self.valor("Norte")?.ok_or("Falta el norte")?;
        let este = self.valor("Este")?.ok_or("Falta el este")?;
        Ok(Coordenadas {
            norte,
            este,
            cota: self.valor("Cota")?,
        })
    }
}

struct Lector {
    l: Levantamiento,
    a_grados: f64,
    desde_horizonte: bool,
    factor_escala: f64,
    altura_prisma: Option<f64>,
    /// Tipos de registro que no se usan: primera línea y cantidad.
    ajenos: BTreeMap<String, (usize, usize)>,
}

impl Lector {
    fn estacion(&mut self, nombre: &str) -> Result<&mut Estacion, String> {
        match self.l.estaciones.last_mut() {
            Some(e) if e.nombre == nombre => Ok(e),
            _ => Err(format!("La estación {nombre} no está definida antes de esta línea")),
        }
    }

    fn registro(&mut self, linea: usize, tipo: &str, c: &mut Campos) -> Result<(), String> {
        let (numero, origen) = tipo.split_at_checked(2).ok_or("El registro está cortado")?;
        match numero {
            "01" => {
                // Cincuenta columnas: la 51 dice desde dónde se cuenta el ángulo vertical.
                c.texto(46);
                self.desde_horizonte = c.texto(1) == "2";
            }
            "02" => {
                let nombre = c.punto();
                let coordenadas = c.coordenadas()?;
                let mut e = Estacion::nueva(linea, &nombre);
                e.coordenadas = Some(coordenadas);
                e.altura_instrumento = c.valor("Altura del instrumento")?;
                e.factor_escala = self.factor_escala;
                self.l.estaciones.push(e);
            }
            "03" => self.altura_prisma = c.valor("Altura del prisma")?,
            "06" => {
                self.factor_escala = c.valor("Factor de escala")?.unwrap_or(1.0);
                if self.factor_escala <= 0.0 {
                    self.factor_escala = 1.0;
                    return Err("El factor de escala tiene que ser mayor que cero".to_owned());
                }
            }
            "07" => {
                let (nombre, punto) = (c.punto(), c.punto());
                let a_grados = self.a_grados;
                let acimut = c.valor("Acimut")?.map(|a| normalizar(a * a_grados));
                let circulo = c.valor("Ángulo horizontal")?.map(|a| normalizar(a * a_grados));
                let e = self.estacion(&nombre)?;
                // Otra referencia después de medir no cambia lo ya medido: empieza otro estacionamiento.
                if !e.visuales.is_empty() {
                    let otra = Estacion {
                        linea,
                        visuales: Vec::new(),
                        ..e.clone()
                    };
                    self.l.estaciones.push(otra);
                }
                self.estacion(&nombre)?.orientacion = Orientacion::Referencia { punto, acimut, circulo };
            }
            "08" => {
                let nombre = c.punto();
                let coordenadas = c.coordenadas()?;
                self.l.conocidos.push(PuntoConocido {
                    linea,
                    nombre,
                    coordenadas,
                    codigo: c.texto(16),
                    origen: if origen == "KI" {
                        Origen::Ingresado
                    } else {
                        Origen::Equipo
                    },
                });
            }
            "09" => {
                if !matches!(origen, "F1" | "F2" | "MC") {
                    return Err(format!("Solum no conoce las observaciones de tipo «{origen}»"));
                }
                let (nombre, punto) = (c.punto(), c.punto());
                let mut v = Visual::nueva(linea, &punto);
                v.distancia = c.valor("Distancia")?.filter(|d| *d > 0.0).map(Distancia::Inclinada);
                let desde_horizonte = self.desde_horizonte;
                v.cenital = c
                    .valor("Ángulo vertical")?
                    .map(|a| a * self.a_grados)
                    .map(|a| normalizar(if desde_horizonte { 90.0 - a } else { a }));
                v.circulo = c.valor("Ángulo horizontal")?.map(|a| normalizar(a * self.a_grados));
                v.codigo = c.texto(16);
                v.altura_prisma = self.altura_prisma;
                v.inversa = origen == "F2";
                v.reducida = origen == "MC";
                self.estacion(&nombre)?.visuales.push(v);
            }
            // Trabajo y notas: texto libre.
            "10" | "13" => {}
            _ => {
                self.ajenos.entry(tipo.to_owned()).or_insert((linea, 0)).1 += 1;
            }
        }
        Ok(())
    }
}

pub fn leer(texto: &str) -> Result<Levantamiento, String> {
    let mut lineas = texto
        .lines()
        .enumerate()
        .map(|(i, l)| (i + 1, l))
        .filter(|(_, l)| !l.trim().is_empty());
    let Some((linea_cabecera, cabecera)) = lineas.next() else {
        return Err("El archivo está vacío.".to_owned());
    };
    let version = cabecera
        .strip_prefix("00NM")
        .ok_or("El SDR no empieza con su cabecera (00NM).")?;
    let (ancho_punto, ancho_valor) = if version.starts_with("SDR33") {
        (16, 16)
    } else if version.starts_with("SDR2") {
        (4, 10)
    } else {
        let version: String = version.chars().take(16).collect();
        return Err(format!(
            "Solum lee SDR33 y SDR2x, y este archivo es «{}».",
            version.trim()
        ));
    };
    let unidades: Vec<char> = cabecera.chars().skip(40).take(5).collect();
    let a_grados = match unidades.first() {
        Some('1') => 1.0,
        Some('2') => 0.9,
        Some('4') => 360.0 / 6400.0,
        _ => {
            return Err(format!(
                "La cabecera del SDR (línea {linea_cabecera}) no dice en qué unidad están los ángulos."
            ));
        }
    };
    match unidades.get(1) {
        Some('1') => {}
        Some('2') => return Err("El archivo está en pies y Solum trabaja en metros.".to_owned()),
        _ => {
            return Err(format!(
                "La cabecera del SDR (línea {linea_cabecera}) no dice en qué unidad están las distancias."
            ));
        }
    }
    let mut lector = Lector {
        l: Levantamiento::nuevo(Formato::Sdr),
        a_grados,
        desde_horizonte: false,
        factor_escala: 1.0,
        altura_prisma: None,
        ajenos: BTreeMap::new(),
    };
    if unidades.get(4) == Some(&'2') {
        lector.l.avisos.push((
            linea_cabecera,
            "El equipo mostraba este antes que norte. Las columnas se leen como norte y este: revisá que no estén \
             cambiadas"
                .to_owned(),
        ));
    }
    for (linea, contenido) in lineas {
        let letras: Vec<char> = contenido.chars().collect();
        let (tipo, resto) = letras.split_at(4.min(letras.len()));
        let mut campos = Campos {
            resto,
            ancho_punto,
            ancho_valor,
        };
        let tipo: String = tipo.iter().collect();
        if let Err(e) = lector.registro(linea, &tipo, &mut campos) {
            lector.l.errores.push((linea, e));
        }
    }

    let Lector { mut l, ajenos, .. } = lector;
    for (tipo, (linea, cantidad)) in ajenos {
        l.avisos
            .push((linea, format!("Hay {cantidad} registros {tipo} que Solum no usa")));
    }
    for e in &l.estaciones {
        let sin_referencia = e.orientacion == Orientacion::CirculoOrientado;
        if sin_referencia && e.visuales.iter().any(|v| !v.reducida) {
            l.avisos.push((
                e.linea,
                format!(
                    "La estación {} no tiene referencia: se toma el ángulo horizontal como acimut",
                    e.nombre
                ),
            ));
        }
    }
    Ok(l)
}

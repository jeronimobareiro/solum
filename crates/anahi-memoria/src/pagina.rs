// SPDX-License-Identifier: GPL-3.0-or-later
//! Reparte los bloques en páginas: títulos, párrafos, avisos y tablas.

use crate::caratula::caratula;
use crate::letra::{Estilo, Letras, Renglon, negrita, normal};
use crate::lienzo::{
    ACENTO, ACENTO_OSCURO, Color, Dibujo, Enlace, FONDO, FONDO_AVISO, HOJA, LINEA, Lienzo, Linea, Marca, TENUE, TEXTO,
    TINTA, caja, raya, texto,
};
use crate::{Bloque, Capitulo, Celda, Dato, Imagen, Memoria, Tabla, planta};

pub const IZQUIERDA: f32 = 56.7;
pub const ANCHO: f32 = HOJA[0] - 2.0 * IZQUIERDA;
const ARRIBA: f32 = 56.7;
const ABAJO: f32 = HOJA[1] - 62.0;

/// Una tabla de hasta estas filas no se parte si entra entera en la página siguiente.
const TABLA_CORTA: usize = 25;
/// Tamaños de letra de las tablas: el mayor con el que entran las columnas.
const TAMANIOS: [f32; 4] = [8.5, 7.5, 6.5, 5.5];
/// Aire a los lados y arriba y abajo de cada celda.
const AIRE: [f32; 2] = [5.0, 2.6];
/// Una palabra más ancha que esto se puede cortar para que entre la tabla.
const PALABRA: f32 = 80.0;

/// Título que espera al bloque que sigue, para no quedar solo al pie de la página.
struct Titulo {
    renglones: Vec<Renglon>,
    color: Color,
    antes: f32,
    interlinea: f32,
    despues: f32,
    /// Texto y nivel si va al índice.
    marca: Option<(String, usize)>,
}

impl Titulo {
    fn alto(&self) -> f32 {
        self.antes + self.renglones.len() as f32 * self.interlinea + self.despues
    }
}

pub struct Hoja<'a> {
    pub letras: &'a Letras,
    lienzo: Lienzo,
    pub y: f32,
    titulos: Vec<Titulo>,
}

struct Fila {
    celdas: Vec<Vec<Renglon>>,
    renglones: usize,
}

struct Columnas {
    anchos: Vec<f32>,
    derecha: Vec<bool>,
    tam: f32,
}

impl Columnas {
    fn interlinea(&self) -> f32 {
        self.tam * 1.35
    }
    fn alto(&self, f: &Fila) -> f32 {
        f.renglones as f32 * self.interlinea() + 2.0 * AIRE[1]
    }
}

pub fn armar(m: &Memoria, letras: &Letras) -> Result<Lienzo, String> {
    let mut h = Hoja {
        letras,
        lienzo: Lienzo::default(),
        y: ARRIBA,
        titulos: Vec::new(),
    };
    // La carátula se dibuja al final, cuando se sabe dónde quedaron los avisos.
    h.lienzo.paginas.push(Vec::new());
    h.nueva_pagina();

    let mut capitulos = Vec::new();
    if !m.avisos.is_empty() {
        capitulos.push(Capitulo {
            titulo: "Avisos".into(),
            bloques: m.avisos.iter().cloned().map(Bloque::Aviso).collect(),
        });
    }
    capitulos.push(bases(m));
    capitulos.extend(m.capitulos.iter().cloned());

    let titulos = numerar(&capitulos);
    let entradas = h.indice(&titulos)?;
    let mut titulos = titulos.into_iter();
    for c in capitulos {
        if let Some((t, _)) = titulos.next() {
            h.titulo(&t, negrita(15.0), ACENTO, [18.0, 19.0, 8.0], Some(0))?;
        }
        for b in c.bloques {
            match b {
                Bloque::Subtitulo(_) => {
                    if let Some((t, _)) = titulos.next() {
                        h.titulo(&t, negrita(11.0), TINTA, [10.0, 14.5, 5.0], Some(1))?;
                    }
                }
                Bloque::Parrafo(t) => h.parrafo(&t, normal(9.5), TEXTO)?,
                Bloque::Aviso(t) => h.aviso(&t)?,
                Bloque::Datos(d) => h.datos(&d)?,
                Bloque::Tabla(t) => h.tabla(&t)?,
                Bloque::Planta(p) => planta::dibujar(&mut h, &p)?,
                Bloque::Imagen(i) => h.imagen(i)?,
            }
        }
        h.reservar(0.0);
    }

    h.completar_indice(entradas)?;
    let avisos = h.lienzo.marcas.first().map_or(0, |t| t.pagina + 1);
    h.lienzo.paginas[0] = caratula(m, letras, avisos)?;
    h.pies(m)?;
    Ok(h.lienzo)
}

fn numerar(capitulos: &[Capitulo]) -> Vec<(String, usize)> {
    let mut salida = Vec::new();
    for (i, c) in capitulos.iter().enumerate() {
        salida.push((format!("{}. {}", i + 1, c.titulo), 0));
        let subtitulos = c.bloques.iter().filter_map(|b| match b {
            Bloque::Subtitulo(t) => Some(t),
            _ => None,
        });
        for (j, t) in subtitulos.enumerate() {
            salida.push((format!("{}.{} {t}", i + 1, j + 1), 1));
        }
    }
    salida
}

/// El capítulo que toda memoria lleva.
fn bases(m: &Memoria) -> Capitulo {
    let dato = |nombre: &str, valor: &str| Dato {
        nombre: nombre.into(),
        valor: valor.into(),
        unidad: String::new(),
    };
    let mut generales = vec![dato("Proyecto", &m.proyecto)];
    generales.extend(m.datos.iter().map(|(k, v)| dato(k, v)));
    generales.push(dato("Fecha y hora", &m.fecha.texto()));
    generales.push(dato("Sistema de coordenadas", &m.sistema));
    generales.push(dato("Programa", &m.generador));

    let factores = if m.factores.is_empty() {
        Bloque::Parrafo("No se aplicaron factores de esponjamiento ni de compactación.".into())
    } else {
        let factor = |f: Option<f64>| f.map_or_else(|| "sin aplicar".into(), |v| Celda::Numero(v, 3));
        Bloque::Tabla(Tabla {
            columnas: ["Material", "Esponjamiento", "Compactación"].map(String::from).into(),
            nota:
                "Esponjamiento: m³ sueltos de cada m³ cortado. Compactación: m³ de corte que pide cada m³ de relleno."
                    .into(),
            filas: m
                .factores
                .iter()
                .map(|f| {
                    vec![
                        f.material.clone().into(),
                        factor(f.esponjamiento),
                        factor(f.compactacion),
                    ]
                })
                .collect(),
            ..Tabla::default()
        })
    };
    let excluidas = if m.excluidas.is_empty() {
        Bloque::Parrafo("No se excluyó ninguna entrada.".into())
    } else {
        Bloque::Tabla(Tabla {
            columnas: ["Entrada", "Cantidad", "Motivo", "Cuáles"].map(String::from).into(),
            filas: m
                .excluidas
                .iter()
                .map(|e| {
                    vec![
                        e.entrada.clone().into(),
                        Celda::Numero(e.cantidad as f64, 0),
                        e.motivo.clone().into(),
                        e.detalle.clone().into(),
                    ]
                })
                .collect(),
            ..Tabla::default()
        })
    };
    Capitulo {
        titulo: "Bases del cálculo".into(),
        bloques: vec![
            Bloque::Datos(generales),
            Bloque::Subtitulo("Parámetros de cálculo".into()),
            Bloque::Datos(m.parametros.clone()),
            Bloque::Subtitulo("Factores de esponjamiento y compactación".into()),
            factores,
            Bloque::Subtitulo("Entradas excluidas".into()),
            excluidas,
        ],
    }
}

impl Hoja<'_> {
    fn nueva_pagina(&mut self) {
        self.lienzo.paginas.push(Vec::new());
        self.y = ARRIBA;
    }

    pub fn poner(&mut self, d: Dibujo) {
        if let Some(p) = self.lienzo.paginas.last_mut() {
            p.push(d);
        }
    }

    /// Escribe los títulos que esperaban y deja lugar para `alto`, en otra página si hace falta.
    pub fn reservar(&mut self, alto: f32) {
        let titulos = std::mem::take(&mut self.titulos);
        let total = alto + titulos.iter().map(Titulo::alto).sum::<f32>();
        if self.y + total > ABAJO && self.y > ARRIBA {
            self.nueva_pagina();
        }
        for t in titulos {
            if self.y > ARRIBA {
                self.y += t.antes;
            }
            if let Some((texto, nivel)) = t.marca {
                self.lienzo.marcas.push(Marca {
                    texto,
                    nivel,
                    pagina: self.lienzo.paginas.len() - 1,
                    y: self.y,
                });
            }
            for r in t.renglones {
                self.renglon(IZQUIERDA, r, t.interlinea, t.color);
            }
            self.y += t.despues;
        }
    }

    /// Escribe un renglón y baja `interlinea`.
    fn renglon(&mut self, x: f32, r: Renglon, interlinea: f32, color: Color) {
        let base = self.y + (interlinea - r.estilo.tam) / 2.0 + r.estilo.tam * 0.86;
        self.poner(texto([x, base], r, color));
        self.y += interlinea;
    }

    /// `medidas`: aire antes, interlínea y aire después.
    fn titulo(
        &mut self,
        t: &str,
        estilo: Estilo,
        color: Color,
        medidas: [f32; 3],
        nivel: Option<usize>,
    ) -> Result<(), String> {
        let [antes, interlinea, despues] = medidas;
        self.titulos.push(Titulo {
            renglones: self.letras.partir(t, estilo, ANCHO)?,
            color,
            antes,
            interlinea,
            despues,
            marca: nivel.map(|n| (t.to_owned(), n)),
        });
        Ok(())
    }

    /// Título de tabla o de figura. Vacío no ocupa lugar.
    pub fn epigrafe(&mut self, t: &str) -> Result<(), String> {
        if t.trim().is_empty() {
            return Ok(());
        }
        self.titulo(t, negrita(8.5), TEXTO, [4.0, 12.0, 3.0], None)
    }

    fn parrafo(&mut self, t: &str, estilo: Estilo, color: Color) -> Result<(), String> {
        let interlinea = estilo.tam * 1.42;
        let renglones = self.letras.partir(t, estilo, ANCHO)?;
        // Un párrafo no deja un solo renglón al pie de la página.
        self.reservar(renglones.len().min(2) as f32 * interlinea);
        for r in renglones {
            self.reservar(interlinea);
            self.renglon(IZQUIERDA, r, interlinea, color);
        }
        self.y += 6.0;
        Ok(())
    }

    fn aviso(&mut self, t: &str) -> Result<(), String> {
        const INTERLINEA: f32 = 13.0;
        const BORDE: f32 = 7.0;
        let mut renglones = self.letras.partir(t, normal(9.5), ANCHO - 26.0)?;
        let alto = |n: usize| n as f32 * INTERLINEA + 2.0 * BORDE;
        // Entero si entra en una página; si no, sigue en la otra con su recuadro.
        self.reservar(if alto(renglones.len()) <= ABAJO - ARRIBA {
            alto(renglones.len())
        } else {
            alto(2)
        });
        while !renglones.is_empty() {
            self.reservar(alto(1));
            let entran = ((ABAJO - self.y - 2.0 * BORDE) / INTERLINEA).max(1.0) as usize;
            let resto = renglones.split_off(entran.min(renglones.len()));
            let h = alto(renglones.len());
            self.poner(caja([IZQUIERDA, self.y, ANCHO, h], Some(FONDO_AVISO), None));
            self.poner(caja([IZQUIERDA, self.y, 3.0, h], Some(ACENTO), None));
            self.y += BORDE;
            for r in std::mem::replace(&mut renglones, resto) {
                self.renglon(IZQUIERDA + 14.0, r, INTERLINEA, TEXTO);
            }
            self.y += BORDE;
        }
        self.y += 7.0;
        Ok(())
    }

    fn datos(&mut self, datos: &[Dato]) -> Result<(), String> {
        let filas: Vec<Vec<Celda>> = datos
            .iter()
            .map(|d| {
                let valor = d.valor.texto();
                let valor = if d.unidad.is_empty() {
                    valor
                } else {
                    format!("{valor} {}", d.unidad)
                };
                vec![d.nombre.clone().into(), valor.into()]
            })
            .collect();
        let columnas = Columnas {
            anchos: vec![ANCHO * 0.36, ANCHO * 0.64],
            derecha: vec![false; 2],
            tam: 9.0,
        };
        let filas = self.armar_filas(&filas, &columnas, false)?;
        self.rejilla(&columnas, None, filas, None)
    }

    fn tabla(&mut self, t: &Tabla) -> Result<(), String> {
        let columnas = self.columnas(t)?;
        let encabezado: Vec<Celda> = t.columnas.iter().cloned().map(Celda::Texto).collect();
        let encabezado = self.armar_filas(&[encabezado], &columnas, true)?.pop();
        let filas = self.armar_filas(&t.filas, &columnas, false)?;
        let total = match &t.total {
            Some(f) => self.armar_filas(std::slice::from_ref(f), &columnas, true)?.pop(),
            None => None,
        };
        self.epigrafe(&t.titulo)?;
        self.rejilla(&columnas, encabezado, filas, total)
            .map_err(|e| format!("En la tabla «{}» {e}", t.titulo))?;
        if !t.nota.trim().is_empty() {
            self.y -= 4.0;
            self.parrafo(&t.nota, normal(8.0), TENUE)?;
        }
        Ok(())
    }

    fn estilo_celda(c: &Celda, tam: f32, fuerte: bool) -> Estilo {
        Estilo {
            negrita: fuerte,
            tam,
            cifras: c.es_numero(),
        }
    }

    fn armar_filas(&self, filas: &[Vec<Celda>], c: &Columnas, fuerte: bool) -> Result<Vec<Fila>, String> {
        filas
            .iter()
            .map(|f| {
                let celdas = f
                    .iter()
                    .zip(&c.anchos)
                    .map(|(v, ancho)| {
                        self.letras
                            .partir(&v.texto(), Self::estilo_celda(v, c.tam, fuerte), ancho - 2.0 * AIRE[0])
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                let renglones = celdas.iter().map(Vec::len).max().unwrap_or(1);
                Ok(Fila { celdas, renglones })
            })
            .collect()
    }

    /// Ancho de cada columna. Un número nunca se parte: si no entran, achica la letra.
    fn columnas(&self, t: &Tabla) -> Result<Columnas, String> {
        let n = t.columnas.len();
        let derecha: Vec<bool> = (0..n).map(|j| t.filas.iter().any(|f| f[j].es_numero())).collect();
        for tam in TAMANIOS {
            let mut comodo = vec![0.0_f32; n];
            let mut minimo = vec![0.0_f32; n];
            let encabezado: Vec<Celda> = t.columnas.iter().cloned().map(Celda::Texto).collect();
            let filas = std::iter::once((&encabezado, true))
                .chain(t.filas.iter().map(|f| (f, false)))
                .chain(t.total.iter().map(|f| (f, true)));
            for (fila, fuerte) in filas {
                for (j, c) in fila.iter().enumerate() {
                    let estilo = Self::estilo_celda(c, tam, fuerte);
                    let texto = c.texto();
                    let ancho = |s: &str| self.letras.renglon(s, estilo).map(|r| r.ancho);
                    // Medio punto de más absorbe el redondeo al restar el aire.
                    let aire = 2.0 * AIRE[0] + 0.5;
                    for l in texto.lines() {
                        comodo[j] = comodo[j].max(ancho(l)? + aire);
                    }
                    if c.es_numero() {
                        minimo[j] = minimo[j].max(comodo[j]);
                    } else {
                        for p in texto.split_whitespace() {
                            minimo[j] = minimo[j].max(ancho(p)?.min(PALABRA) + aire);
                        }
                    }
                }
            }
            let (suma, piso) = (comodo.iter().sum::<f32>(), minimo.iter().sum::<f32>());
            let anchos = if suma <= ANCHO {
                let sobra = (ANCHO - suma) / n as f32;
                comodo.iter().map(|a| a + sobra).collect()
            } else if piso <= ANCHO {
                let parte = (ANCHO - piso) / (suma - piso).max(f32::EPSILON);
                comodo
                    .iter()
                    .zip(&minimo)
                    .map(|(c, m)| m + (c - m).max(0.0) * parte)
                    .collect()
            } else {
                continue;
            };
            return Ok(Columnas { anchos, derecha, tam });
        }
        Err(format!(
            "En la tabla «{}» las {n} columnas no entran a lo ancho de la hoja. Repartilas en dos tablas.",
            t.titulo
        ))
    }

    fn rejilla(
        &mut self,
        c: &Columnas,
        encabezado: Option<Fila>,
        mut filas: Vec<Fila>,
        total: Option<Fila>,
    ) -> Result<(), String> {
        let alto_encabezado = encabezado.as_ref().map_or(0.0, |f| c.alto(f));
        let hay_total = total.is_some();
        filas.extend(total);
        let ultima = filas.len().saturating_sub(1);
        let entera = alto_encabezado + filas.iter().map(|f| c.alto(f)).sum::<f32>();
        let primera = filas.first().map_or(0.0, |f| c.alto(f).min(4.0 * c.interlinea()));
        self.reservar(if filas.len() <= TABLA_CORTA && entera <= ABAJO - ARRIBA - 60.0 {
            entera
        } else {
            alto_encabezado + primera
        });
        self.encabezado(c, encabezado.as_ref());
        for (i, f) in filas.into_iter().enumerate() {
            let destacada = hay_total && i == ultima;
            if destacada {
                self.poner(raya([IZQUIERDA, self.y], [IZQUIERDA + ANCHO, self.y], TINTA, 0.6));
            }
            let mut desde = 0;
            while desde < f.renglones {
                let faltan = f.renglones - desde;
                let mut entran = self.entran(c);
                // Pasa de página si la fila no entra, salvo que tampoco entre entera en una vacía.
                let vacia = ((ABAJO - ARRIBA - alto_encabezado - 2.0 * AIRE[1]) / c.interlinea()).max(0.0) as usize;
                if entran < faltan && (entran == 0 || faltan <= vacia) {
                    self.nueva_pagina();
                    self.encabezado(c, encabezado.as_ref());
                    entran = self.entran(c);
                    if entran == 0 {
                        return Err("el encabezado ocupa toda la página.".into());
                    }
                }
                let hasta = desde + entran.min(faltan);
                self.fila(c, &f, desde..hasta, TEXTO);
                self.poner(raya([IZQUIERDA, self.y], [IZQUIERDA + ANCHO, self.y], LINEA, 0.4));
                desde = hasta;
            }
        }
        self.y += 9.0;
        Ok(())
    }

    fn entran(&self, c: &Columnas) -> usize {
        ((ABAJO - self.y - 2.0 * AIRE[1]) / c.interlinea()).max(0.0) as usize
    }

    fn encabezado(&mut self, c: &Columnas, f: Option<&Fila>) {
        let Some(f) = f else { return };
        self.poner(caja([IZQUIERDA, self.y, ANCHO, c.alto(f)], Some(FONDO), None));
        self.fila(c, f, 0..f.renglones, TINTA);
        self.poner(raya([IZQUIERDA, self.y], [IZQUIERDA + ANCHO, self.y], TINTA, 0.6));
    }

    fn fila(&mut self, c: &Columnas, f: &Fila, tramo: std::ops::Range<usize>, color: Color) {
        let arriba = self.y;
        let mut x = IZQUIERDA;
        for ((celda, ancho), derecha) in f.celdas.iter().zip(&c.anchos).zip(&c.derecha) {
            self.y = arriba + AIRE[1];
            for r in celda.iter().take(tramo.end).skip(tramo.start) {
                let corrido = if *derecha { ancho - AIRE[0] - r.ancho } else { AIRE[0] };
                self.renglon(x + corrido, r.clone(), c.interlinea(), color);
            }
            x += ancho;
        }
        self.y = arriba + tramo.len() as f32 * c.interlinea() + 2.0 * AIRE[1];
    }

    fn imagen(&mut self, i: Imagen) -> Result<(), String> {
        const ALTO: f32 = 380.0;
        self.epigrafe(&i.titulo)?;
        let (w, h) = (i.ancho as f32, i.alto as f32);
        let escala = (ANCHO / w).min(ALTO / h);
        let (w, h) = (w * escala, h * escala);
        self.reservar(h + 10.0);
        let marco = [IZQUIERDA + (ANCHO - w) / 2.0, self.y, w, h];
        self.poner(Dibujo::Imagen {
            caja: marco,
            pixeles: [i.ancho, i.alto],
            rgba: i.rgba,
        });
        self.poner(caja(
            marco,
            None,
            Some(Linea {
                color: LINEA,
                grosor: 0.6,
                guion: None,
            }),
        ));
        self.y += h + 12.0;
        Ok(())
    }

    /// Escribe el índice sin los números de página. Devuelve dónde van.
    fn indice(&mut self, titulos: &[(String, usize)]) -> Result<Vec<(usize, f32, f32)>, String> {
        const INTERLINEA: f32 = 14.0;
        self.titulo("Índice", negrita(15.0), ACENTO, [0.0, 19.0, 8.0], None)?;
        let mut lugares = Vec::new();
        for (t, nivel) in titulos {
            let estilo = if *nivel == 0 { negrita(9.5) } else { normal(9.5) };
            let sangria = *nivel as f32 * 14.0;
            let renglones = self.letras.partir(t, estilo, ANCHO - 40.0 - sangria)?;
            let alto = renglones.len() as f32 * INTERLINEA;
            self.reservar(alto);
            let arriba = self.y;
            for r in renglones {
                self.renglon(IZQUIERDA + sangria, r, INTERLINEA, TEXTO);
            }
            lugares.push((self.lienzo.paginas.len() - 1, arriba, alto));
        }
        self.y += 10.0;
        Ok(lugares)
    }

    fn completar_indice(&mut self, lugares: Vec<(usize, f32, f32)>) -> Result<(), String> {
        for ((pagina, arriba, alto), t) in lugares.into_iter().zip(self.lienzo.marcas.clone()) {
            let mut estilo = if t.nivel == 0 { negrita(9.5) } else { normal(9.5) };
            estilo.cifras = true;
            let r = self.letras.renglon(&(t.pagina + 1).to_string(), estilo)?;
            let en = [IZQUIERDA + ANCHO - r.ancho, arriba + alto - 3.6];
            self.lienzo.paginas[pagina].push(texto(en, r, TEXTO));
            self.lienzo.enlaces.push(Enlace {
                pagina,
                caja: [IZQUIERDA, arriba, ANCHO, alto],
                destino: (t.pagina, t.y),
            });
        }
        Ok(())
    }

    fn pies(&mut self, m: &Memoria) -> Result<(), String> {
        let total = self.lienzo.paginas.len();
        for (i, p) in self.lienzo.paginas.iter_mut().enumerate().skip(1) {
            let y = HOJA[1] - 36.0;
            p.push(raya([IZQUIERDA, y - 11.0], [IZQUIERDA + ANCHO, y - 11.0], LINEA, 0.5));
            let numero = self
                .letras
                .renglon(&format!("Página {} de {total}", i + 1), normal(7.5))?;
            let pie = format!("{} · {}", m.proyecto, m.titulo);
            let pie = self.letras.recortar(&pie, normal(7.5), ANCHO - numero.ancho - 20.0)?;
            p.push(texto([IZQUIERDA, y], pie, TENUE));
            p.push(texto([IZQUIERDA + ANCHO - numero.ancho, y], numero, ACENTO_OSCURO));
        }
        Ok(())
    }
}

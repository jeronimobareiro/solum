// SPDX-License-Identifier: GPL-3.0-or-later
//! Lee las líneas, caras, puntos y textos del espacio modelo de un DXF de texto.
//!
//! Un archivo cortado o con la estructura rota no se abre. Una entidad que no se puede leer, o de
//! un tipo que Solum todavía no usa, queda en [`Lectura::avisos`] con su línea.

use std::collections::BTreeMap;

use crate::Coordenada;

/// Separación máxima entre un arco de polilínea y las cuerdas que lo reemplazan, en unidades del dibujo.
pub const FLECHA: f64 = 0.01;

#[derive(Clone, Debug, PartialEq)]
pub struct Linea {
    /// Línea del archivo donde empieza, desde 1.
    pub linea: usize,
    pub capa: String,
    pub puntos: Vec<Coordenada>,
    /// Una cerrada no repite el primer punto al final.
    pub cerrada: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cara {
    pub linea: usize,
    pub capa: String,
    pub vertices: [Coordenada; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Punto {
    pub linea: usize,
    pub capa: String,
    pub lugar: Coordenada,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Texto {
    pub linea: usize,
    pub capa: String,
    pub lugar: Coordenada,
    pub altura: f64,
    pub texto: String,
}

/// Unidad que declara el archivo en `$INSUNITS`. Muchos dibujos la traen mal: hay que mostrarla,
/// no convertir sin preguntar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unidad {
    #[default]
    SinDeclarar,
    Metros,
    Milimetros,
    Centimetros,
    Pulgadas,
    Pies,
    /// Otro número de la lista de Autodesk.
    Otra(i32),
}

impl Unidad {
    pub fn nombre(self) -> String {
        match self {
            Self::SinDeclarar => "sin declarar".to_owned(),
            Self::Metros => "metros".to_owned(),
            Self::Milimetros => "milímetros".to_owned(),
            Self::Centimetros => "centímetros".to_owned(),
            Self::Pulgadas => "pulgadas".to_owned(),
            Self::Pies => "pies".to_owned(),
            Self::Otra(n) => format!("otra unidad (código {n})"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lectura {
    pub unidad: Unidad,
    pub lineas: Vec<Linea>,
    pub caras: Vec<Cara>,
    pub puntos: Vec<Punto>,
    pub textos: Vec<Texto>,
    /// Línea del archivo y qué no se leyó o se leyó aproximado.
    pub avisos: Vec<(usize, String)>,
}

/// Contenido de una capa, para elegir qué usar.
#[derive(Clone, Debug, PartialEq)]
pub struct Resumen {
    pub capa: String,
    pub lineas: usize,
    pub caras: usize,
    pub puntos: usize,
    pub textos: usize,
    /// Cota mínima y máxima, sin contar los textos. Si las dos son 0, la capa está dibujada en planta.
    pub cotas: Option<[f64; 2]>,
}

impl Lectura {
    /// Capas con algo leído, por orden alfabético.
    pub fn capas(&self) -> Vec<Resumen> {
        let mut mapa: BTreeMap<&str, Resumen> = BTreeMap::new();
        let mut anotar = |capa, sumar: fn(&mut Resumen), puntos: &[Coordenada]| {
            let r = mapa.entry(capa).or_insert_with(|| Resumen {
                capa: String::from(capa),
                lineas: 0,
                caras: 0,
                puntos: 0,
                textos: 0,
                cotas: None,
            });
            sumar(r);
            for p in puntos {
                let [a, b] = r.cotas.get_or_insert([p.cota; 2]);
                *a = a.min(p.cota);
                *b = b.max(p.cota);
            }
        };
        for l in &self.lineas {
            anotar(&l.capa, |r| r.lineas += 1, &l.puntos);
        }
        for c in &self.caras {
            anotar(&c.capa, |r| r.caras += 1, &c.vertices);
        }
        for p in &self.puntos {
            anotar(&p.capa, |r| r.puntos += 1, &[p.lugar]);
        }
        for t in &self.textos {
            anotar(&t.capa, |r| r.textos += 1, &[]);
        }
        mapa.into_values().collect()
    }
}

/// Un par del archivo: número de línea del código, código y valor.
#[derive(Clone, Copy)]
struct Par<'a> {
    linea: usize,
    codigo: i32,
    valor: &'a str,
}

/// Una entidad: todo lo que hay entre un código 0 y el siguiente.
#[derive(Clone, Copy)]
struct Grupo<'a> {
    linea: usize,
    tipo: &'a str,
    pares: &'a [Par<'a>],
}

impl<'a> Grupo<'a> {
    fn valor(&self, codigo: i32) -> Option<&'a str> {
        self.pares.iter().find(|p| p.codigo == codigo).map(|p| p.valor)
    }

    fn opcional(&self, codigo: i32) -> Result<Option<f64>, String> {
        let Some(p) = self.pares.iter().find(|p| p.codigo == codigo) else {
            return Ok(None);
        };
        real(p).map(Some)
    }

    fn real_o(&self, codigo: i32, falta: f64) -> Result<f64, String> {
        Ok(self.opcional(codigo)?.unwrap_or(falta))
    }

    fn entero(&self, codigo: i32) -> Result<i32, String> {
        self.pares.iter().find(|p| p.codigo == codigo).map_or(Ok(0), entero)
    }

    /// Lugar que empieza en `codigo`. Sin Z la cota es 0, como en los dibujos en planta.
    fn lugar(&self, codigo: i32) -> Result<[f64; 3], String> {
        let falta = |eje: &str| format!("a {} le falta la coordenada {eje}", self.tipo);
        Ok([
            self.opcional(codigo)?.ok_or_else(|| falta("X"))?,
            self.opcional(codigo + 10)?.ok_or_else(|| falta("Y"))?,
            self.real_o(codigo + 20, 0.0)?,
        ])
    }

    fn capa(&self) -> String {
        self.valor(8).map_or_else(|| "0".to_owned(), |s| desescapar(s.trim()))
    }

    /// Sistema propio de las entidades planas.
    fn ejes(&self) -> Result<Ejes, String> {
        Ejes::nuevos([self.real_o(210, 0.0)?, self.real_o(220, 0.0)?, self.real_o(230, 1.0)?])
    }
}

fn real(p: &Par) -> Result<f64, String> {
    let v: Option<f64> = p.valor.trim().parse().ok();
    v.filter(|v| v.is_finite())
        .ok_or_else(|| format!("«{}» no es un número (línea {})", p.valor.trim(), p.linea + 1))
}

fn entero(p: &Par) -> Result<i32, String> {
    let v = p.valor.trim().parse();
    v.map_err(|_| format!("«{}» no es un número entero (línea {})", p.valor.trim(), p.linea + 1))
}

/// Ejes de una entidad plana según su dirección de extrusión: «Arbitrary Axis Algorithm» de la
/// especificación. Una polilínea reflejada en el CAD llega con la dirección (0, 0, −1).
struct Ejes([[f64; 3]; 3]);

impl Ejes {
    fn nuevos(n: [f64; 3]) -> Result<Self, String> {
        let cruz = |a: [f64; 3], b: [f64; 3]| {
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        let unitario = |v: [f64; 3]| {
            let largo = v.iter().map(|c| c * c).sum::<f64>().sqrt();
            (largo > 1e-12)
                .then(|| v.map(|c| c / largo))
                .ok_or("la dirección de extrusión es nula")
        };
        let z = unitario(n)?;
        let guia = if z[0].abs() < 1.0 / 64.0 && z[1].abs() < 1.0 / 64.0 {
            [0.0, 1.0, 0.0]
        } else {
            [0.0, 0.0, 1.0]
        };
        let x = unitario(cruz(guia, z))?;
        Ok(Self([x, unitario(cruz(z, x))?, z]))
    }

    fn llevar(&self, p: [f64; 3]) -> Coordenada {
        let Self([x, y, z]) = self;
        let eje = |k: usize| x[k] * p[0] + y[k] * p[1] + z[k] * p[2];
        Coordenada::nueva(eje(1), eje(0), eje(2))
    }
}

fn del_mundo([x, y, z]: [f64; 3]) -> Coordenada {
    Coordenada::nueva(y, x, z)
}

/// `\U+` con cuatro cifras es un carácter, y `^ ` un acento circunflejo.
fn desescapar(s: &str) -> String {
    let mut unidades: Vec<u16> = Vec::with_capacity(s.len());
    let mut resto = s;
    while let Some(c) = resto.chars().next() {
        let cifras = resto.strip_prefix("\\U+").and_then(|r| r.get(..4));
        let codigo = cifras
            .filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|h| u16::from_str_radix(h, 16).ok());
        if let Some(u) = codigo {
            unidades.push(u);
            resto = &resto[7..];
        } else {
            unidades.extend_from_slice(c.encode_utf16(&mut [0; 2]));
            resto = resto.strip_prefix("^ ").unwrap_or(&resto[c.len_utf8()..]);
        }
    }
    String::from_utf16_lossy(&unidades)
}

/// Windows-1252. Difiere de Latin-1 solo entre 0x80 y 0x9F.
fn de_1252(b: u8) -> char {
    const ALTOS: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘',
        '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    match b {
        0x80..=0x9F => ALTOS[usize::from(b - 0x80)],
        _ => char::from(b),
    }
}

fn separar(texto: &str) -> Result<Vec<Par<'_>>, String> {
    let mut pares = Vec::new();
    let mut lineas = texto.lines().enumerate();
    while let Some((i, codigo)) = lineas.next() {
        let linea = i + 1;
        // Algunos programas dejan renglones vacíos después del final.
        if codigo.trim().is_empty() && lineas.clone().all(|(_, l)| l.trim().is_empty()) {
            break;
        }
        let codigo = codigo.trim().parse().map_err(|_| {
            let visto: String = codigo.trim().chars().take(30).collect();
            format!("Línea {linea}: se esperaba un código de grupo y dice «{visto}». No es un DXF o está dañado.")
        })?;
        let Some((_, valor)) = lineas.next() else {
            return Err(format!("El archivo está cortado: falta el valor de la línea {linea}."));
        };
        // El 999 es un comentario.
        if codigo != 999 {
            pares.push(Par { linea, codigo, valor });
        }
    }
    Ok(pares)
}

/// Secciones con su nombre. Exige que cada una cierre y que el archivo termine.
fn secciones<'a>(pares: &'a [Par<'a>]) -> Result<Vec<(&'a str, &'a [Par<'a>])>, String> {
    let mut salida = Vec::new();
    let mut i = 0;
    loop {
        let Some(p) = pares.get(i) else {
            return Err("El archivo está cortado: falta el final (EOF).".to_owned());
        };
        match (p.codigo, p.valor.trim()) {
            (0, "EOF") => return Ok(salida),
            (0, "SECTION") => {}
            (_, v) => {
                return Err(format!(
                    "Línea {}: se esperaba una sección y dice «{v}». El DXF está dañado.",
                    p.linea
                ));
            }
        }
        let nombre = pares.get(i + 1).filter(|n| n.codigo == 2);
        let nombre = nombre.ok_or_else(|| format!("La sección de la línea {} no tiene nombre.", p.linea))?;
        let desde = i + 2;
        let largo = pares[desde..]
            .iter()
            .position(|q| q.codigo == 0 && matches!(q.valor.trim(), "ENDSEC" | "SECTION" | "EOF"))
            .filter(|k| pares[desde + k].valor.trim() == "ENDSEC");
        let Some(largo) = largo else {
            return Err(format!(
                "El archivo está cortado: la sección {} de la línea {} no termina.",
                nombre.valor.trim(),
                p.linea
            ));
        };
        salida.push((nombre.valor.trim(), &pares[desde..desde + largo]));
        i = desde + largo + 1;
    }
}

fn agrupar<'a>(pares: &'a [Par<'a>]) -> Vec<Grupo<'a>> {
    let inicios: Vec<usize> = (0..pares.len()).filter(|i| pares[*i].codigo == 0).collect();
    let finales = inicios.iter().skip(1).copied().chain([pares.len()]);
    let grupo = |(a, b): (&usize, usize)| Grupo {
        linea: pares[*a].linea,
        tipo: pares[*a].valor.trim(),
        pares: &pares[a + 1..b],
    };
    inicios.iter().zip(finales).map(grupo).collect()
}

/// Agrega los puntos intermedios de un arco. `curvatura` es la tangente de un cuarto del ángulo,
/// positiva en sentido antihorario.
fn arco(a: [f64; 2], b: [f64; 2], curvatura: f64, mut agregar: impl FnMut([f64; 2])) {
    let cuerda = (b[0] - a[0]).hypot(b[1] - a[1]);
    if curvatura == 0.0 || cuerda == 0.0 {
        return;
    }
    let angulo = 4.0 * curvatura.atan();
    let radio = cuerda / (2.0 * (angulo / 2.0).sin().abs());
    // Ángulo cuya flecha es la admitida; nunca más de un cuarto de vuelta por cuerda.
    let paso = (2.0 * (1.0 - FLECHA / radio).max(0.0).acos()).min(std::f64::consts::FRAC_PI_2);
    let partes = (angulo.abs() / paso).ceil().clamp(1.0, 10_000.0) as usize;
    // Centro: desde la mitad de la cuerda, hacia la izquierda si el arco es antihorario y menor que media vuelta.
    let alejar = (1.0 - curvatura * curvatura) / (4.0 * curvatura);
    let centro = [
        (a[0] + b[0]) / 2.0 - (b[1] - a[1]) * alejar,
        (a[1] + b[1]) / 2.0 + (b[0] - a[0]) * alejar,
    ];
    let desde = [a[0] - centro[0], a[1] - centro[1]];
    for k in 1..partes {
        let (s, c) = (angulo * k as f64 / partes as f64).sin_cos();
        agregar([
            centro[0] + desde[0] * c - desde[1] * s,
            centro[1] + desde[0] * s + desde[1] * c,
        ]);
    }
}

/// Une vértices planos `[x, y, curvatura]` reemplazando los arcos por cuerdas.
fn plana(vertices: &[[f64; 3]], cerrada: bool, cota: f64, ejes: &Ejes) -> Vec<Coordenada> {
    let mut puntos = Vec::with_capacity(vertices.len());
    for (i, [x, y, curvatura]) in vertices.iter().copied().enumerate() {
        puntos.push(ejes.llevar([x, y, cota]));
        let siguiente = match vertices.get(i + 1) {
            None if cerrada => vertices.first(),
            otro => otro,
        };
        if let Some([bx, by, _]) = siguiente {
            arco([x, y], [*bx, *by], curvatura, |[x, y]| {
                puntos.push(ejes.llevar([x, y, cota]));
            });
        }
    }
    puntos
}

/// Avisos que se juntan por motivo, para no repetir miles: primera línea y cantidad.
#[derive(Default)]
struct Juntos(BTreeMap<String, (usize, usize)>);

impl Juntos {
    fn sumar(&mut self, linea: usize, motivo: String) {
        self.0.entry(motivo).or_insert((linea, 0)).1 += 1;
    }
}

/// Lee el archivo tal como está en el disco.
pub fn leer(datos: &[u8]) -> Result<Lectura, String> {
    if datos.starts_with(b"AutoCAD Binary DXF") {
        return Err("Es un DXF binario. Guardalo desde el CAD como DXF de texto (ASCII).".to_owned());
    }
    if datos.starts_with(b"AC10") {
        return Err("Es un DWG, no un DXF. Guardalo desde el CAD como DXF.".to_owned());
    }
    let mut salida = Lectura::default();
    // Desde 2007 es UTF-8; antes, la página del encabezado. Hay programas que escriben UTF-8 igual,
    // y un texto en Windows-1252 con tildes casi nunca es UTF-8 válido.
    let (texto, supuesto) = match std::str::from_utf8(datos) {
        Ok(s) => (s.trim_start_matches('\u{feff}').to_owned(), false),
        Err(_) => (datos.iter().map(|b| de_1252(*b)).collect(), true),
    };
    let pares = separar(&texto)?;
    let secciones = secciones(&pares)?;
    let seccion = |nombre: &str| secciones.iter().find(|(n, _)| *n == nombre).map(|(_, p)| *p);

    let encabezado = seccion("HEADER").unwrap_or_default();
    let variable = |nombre: &str| {
        let i = encabezado
            .iter()
            .position(|p| p.codigo == 9 && p.valor.trim() == nombre)?;
        encabezado.get(i + 1)
    };
    if let Some(p) = variable("$INSUNITS") {
        salida.unidad = match entero(p)? {
            0 => Unidad::SinDeclarar,
            1 => Unidad::Pulgadas,
            2 => Unidad::Pies,
            4 => Unidad::Milimetros,
            5 => Unidad::Centimetros,
            6 => Unidad::Metros,
            n => Unidad::Otra(n),
        };
    }
    let pagina = variable("$DWGCODEPAGE").filter(|p| !p.valor.trim().eq_ignore_ascii_case("ANSI_1252"));
    if supuesto && let Some(p) = pagina {
        let aviso = format!(
            "El archivo usa la codificación {}: los nombres de capa y textos con tildes pueden verse mal.",
            p.valor.trim()
        );
        salida.avisos.push((p.linea, aviso));
    }

    let Some(entidades) = seccion("ENTITIES") else {
        return Err("El DXF no tiene la sección ENTITIES: no trae ningún dibujo.".to_owned());
    };
    // Las capas no distinguen mayúsculas: vale cómo está escrita en su tabla.
    let mut nombres: BTreeMap<String, String> = BTreeMap::new();
    let tablas = agrupar(seccion("TABLES").unwrap_or_default());
    for t in tablas.iter().filter(|t| t.tipo == "LAYER") {
        if let Some(n) = t.valor(2) {
            let n = desescapar(n.trim());
            nombres.insert(n.to_uppercase(), n);
        }
    }

    let mut juntos = Juntos::default();
    let grupos = agrupar(entidades);
    let mut i = 0;
    while let Some(g) = grupos.get(i) {
        i += 1;
        // Los vértices siguen a su polilínea como entidades sueltas, hasta SEQEND.
        let mut vertices: &[Grupo] = &[];
        if g.tipo == "POLYLINE" {
            let n = grupos[i..].iter().take_while(|v| v.tipo == "VERTEX").count();
            vertices = &grupos[i..i + n];
            i += n;
            if grupos.get(i).is_none_or(|s| s.tipo != "SEQEND") {
                return Err(format!(
                    "La polilínea de la línea {} no termina: falta SEQEND.",
                    g.linea
                ));
            }
            i += 1;
        }
        if let Err(motivo) = entidad(g, vertices, &mut nombres, &mut salida, &mut juntos) {
            salida.avisos.push((g.linea, format!("{} sin leer: {motivo}.", g.tipo)));
        }
    }
    for (motivo, (linea, cantidad)) in juntos.0 {
        salida.avisos.push((linea, format!("{cantidad} {motivo}")));
    }
    salida.avisos.sort();
    Ok(salida)
}

fn entidad(
    g: &Grupo,
    vertices: &[Grupo],
    nombres: &mut BTreeMap<String, String>,
    salida: &mut Lectura,
    juntos: &mut Juntos,
) -> Result<(), String> {
    let linea = g.linea;
    if g.entero(67)? == 1 {
        juntos.sumar(linea, "entidades de las láminas (espacio papel) no se leen.".to_owned());
        return Ok(());
    }
    let capa = g.capa();
    let capa = nombres.entry(capa.to_uppercase()).or_insert(capa).clone();
    let mut nueva_linea = |puntos: Vec<Coordenada>, cerrada, arcos: bool| {
        if puntos.len() < 2 {
            return Err("tiene menos de dos puntos".to_owned());
        }
        if arcos {
            juntos.sumar(
                linea,
                "líneas con arcos se leyeron como cuerdas, a menos de 1 cm del arco.".to_owned(),
            );
        }
        salida.lineas.push(Linea {
            linea,
            capa: capa.clone(),
            puntos,
            cerrada,
        });
        Ok(())
    };
    match g.tipo {
        "LINE" => nueva_linea(vec![del_mundo(g.lugar(10)?), del_mundo(g.lugar(11)?)], false, false),
        "LWPOLYLINE" => {
            let mut planos: Vec<[f64; 3]> = Vec::new();
            let mut con_y = 0;
            for p in g.pares {
                match (p.codigo, planos.last_mut()) {
                    (10, _) => planos.push([real(p)?, 0.0, 0.0]),
                    (20, Some(v)) => {
                        v[1] = real(p)?;
                        con_y += 1;
                    }
                    (42, Some(v)) => v[2] = real(p)?,
                    _ => {}
                }
            }
            if con_y != planos.len() {
                return Err("a un vértice le falta la coordenada Y".to_owned());
            }
            if g.valor(90).is_some() && usize::try_from(g.entero(90)?) != Ok(planos.len()) {
                return Err(format!("declara {} vértices y trae {}", g.entero(90)?, planos.len()));
            }
            let cerrada = g.entero(70)? & 1 == 1;
            let arcos = planos.iter().any(|v| v[2] != 0.0);
            nueva_linea(plana(&planos, cerrada, g.real_o(38, 0.0)?, &g.ejes()?), cerrada, arcos)
        }
        "POLYLINE" => {
            let tipo = g.entero(70)?;
            if tipo & (16 | 64) != 0 {
                juntos.sumar(linea, "mallas POLYLINE no se leen todavía.".to_owned());
                return Ok(());
            }
            let cerrada = tipo & 1 == 1;
            let mut lugares = Vec::with_capacity(vertices.len());
            for v in vertices {
                // Los puntos de control de una curva suavizada no están sobre la curva.
                if v.entero(70)? & 16 == 0 {
                    let [x, y, z] = v.lugar(10)?;
                    lugares.push(([x, y, z], v.real_o(42, 0.0)?));
                }
            }
            if tipo & 8 != 0 {
                let puntos = lugares.into_iter().map(|(p, _)| del_mundo(p)).collect();
                return nueva_linea(puntos, cerrada, false);
            }
            // En una polilínea plana la cota es la de la entidad, no la de cada vértice.
            let planos: Vec<[f64; 3]> = lugares.into_iter().map(|([x, y, _], c)| [x, y, c]).collect();
            let arcos = planos.iter().any(|v| v[2] != 0.0);
            nueva_linea(plana(&planos, cerrada, g.real_o(30, 0.0)?, &g.ejes()?), cerrada, arcos)
        }
        "3DFACE" => {
            let [a, b, c] = [g.lugar(10)?, g.lugar(11)?, g.lugar(12)?].map(del_mundo);
            let d = if g.valor(13).is_some() {
                del_mundo(g.lugar(13)?)
            } else {
                c
            };
            let mut cara = |vertices| {
                salida.caras.push(Cara {
                    linea,
                    capa: capa.clone(),
                    vertices,
                });
            };
            cara([a, b, c]);
            if d != c && d != a {
                cara([a, c, d]);
                juntos.sumar(
                    linea,
                    "caras de cuatro lados se partieron en dos triángulos.".to_owned(),
                );
            }
            Ok(())
        }
        "POINT" => {
            let lugar = del_mundo(g.lugar(10)?);
            salida.puntos.push(Punto { linea, capa, lugar });
            Ok(())
        }
        "TEXT" => {
            salida.textos.push(Texto {
                linea,
                lugar: g.ejes()?.llevar(g.lugar(10)?),
                altura: g.real_o(40, 0.0)?,
                texto: desescapar(g.valor(1).ok_or("no tiene texto")?),
                capa,
            });
            Ok(())
        }
        "INSERT" => {
            juntos.sumar(
                linea,
                "bloques insertados (INSERT) no se leen: hay que explotarlos en el CAD.".to_owned(),
            );
            Ok(())
        }
        otro => {
            juntos.sumar(linea, format!("entidades {otro} no se leen todavía."));
            Ok(())
        }
    }
}

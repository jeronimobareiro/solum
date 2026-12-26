// SPDX-License-Identifier: GPL-3.0-or-later
//! Escribe un dibujo en DXF de 2004 (`AC1018`).
//!
//! Es la versión más vieja que admite color de 24 bits (grupo 420), y casi todo programa la abre.
//! Cada capa lleva además el color numerado más parecido, para los que no leen el 420.

use std::fmt::Display;

use crate::Coordenada;

/// Capa de un [`Dibujo`]. Solo vale en el dibujo que la creó.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capa(usize);

#[derive(Clone, Debug)]
enum Entidad {
    Polilinea {
        puntos: Vec<Coordenada>,
        cerrada: bool,
    },
    Cara([Coordenada; 3]),
    Punto(Coordenada),
    Texto {
        lugar: Coordenada,
        altura: f64,
        texto: String,
        /// Termina en su lugar, en vez de empezar ahí.
        termina: bool,
    },
}

#[derive(Clone, Debug)]
struct Ficha {
    nombre: String,
    color: [u8; 3],
    apagada: bool,
}

/// Dibujo en memoria: capas y lo que hay en cada una.
#[derive(Clone, Debug)]
pub struct Dibujo {
    capas: Vec<Ficha>,
    entidades: Vec<(Capa, Entidad)>,
    cruz: f64,
}

impl Default for Dibujo {
    fn default() -> Self {
        Self {
            capas: Vec::new(),
            entidades: Vec::new(),
            cruz: 0.5,
        }
    }
}

impl Dibujo {
    /// Agrega una capa con su color en rojo, verde y azul. Si el nombre ya está, devuelve esa.
    pub fn capa(&mut self, nombre: &str, color: [u8; 3]) -> Result<Capa, String> {
        const PROHIBIDAS: &str = "<>/\\\":;?*|,=`";
        let nombre = nombre.trim();
        if nombre.is_empty() || nombre.chars().count() > 255 {
            return Err("El nombre de una capa tiene que llevar entre 1 y 255 letras.".to_owned());
        }
        if let Some(c) = nombre.chars().find(|c| c.is_control() || PROHIBIDAS.contains(*c)) {
            return Err(format!(
                "El nombre de capa «{nombre}» lleva «{c}», que el DXF no admite."
            ));
        }
        // El DXF no distingue mayúsculas en los nombres de capa.
        let igual = |c: &Ficha| c.nombre.to_uppercase() == nombre.to_uppercase();
        Ok(Capa(self.capas.iter().position(igual).unwrap_or_else(|| {
            self.capas.push(Ficha {
                nombre: nombre.to_owned(),
                color,
                apagada: false,
            });
            self.capas.len() - 1
        })))
    }

    /// La capa va completa pero no se ve hasta que alguien la encienda. Si no existe, no hace nada.
    pub fn apagar(&mut self, nombre: &str) {
        for c in self.capas.iter_mut().filter(|c| c.nombre == nombre) {
            c.apagada = true;
        }
    }

    /// Lado de la cruz con que se ve cada punto, en metros. Lo que no sea positivo no cambia nada.
    pub fn cruz(&mut self, lado: f64) {
        if lado.is_finite() && lado > 0.0 {
            self.cruz = lado;
        }
    }

    /// Polilínea 3D. Una cerrada no repite el primer punto al final.
    pub fn polilinea(&mut self, capa: Capa, puntos: Vec<Coordenada>, cerrada: bool) {
        self.entidades.push((capa, Entidad::Polilinea { puntos, cerrada }));
    }

    pub fn cara(&mut self, capa: Capa, vertices: [Coordenada; 3]) {
        self.entidades.push((capa, Entidad::Cara(vertices)));
    }

    pub fn punto(&mut self, capa: Capa, lugar: Coordenada) {
        self.entidades.push((capa, Entidad::Punto(lugar)));
    }

    /// Texto de una línea, con la altura en metros. Un salto de línea o tabulación pasa a espacio.
    pub fn texto(&mut self, capa: Capa, lugar: Coordenada, altura: f64, texto: &str) {
        self.escribir(capa, lugar, altura, texto, false);
    }

    /// Como [`Self::texto`], pero termina en ese lugar: para encolumnar números.
    pub fn texto_hasta(&mut self, capa: Capa, lugar: Coordenada, altura: f64, texto: &str) {
        self.escribir(capa, lugar, altura, texto, true);
    }

    fn escribir(&mut self, capa: Capa, lugar: Coordenada, altura: f64, texto: &str, termina: bool) {
        let texto = texto.to_owned();
        let e = Entidad::Texto {
            lugar,
            altura,
            texto,
            termina,
        };
        self.entidades.push((capa, e));
    }

    /// El archivo completo. Falla si algo no se puede representar, sin escribir nada a medias.
    pub fn a_dxf(&self) -> Result<Vec<u8>, String> {
        let limites = self.controlar()?;
        let mut cuerpo = Escritor::default();
        let espacio = cuerpo.tablas(&self.capas, limites);
        cuerpo.par(0, "SECTION");
        cuerpo.par(2, "ENTITIES");
        for (capa, e) in &self.entidades {
            cuerpo.entidad(&self.capas[capa.0].nombre, espacio, e);
        }
        cuerpo.par(0, "ENDSEC");
        cuerpo.objetos();
        cuerpo.par(0, "EOF");

        // El encabezado va primero pero necesita saber cuántos identificadores se usaron.
        let mut salida = Escritor::default();
        salida.encabezado(limites, self.cruz, cuerpo.ultimo + 1);
        salida.texto.push_str(&cuerpo.texto);
        // Aquí ya no queda ningún carácter fuera de Latin-1: `escapar` los convirtió.
        Ok(salida.texto.chars().map(|c| u8::try_from(c).unwrap_or(b'?')).collect())
    }

    /// Comprueba cada entidad y devuelve la esquina mínima y la máxima.
    fn controlar(&self) -> Result<[Coordenada; 2], String> {
        let mut limites: Option<[Coordenada; 2]> = None;
        for (capa, e) in &self.entidades {
            let Some(Ficha { nombre, .. }) = self.capas.get(capa.0) else {
                return Err("Hay una entidad en una capa de otro dibujo.".to_owned());
            };
            let puntos = match e {
                Entidad::Polilinea { puntos, .. } if puntos.len() < 2 => {
                    return Err(format!("Una línea de la capa «{nombre}» tiene menos de dos puntos."));
                }
                Entidad::Polilinea { puntos, .. } => puntos.as_slice(),
                Entidad::Cara(v) => v,
                Entidad::Texto { altura, .. } if !(altura.is_finite() && *altura > 0.0) => {
                    return Err(format!("Un texto de la capa «{nombre}» no tiene una altura válida."));
                }
                Entidad::Punto(p) | Entidad::Texto { lugar: p, .. } => std::slice::from_ref(p),
            };
            for p in puntos {
                if ![p.norte, p.este, p.cota].iter().all(|v| v.is_finite()) {
                    return Err(format!("Una coordenada de la capa «{nombre}» no es un número."));
                }
                let [a, b] = limites.get_or_insert([*p; 2]);
                *a = Coordenada::nueva(a.norte.min(p.norte), a.este.min(p.este), a.cota.min(p.cota));
                *b = Coordenada::nueva(b.norte.max(p.norte), b.este.max(p.este), b.cota.max(p.cota));
            }
        }
        Ok(limites.unwrap_or_default())
    }
}

/// Deja el texto en Latin-1: lo demás va como `\U+` y cuatro cifras, como manda el formato.
fn escapar(s: &str) -> String {
    let mut salida = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            // El acento circunflejo solo anuncia un carácter de control; suelto lleva un espacio.
            '^' => salida.push_str("^ "),
            c if c.is_control() => salida.push(' '),
            c if u8::try_from(c).is_ok() => salida.push(c),
            c => {
                for u in c.encode_utf16(&mut [0; 2]) {
                    salida.push_str(&format!("\\U+{u:04X}"));
                }
            }
        }
    }
    salida
}

/// El color numerado más parecido entre los siete que la especificación nombra.
fn color_numerado(c: [u8; 3]) -> usize {
    const BASICOS: [[u8; 3]; 7] = [
        [255, 0, 0],
        [255, 255, 0],
        [0, 255, 0],
        [0, 255, 255],
        [0, 0, 255],
        [255, 0, 255],
        [255, 255, 255],
    ];
    // El 7 se ve blanco sobre negro y negro sobre blanco: sirve para todos los grises.
    if c.iter().max().zip(c.iter().min()).is_some_and(|(a, b)| a - b < 32) {
        return 7;
    }
    let lejos = |b: &[u8; 3]| -> u32 { (0..3).map(|k| u32::from(b[k].abs_diff(c[k])).pow(2)).sum() };
    (0..7).min_by_key(|i| lejos(&BASICOS[*i])).map_or(7, |i| i + 1)
}

#[derive(Default)]
struct Escritor {
    texto: String,
    /// Último identificador usado. El 0 significa «sin dueño».
    ultimo: u64,
}

impl Escritor {
    fn par(&mut self, codigo: u16, valor: impl Display) {
        self.texto.push_str(&format!("{codigo}\r\n{valor}\r\n"));
    }

    /// `Display` da la menor cantidad de cifras que devuelve el mismo `f64`, y nunca usa exponente.
    fn real(&mut self, codigo: u16, v: f64) {
        let s = v.to_string();
        let punto = if s.contains('.') { "" } else { ".0" };
        self.par(codigo, format_args!("{s}{punto}"));
    }

    fn lugar(&mut self, codigo: u16, p: Coordenada) {
        self.real(codigo, p.este);
        self.real(codigo + 10, p.norte);
        self.real(codigo + 20, p.cota);
    }

    /// Identificador nuevo y su dueño.
    fn identificar(&mut self, codigo: u16, duenio: u64) -> u64 {
        self.ultimo += 1;
        let propio = self.ultimo;
        self.par(codigo, format_args!("{propio:X}"));
        self.par(330, format_args!("{duenio:X}"));
        propio
    }

    fn encabezado(&mut self, [a, b]: [Coordenada; 2], cruz: f64, siguiente: u64) {
        self.par(0, "SECTION");
        self.par(2, "HEADER");
        self.par(9, "$ACADVER");
        self.par(1, "AC1018");
        self.par(9, "$DWGCODEPAGE");
        self.par(3, "ANSI_1252");
        // Metros.
        self.par(9, "$INSUNITS");
        self.par(70, 6);
        self.par(9, "$MEASUREMENT");
        self.par(70, 1);
        // Los puntos se ven como una cruz; por defecto serían un píxel.
        self.par(9, "$PDMODE");
        self.par(70, 3);
        // Sin medida propia, cada cruz ocupa el 5 % de la pantalla y un terreno queda tapado.
        self.par(9, "$PDSIZE");
        self.real(40, cruz);
        self.par(9, "$EXTMIN");
        self.lugar(10, a);
        self.par(9, "$EXTMAX");
        self.lugar(10, b);
        self.par(9, "$HANDSEED");
        self.par(5, format_args!("{siguiente:X}"));
        self.par(0, "ENDSEC");
        self.par(0, "SECTION");
        self.par(2, "CLASSES");
        self.par(0, "ENDSEC");
    }

    fn tabla(&mut self, nombre: &str, cantidad: usize) -> u64 {
        self.par(0, "TABLE");
        self.par(2, nombre);
        let t = self.identificar(5, 0);
        self.par(100, "AcDbSymbolTable");
        self.par(70, cantidad);
        t
    }

    fn registro(&mut self, tipo: &str, clase: &str, tabla: u64, nombre: &str) -> u64 {
        self.par(0, tipo);
        let r = self.identificar(if tipo == "DIMSTYLE" { 105 } else { 5 }, tabla);
        self.par(100, "AcDbSymbolTableRecord");
        self.par(100, clase);
        self.par(2, nombre);
        r
    }

    /// Tablas y bloques obligatorios. Devuelve el dueño de todo lo que está en el espacio modelo.
    fn tablas(&mut self, capas: &[Ficha], limites: [Coordenada; 2]) -> u64 {
        self.par(0, "SECTION");
        self.par(2, "TABLES");

        let t = self.tabla("VPORT", 1);
        self.vista(t, limites);
        self.par(0, "ENDTAB");

        let t = self.tabla("LTYPE", 3);
        for nombre in ["ByBlock", "ByLayer", "Continuous"] {
            self.registro("LTYPE", "AcDbLinetypeTableRecord", t, nombre);
            self.par(70, 0);
            self.par(3, "");
            self.par(72, 65);
            self.par(73, 0);
            self.real(40, 0.0);
        }
        self.par(0, "ENDTAB");

        // La capa 0 existe siempre, la haya pedido alguien o no.
        let propia = capas.iter().any(|c| c.nombre == "0");
        let cero = (!propia).then(|| Ficha {
            nombre: "0".to_owned(),
            color: [255; 3],
            apagada: false,
        });
        let t = self.tabla("LAYER", capas.len() + usize::from(!propia));
        for Ficha { nombre, color, apagada } in cero.iter().chain(capas) {
            self.registro("LAYER", "AcDbLayerTableRecord", t, &escapar(nombre));
            self.par(70, 0);
            // Una capa apagada lleva su color en negativo.
            let signo = if *apagada { "-" } else { "" };
            self.par(62, format_args!("{signo}{}", color_numerado(*color)));
            let [r, g, b] = *color;
            self.par(420, u32::from_be_bytes([0, r, g, b]));
            self.par(6, "Continuous");
        }
        self.par(0, "ENDTAB");

        let t = self.tabla("STYLE", 1);
        self.registro("STYLE", "AcDbTextStyleTableRecord", t, "Standard");
        self.par(70, 0);
        self.real(40, 0.0);
        self.real(41, 1.0);
        self.real(50, 0.0);
        self.par(71, 0);
        self.real(42, 1.0);
        self.par(3, "txt");
        self.par(4, "");
        self.par(0, "ENDTAB");

        for nombre in ["VIEW", "UCS"] {
            self.tabla(nombre, 0);
            self.par(0, "ENDTAB");
        }

        let t = self.tabla("APPID", 1);
        self.registro("APPID", "AcDbRegAppTableRecord", t, "ACAD");
        self.par(70, 0);
        self.par(0, "ENDTAB");

        let t = self.tabla("DIMSTYLE", 1);
        self.par(100, "AcDbDimStyleTable");
        self.registro("DIMSTYLE", "AcDbDimStyleTableRecord", t, "Standard");
        self.par(70, 0);
        self.par(0, "ENDTAB");

        let t = self.tabla("BLOCK_RECORD", 2);
        let bloques = ["*Model_Space", "*Paper_Space"].map(|nombre| {
            let r = self.registro("BLOCK_RECORD", "AcDbBlockTableRecord", t, nombre);
            self.par(340, 0);
            (nombre, r)
        });
        self.par(0, "ENDTAB");
        self.par(0, "ENDSEC");

        self.par(0, "SECTION");
        self.par(2, "BLOCKS");
        for (nombre, r) in bloques {
            self.par(0, "BLOCK");
            self.comun(r, "0");
            self.par(100, "AcDbBlockBegin");
            self.par(2, nombre);
            self.par(70, 0);
            self.lugar(10, Coordenada::default());
            self.par(3, nombre);
            self.par(1, "");
            self.par(0, "ENDBLK");
            self.comun(r, "0");
            self.par(100, "AcDbBlockEnd");
        }
        self.par(0, "ENDSEC");
        bloques[0].1
    }

    /// Vista inicial sobre el dibujo: en UTM queda a millones de metros del origen.
    fn vista(&mut self, tabla: u64, [a, b]: [Coordenada; 2]) {
        const ASPECTO: f64 = 1.6;
        self.registro("VPORT", "AcDbViewportTableRecord", tabla, "*Active");
        self.par(70, 0);
        for (codigo, [x, y]) in [
            (10, [0.0, 0.0]),
            (11, [1.0, 1.0]),
            (12, [(a.este + b.este) / 2.0, (a.norte + b.norte) / 2.0]),
        ] {
            self.real(codigo, x);
            self.real(codigo + 10, y);
        }
        self.lugar(16, Coordenada::nueva(0.0, 0.0, 1.0));
        self.lugar(17, Coordenada::default());
        let alto = (b.norte - a.norte).max((b.este - a.este) / ASPECTO);
        self.real(40, if alto > 0.0 { alto * 1.1 } else { 100.0 });
        self.real(41, ASPECTO);
    }

    /// Lo que toda entidad lleva después de su tipo.
    fn comun(&mut self, duenio: u64, capa: &str) -> u64 {
        let propio = self.identificar(5, duenio);
        self.par(100, "AcDbEntity");
        self.par(8, capa);
        propio
    }

    fn entidad(&mut self, capa: &str, espacio: u64, e: &Entidad) {
        let capa = &escapar(capa);
        match e {
            Entidad::Polilinea { puntos, cerrada } => {
                self.par(0, "POLYLINE");
                let propio = self.comun(espacio, capa);
                self.par(100, "AcDb3dPolyline");
                self.par(66, 1);
                self.lugar(10, Coordenada::default());
                self.par(70, 8 + u8::from(*cerrada));
                for p in puntos {
                    self.par(0, "VERTEX");
                    self.comun(propio, capa);
                    self.par(100, "AcDbVertex");
                    self.par(100, "AcDb3dPolylineVertex");
                    self.lugar(10, *p);
                    self.par(70, 32);
                }
                self.par(0, "SEQEND");
                self.comun(propio, capa);
            }
            Entidad::Cara([a, b, c]) => {
                self.par(0, "3DFACE");
                self.comun(espacio, capa);
                self.par(100, "AcDbFace");
                // Un triángulo repite el tercer vértice en el cuarto.
                for (codigo, p) in (10..).zip([a, b, c, c]) {
                    self.lugar(codigo, *p);
                }
            }
            Entidad::Punto(p) => {
                self.par(0, "POINT");
                self.comun(espacio, capa);
                self.par(100, "AcDbPoint");
                self.lugar(10, *p);
            }
            Entidad::Texto {
                lugar,
                altura,
                texto,
                termina,
            } => {
                self.par(0, "TEXT");
                self.comun(espacio, capa);
                self.par(100, "AcDbText");
                // Alineado a la derecha manda el segundo lugar; el primero es para quien no lo lee.
                let ancho = 0.8 * altura * texto.chars().count() as f64;
                let corre = if *termina { ancho } else { 0.0 };
                self.lugar(10, Coordenada::nueva(lugar.norte, lugar.este - corre, lugar.cota));
                self.real(40, *altura);
                self.par(1, escapar(texto));
                if *termina {
                    self.par(72, 2);
                    self.lugar(11, *lugar);
                }
                self.par(100, "AcDbText");
            }
        }
    }

    /// El diccionario raíz es obligatorio aunque no haya objetos.
    fn objetos(&mut self) {
        self.par(0, "SECTION");
        self.par(2, "OBJECTS");
        self.par(0, "DICTIONARY");
        let raiz = self.identificar(5, 0);
        self.par(100, "AcDbDictionary");
        self.par(281, 1);
        self.par(3, "ACAD_GROUP");
        self.par(350, format_args!("{:X}", raiz + 1));
        self.par(0, "DICTIONARY");
        self.identificar(5, raiz);
        self.par(100, "AcDbDictionary");
        self.par(281, 1);
        self.par(0, "ENDSEC");
    }
}

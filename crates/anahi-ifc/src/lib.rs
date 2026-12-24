// SPDX-License-Identifier: GPL-3.0-or-later
//! Escribe un modelo IFC4 (ISO 16739-1): superficies, sólidos, tubos y líneas ubicados en su sistema
//! de coordenadas, con sus propiedades.
//!
//! Las coordenadas entran en metros, como este, norte y cota, restado [`Modelo::origen`].

mod paso;

use std::collections::HashSet;

use paso::{identificador, lista, puntos, real, texto};

pub struct Modelo {
    pub nombre: String,
    pub descripcion: String,
    /// `AAAA-MM-DDTHH:MM:SS`.
    pub fecha: String,
    /// Nombre y versión del programa que lo hace.
    pub programa: [String; 2],
    /// Este y norte del 0,0 del modelo.
    pub origen: [f64; 2],
    pub sistema: Sistema,
    pub redes: Vec<Red>,
    pub elementos: Vec<Elemento>,
}

/// Dónde está el modelo.
#[derive(Default)]
pub struct Sistema {
    /// Como «EPSG:32721» o, si no tiene código, su nombre.
    pub nombre: String,
    pub descripcion: String,
    /// Datum, y zona como «21S», si es UTM.
    pub utm: Option<[String; 2]>,
    /// Latitud y longitud del 0,0 del modelo, en grados.
    pub lugar: Option<[f64; 2]>,
}

pub struct Red {
    pub nombre: String,
    pub servicio: Servicio,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Servicio {
    Cloacal,
    Pluvial,
    Agua,
    Incendio,
}

/// Qué es cada parte. Decide la clase IFC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clase {
    Terreno,
    /// Lo que se construye o se excava: tierra, caminos y capas.
    Obra,
    Tubo,
    Camara,
    /// Con cuántos tubos junta.
    Accesorio(usize),
    Valvula,
    Hidrante,
    /// Lindero o eje: una línea con nombre.
    Linea,
}

pub enum Forma {
    Malla {
        vertices: Vec<[f64; 3]>,
        caras: Vec<[usize; 3]>,
    },
    /// De un centro al otro. Sin espesor, es macizo.
    Cilindro {
        puntas: [[f64; 3]; 2],
        radio: f64,
        espesor: Option<f64>,
    },
    Linea(Vec<[f64; 3]>),
}

pub enum Valor {
    Texto(String),
    Largo(f64),
    Area(f64),
    Volumen(f64),
    Numero(f64),
}

pub struct Elemento {
    pub clase: Clase,
    pub nombre: String,
    /// Como «Corte» o «Subrasante».
    pub tipo: String,
    pub forma: Forma,
    pub color: [u8; 3],
    /// De 0, opaco, a 1.
    pub transparencia: f64,
    /// Su lugar en [`Modelo::redes`].
    pub red: Option<usize>,
    pub propiedades: Vec<(&'static str, Valor)>,
}

pub fn escribir(m: &Modelo) -> String {
    let mut a = Archivo {
        lineas: Vec::new(),
        base: format!("{}|{}|{}", m.nombre, m.origen[0], m.origen[1]),
        dados: HashSet::new(),
    };
    a.modelo(m);
    let [programa, version] = &m.programa;
    let mut s = format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(({}),'2;1');\nFILE_NAME({},{},(''),(''),{},{},'');\n\
         FILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n",
        texto(&m.descripcion),
        texto(&format!("{}.ifc", m.nombre)),
        texto(&m.fecha),
        texto(&format!("{programa} {version}")),
        texto(programa),
    );
    for (i, l) in a.lineas.iter().enumerate() {
        s += &format!("#{}={l};\n", i + 1);
    }
    s + "ENDSEC;\nEND-ISO-10303-21;\n"
}

/// Una línea ya escrita del archivo.
#[derive(Clone, Copy)]
struct Ref(usize);

impl std::fmt::Display for Ref {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "#{}", self.0)
    }
}

struct Archivo {
    lineas: Vec<String>,
    base: String,
    dados: HashSet<String>,
}

impl Archivo {
    fn poner(&mut self, linea: String) -> Ref {
        self.lineas.push(linea);
        Ref(self.lineas.len())
    }

    /// Dos partes con el mismo nombre no comparten identificador.
    fn id(&mut self, clave: &str) -> String {
        let clave = format!("{}|{clave}", self.base);
        let mut id = identificador(&clave);
        let mut n = 1;
        while !self.dados.insert(id.clone()) {
            n += 1;
            id = identificador(&format!("{clave}|{n}"));
        }
        texto(&id)
    }

    fn punto(&mut self, p: &[f64]) -> Ref {
        self.poner(format!("IFCCARTESIANPOINT({})", lista(p.iter().map(|v| real(*v)))))
    }

    fn rumbo(&mut self, p: [f64; 3]) -> Ref {
        self.poner(format!("IFCDIRECTION({})", lista(p.iter().map(|v| real(*v)))))
    }

    fn modelo(&mut self, m: &Modelo) {
        let unidades = [
            ("LENGTHUNIT", "METRE"),
            ("AREAUNIT", "SQUARE_METRE"),
            ("VOLUMEUNIT", "CUBIC_METRE"),
            ("PLANEANGLEUNIT", "RADIAN"),
        ]
        .map(|(que, cual)| self.poner(format!("IFCSIUNIT(*,.{que}.,$,.{cual}.)")));
        let metro = unidades[0];
        let unidades = self.poner(format!(
            "IFCUNITASSIGNMENT({})",
            lista(unidades.iter().map(Ref::to_string))
        ));
        let cero = self.punto(&[0.0; 3]);
        let ejes = self.poner(format!("IFCAXIS2PLACEMENT3D({cero},$,$)"));
        let contexto = self.poner(format!(
            "IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,0.00001,{ejes},$)"
        ));
        let sub = |a: &mut Self, nombre: &str| {
            a.poner(format!(
                "IFCGEOMETRICREPRESENTATIONSUBCONTEXT('{nombre}','Model',*,*,*,*,{contexto},$,.MODEL_VIEW.,$)"
            ))
        };
        let contextos = [sub(self, "Body"), sub(self, "Axis")];
        self.ubicar(m, contexto, metro);

        let id = self.id("proyecto");
        let nombre = texto(&m.nombre);
        let proyecto = self.poner(format!("IFCPROJECT({id},$,{nombre},$,$,$,$,({contexto}),{unidades})"));
        let lugar = self.poner(format!("IFCLOCALPLACEMENT($,{ejes})"));
        let [latitud, longitud] = m
            .sistema
            .lugar
            .map_or_else(|| ["$".to_owned(), "$".to_owned()], |g| g.map(sexagesimal));
        let id = self.id("sitio");
        let sitio = self.poner(format!(
            "IFCSITE({id},$,{nombre},$,$,{lugar},$,$,.ELEMENT.,{latitud},{longitud},$,$,$)"
        ));
        let id = self.id("proyecto y sitio");
        self.poner(format!("IFCRELAGGREGATES({id},$,$,$,{proyecto},({sitio}))"));

        let mut de_red = vec![Vec::new(); m.redes.len()];
        let mut todos = Vec::new();
        for e in &m.elementos {
            let r = self.elemento(e, contextos, lugar);
            todos.push(r);
            if let Some(v) = e.red.and_then(|k| de_red.get_mut(k)) {
                v.push(r);
            }
        }
        if !todos.is_empty() {
            let id = self.id("contenido");
            let todos = lista(todos.iter().map(Ref::to_string));
            self.poner(format!("IFCRELCONTAINEDINSPATIALSTRUCTURE({id},$,$,$,{todos},{sitio})"));
        }
        for (r, suyos) in m.redes.iter().zip(de_red).filter(|(_, v)| !v.is_empty()) {
            let servicio = match r.servicio {
                Servicio::Cloacal => "SEWAGE",
                Servicio::Pluvial => "STORMWATER",
                Servicio::Agua => "DOMESTICCOLDWATER",
                Servicio::Incendio => "FIREPROTECTION",
            };
            let id = self.id(&format!("red|{}", r.nombre));
            let red = self.poner(format!(
                "IFCDISTRIBUTIONSYSTEM({id},$,{},$,$,$,.{servicio}.)",
                texto(&r.nombre)
            ));
            let id = self.id(&format!("partes de red|{}", r.nombre));
            let suyos = lista(suyos.iter().map(Ref::to_string));
            self.poner(format!("IFCRELASSIGNSTOGROUP({id},$,$,$,{suyos},$,{red})"));
            let id = self.id(&format!("red en el sitio|{}", r.nombre));
            self.poner(format!("IFCRELSERVICESBUILDINGS({id},$,$,$,{red},({sitio}))"));
        }
    }

    /// El origen del modelo en su sistema de coordenadas.
    fn ubicar(&mut self, m: &Modelo, contexto: Ref, metro: Ref) {
        let s = &m.sistema;
        let [datum, proyeccion, zona] = s.utm.as_ref().map_or_else(
            || ["$"; 3].map(str::to_owned),
            |[d, z]| [texto(d), texto("UTM"), texto(z)],
        );
        let crs = self.poner(format!(
            "IFCPROJECTEDCRS({},{},{datum},$,{proyeccion},{zona},{metro})",
            texto(&s.nombre),
            texto(&s.descripcion),
        ));
        self.poner(format!(
            "IFCMAPCONVERSION({contexto},{crs},{},{},0.,1.,0.,1.)",
            real(m.origen[0]),
            real(m.origen[1])
        ));
    }

    fn elemento(&mut self, e: &Elemento, [cuerpo, eje]: [Ref; 2], sitio: Ref) -> Ref {
        let (contexto, nombre, clase, forma) = match &e.forma {
            Forma::Malla { vertices, caras } => {
                let v = self.poner(format!("IFCCARTESIANPOINTLIST3D({})", puntos(vertices)));
                let cerrada = if es_cerrada(caras) { ".T." } else { ".F." };
                let caras = lista(caras.iter().map(|c| lista(c.iter().map(|i| (i + 1).to_string()))));
                let f = format!("IFCTRIANGULATEDFACESET({v},$,{cerrada},{caras},$)");
                (cuerpo, "Body", "Tessellation", self.poner(f))
            }
            Forma::Cilindro { puntas, radio, espesor } => {
                (cuerpo, "Body", "SweptSolid", self.cilindro(*puntas, *radio, *espesor))
            }
            Forma::Linea(v) => {
                let v: Vec<Ref> = v.iter().map(|p| self.punto(p)).collect();
                let f = format!("IFCPOLYLINE({})", lista(v.iter().map(Ref::to_string)));
                (eje, "Axis", "Curve3D", self.poner(f))
            }
        };
        self.pintar(e, forma);
        let forma = self.poner(format!(
            "IFCSHAPEREPRESENTATION({contexto},'{nombre}','{clase}',({forma}))"
        ));
        let forma = self.poner(format!("IFCPRODUCTDEFINITIONSHAPE($,$,({forma}))"));
        let ejes = {
            let cero = self.punto(&[0.0; 3]);
            self.poner(format!("IFCAXIS2PLACEMENT3D({cero},$,$)"))
        };
        let lugar = self.poner(format!("IFCLOCALPLACEMENT({sitio},{ejes})"));
        // El nombre de una cámara se repite entre redes.
        let clave = format!("{:?}|{}|{}|{}", e.red, e.tipo, e.nombre, matches!(e.clase, Clase::Tubo));
        let id = self.id(&clave);
        let comun = format!("({id},$,{},$,{},{lugar},{forma}", texto(&e.nombre), texto(&e.tipo));
        let r = match e.clase {
            Clase::Terreno => format!("IFCGEOGRAPHICELEMENT{comun},$,.TERRAIN.)"),
            Clase::Obra => format!("IFCCIVILELEMENT{comun},$)"),
            Clase::Tubo => format!("IFCPIPESEGMENT{comun},$,.RIGIDSEGMENT.)"),
            Clase::Camara => format!("IFCDISTRIBUTIONCHAMBERELEMENT{comun},$,.MANHOLE.)"),
            Clase::Accesorio(n) => {
                let cual = match n {
                    0 | 1 => "OBSTRUCTION",
                    2 => "BEND",
                    _ => "JUNCTION",
                };
                format!("IFCPIPEFITTING{comun},$,.{cual}.)")
            }
            Clase::Valvula => format!("IFCVALVE{comun},$,.ISOLATING.)"),
            Clase::Hidrante => format!("IFCFIRESUPPRESSIONTERMINAL{comun},$,.FIREHYDRANT.)"),
            Clase::Linea => format!("IFCANNOTATION{comun})"),
        };
        let r = self.poner(r);
        self.propiedades(e, &clave, r);
        r
    }

    fn propiedades(&mut self, e: &Elemento, clave: &str, de: Ref) {
        if e.propiedades.is_empty() {
            return;
        }
        let v: Vec<Ref> = (e.propiedades.iter())
            .map(|(nombre, v)| {
                let v = match v {
                    Valor::Texto(s) => format!("IFCTEXT({})", texto(s)),
                    Valor::Largo(v) => format!("IFCLENGTHMEASURE({})", real(*v)),
                    Valor::Area(v) => format!("IFCAREAMEASURE({})", real(*v)),
                    Valor::Volumen(v) => format!("IFCVOLUMEMEASURE({})", real(*v)),
                    Valor::Numero(v) => format!("IFCREAL({})", real(*v)),
                };
                self.poner(format!("IFCPROPERTYSINGLEVALUE({},$,{v},$)", texto(nombre)))
            })
            .collect();
        let id = self.id(&format!("propiedades|{clave}"));
        let v = lista(v.iter().map(Ref::to_string));
        let grupo = self.poner(format!("IFCPROPERTYSET({id},$,'Solum',$,{v})"));
        let id = self.id(&format!("propiedades de|{clave}"));
        self.poner(format!("IFCRELDEFINESBYPROPERTIES({id},$,$,$,({de}),{grupo})"));
    }

    fn pintar(&mut self, e: &Elemento, forma: Ref) {
        let [r, g, b] = e.color.map(|c| real((f64::from(c) / 255.0 * 1000.0).round() / 1000.0));
        let color = self.poner(format!("IFCCOLOURRGB($,{r},{g},{b})"));
        let nombre = texto(&e.tipo);
        let estilo = if matches!(e.forma, Forma::Linea(_)) {
            self.poner(format!("IFCCURVESTYLE({nombre},$,$,{color},$)"))
        } else {
            let t = real(e.transparencia);
            let sombra = self.poner(format!("IFCSURFACESTYLESHADING({color},{t})"));
            self.poner(format!("IFCSURFACESTYLE({nombre},.BOTH.,({sombra}))"))
        };
        self.poner(format!("IFCSTYLEDITEM({forma},({estilo}),$)"));
    }

    fn cilindro(&mut self, [a, b]: [[f64; 3]; 2], radio: f64, espesor: Option<f64>) -> Ref {
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let largo = d[0].hypot(d[1]).hypot(d[2]);
        let z = d.map(|v| v / largo);
        // Cualquier perpendicular: el perfil es redondo.
        let plano = z[0].hypot(z[1]);
        let x = if plano > 1e-9 {
            [-z[1] / plano, z[0] / plano, 0.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let (en, z, x) = (self.punto(&a), self.rumbo(z), self.rumbo(x));
        let lugar = self.poner(format!("IFCAXIS2PLACEMENT3D({en},{z},{x})"));
        let perfil = match espesor {
            Some(e) => format!("IFCCIRCLEHOLLOWPROFILEDEF(.AREA.,$,$,{},{})", real(radio), real(e)),
            None => format!("IFCCIRCLEPROFILEDEF(.AREA.,$,$,{})", real(radio)),
        };
        let perfil = self.poner(perfil);
        let arriba = self.rumbo([0.0, 0.0, 1.0]);
        self.poner(format!(
            "IFCEXTRUDEDAREASOLID({perfil},{lugar},{arriba},{})",
            real(largo)
        ))
    }
}

/// Cada lado aparece una vez en cada sentido.
fn es_cerrada(caras: &[[usize; 3]]) -> bool {
    let mut lados = HashSet::new();
    let una_vez = caras
        .iter()
        .flat_map(|[a, b, c]| [(*a, *b), (*b, *c), (*c, *a)])
        .all(|l| lados.insert(l));
    una_vez && lados.iter().all(|(a, b)| lados.contains(&(*b, *a)))
}

/// Grados, minutos, segundos y millonésimas, todos con el mismo signo.
#[allow(clippy::cast_possible_truncation)] // 180° son 6,5e11 millonésimas de segundo
fn sexagesimal(grados: f64) -> String {
    let t = (grados * 3600.0 * 1e6).round() as i64;
    let partes = [
        t / 3_600_000_000,
        t / 60_000_000 % 60,
        t / 1_000_000 % 60,
        t % 1_000_000,
    ];
    lista(partes.iter().map(i64::to_string))
}

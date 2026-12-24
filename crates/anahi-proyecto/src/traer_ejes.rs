// SPDX-License-Identifier: GPL-3.0-or-later
//! Ejes que vienen de otro programa en un LandXML.
//!
//! El archivo los describe por tramos y Solum por vértices: acá se busca la poligonal que da los mismos tramos,
//! y después se mide cuánto se aparta una descripción de la otra.

use std::f64::consts::{PI, TAU};

use anahi_eje::{Eje, Error, Vertice};
use anahi_formato::landxml::{self, Forma};
use anahi_formato::{landxml_ejes, slm};

use crate::Proyecto;
use crate::ejes::{base, eje_nuevo};
use crate::numeros::num;

/// Desde este giro, la unión de dos tramos es un quiebre y no un redondeo del archivo.
const QUIEBRE: f64 = 2e-3;
/// Diferencia con el archivo que se avisa, y la que ya es otro eje.
const AVISAR: f64 = 0.02;
const OTRO: f64 = 0.5;

/// Lo que se trajo del archivo.
#[derive(Debug)]
pub struct Traidos {
    pub cuantos: usize,
    /// Con el nombre del eje adelante.
    pub avisos: Vec<String>,
}

fn resta(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn acimut(a: [f64; 2], b: [f64; 2]) -> f64 {
    let [dx, dy] = resta(b, a);
    dx.atan2(dy)
}

/// Entre −π y π.
fn giro(a: f64, b: f64) -> f64 {
    let d = (b - a).rem_euclid(TAU);
    if d > PI { d - TAU } else { d }
}

fn mas(p: [f64; 2], az: f64, d: f64) -> [f64; 2] {
    [p[0] + d * az.sin(), p[1] + d * az.cos()]
}

/// Dónde se cortan la recta que sale de `a` y la que llega a `b`.
fn corte(a: [f64; 2], za: f64, b: [f64; 2], zb: f64) -> Option<[f64; 2]> {
    let ((sa, ca), (sb, cb)) = (za.sin_cos(), zb.sin_cos());
    let d = sa * cb - ca * sb;
    let [dx, dy] = resta(b, a);
    (d.abs() > 1e-9).then(|| mas(a, za, (dx * cb - dy * sb) / d))
}

enum Clase {
    Recta,
    /// Centro, radio y cuánto gira, siempre positivo.
    Arco([f64; 2], f64, f64),
    Entrada(f64),
    Salida(f64),
}

struct Paso {
    puntas: [[f64; 2]; 2],
    acimutes: [f64; 2],
    /// 1 a la derecha, −1 a la izquierda.
    lado: f64,
    largo: f64,
    clase: Clase,
}

/// Un tramo con sus acimutes, en coordenadas de la obra. Nada, si no tiene largo.
fn paso(t: &landxml::Tramo, origen: [f64; 2]) -> Result<Option<Paso>, String> {
    let local = |[n, e]: [f64; 2]| [e - origen[0], n - origen[1]];
    let puntas = [local(t.desde), local(t.hasta)];
    let recto = acimut(puntas[0], puntas[1]);
    let [dx, dy] = resta(puntas[1], puntas[0]);
    if dx.hypot(dy) < 1e-6 && !matches!(t.forma, Forma::Arco { .. }) {
        return Ok(None);
    }
    let lado = |derecha: bool| if derecha { 1.0 } else { -1.0 };
    let paso = |lado, acimutes, clase| {
        Ok(Some(Paso {
            puntas,
            acimutes,
            lado,
            largo: t.largo,
            clase,
        }))
    };
    match t.forma {
        Forma::Recta => paso(1.0, [recto; 2], Clase::Recta),
        Forma::Arco { centro, radio, derecha } => {
            let (c, s) = (local(centro), lado(derecha));
            let acimutes = puntas.map(|p| acimut(c, p) + s * PI / 2.0);
            let g = (s * (acimutes[1] - acimutes[0])).rem_euclid(TAU);
            // Menos que cero por redondeo no es una vuelta entera.
            if !(1e-9..TAU - 1e-6).contains(&g) {
                return Ok(None);
            }
            paso(s, acimutes, Clase::Arco(c, radio, g))
        }
        Forma::Clotoide { radios, corte, derecha } => {
            let acimutes = [acimut(puntas[0], local(corte)), acimut(local(corte), puntas[1])];
            match radios {
                [None, None] => paso(1.0, [recto; 2], Clase::Recta),
                [None, Some(r)] => paso(lado(derecha), acimutes, Clase::Entrada(r)),
                [Some(r), None] => paso(lado(derecha), acimutes, Clase::Salida(r)),
                _ => Err("trae una clotoide entre dos curvas de distinto radio, que Solum no arma".to_owned()),
            }
        }
    }
}

/// Acimut con el que un tramo termina y sigue el otro. La recta es la que mejor lo dice, y después el arco.
fn acordar(a: &mut Paso, b: &mut Paso) {
    if giro(a.acimutes[1], b.acimutes[0]).abs() > QUIEBRE {
        return;
    }
    let peso = |p: &Paso| match p.clase {
        Clase::Recta => 1e6 + p.largo,
        Clase::Arco(_, r, _) => 1e3 + r,
        _ => 0.0,
    };
    if peso(a) >= peso(b) {
        b.acimutes[0] = a.acimutes[1];
    } else {
        a.acimutes[1] = b.acimutes[0];
    }
}

/// Los vértices que dan esos tramos.
fn poligonal(mut pasos: Vec<Paso>) -> Result<Vec<Vertice>, String> {
    let quiebre = |punto| Vertice {
        punto,
        ..Vertice::default()
    };
    for i in 1..pasos.len() {
        let (a, b) = pasos.split_at_mut(i);
        if let ([.., a], [b, ..]) = (a, b) {
            let [dx, dy] = resta(b.puntas[0], a.puntas[1]);
            if dx.hypot(dy) > 0.05 {
                return Err("tiene tramos que no se tocan".to_owned());
            }
            acordar(a, b);
        }
    }
    let (Some(primero), Some(ultimo)) = (pasos.first(), pasos.last()) else {
        return Err("no tiene largo".to_owned());
    };
    let mut v = vec![quiebre(primero.puntas[0])];
    let mut i = 0;
    while i < pasos.len() {
        if i > 0 && giro(pasos[i - 1].acimutes[1], pasos[i].acimutes[0]).abs() > 1e-6 {
            v.push(quiebre(pasos[i].puntas[0]));
        }
        if matches!(pasos[i].clase, Clase::Recta) {
            i += 1;
            continue;
        }
        // Una curva: clotoide, arco y clotoide, o lo que haya de eso.
        let (desde, lado) = (i, pasos[i].lado);
        let sigue = |i: usize| pasos.get(i).filter(|p| p.lado == lado);
        let mut clotoides = [0.0; 2];
        let mut radio = None;
        let mut arco = None;
        if let Some(Paso {
            clase: Clase::Entrada(r),
            largo,
            ..
        }) = sigue(i)
        {
            (clotoides[0], radio) = (*largo, Some(*r));
            i += 1;
        }
        let entra = radio;
        if let Some(Paso {
            clase: Clase::Arco(c, r, g),
            acimutes,
            ..
        }) = sigue(i)
        {
            (arco, radio) = (Some((*c, *r, *g, acimutes[0])), Some(*r));
            i += 1;
        }
        let mut sale = None;
        if let (
            Some(_),
            Some(Paso {
                clase: Clase::Salida(r),
                largo,
                ..
            }),
        ) = (radio, sigue(i))
        {
            (clotoides[1], sale) = (*largo, Some(*r));
            i += 1;
        }
        if let Some(r) = radio
            && [entra, sale].into_iter().flatten().any(|q| (q / r - 1.0).abs() > 1e-3)
        {
            return Err("trae una clotoide que no llega al radio de su curva".to_owned());
        }
        let (Some(radio), true) = (radio, arco.is_some() || clotoides.iter().all(|l| *l > 0.0)) else {
            return Err("trae una clotoide que no llega a ninguna curva".to_owned());
        };
        let (a, b) = (&pasos[desde], &pasos[i - 1]);
        // Con más de un tercio de vuelta el vértice se va lejos: la curva se parte en varias iguales.
        let mut cortes = vec![(a.puntas[0], a.acimutes[0])];
        if let Some((c, r, g, z)) = arco {
            let total = g + (clotoides[0] + clotoides[1]) / (2.0 * radio);
            let partes = (total / 2.0).ceil().max(1.0);
            let mut k = 1.0;
            while k < partes {
                let z = z + lado * g * k / partes;
                cortes.push((mas(c, z - lado * PI / 2.0, r), z));
                k += 1.0;
            }
        }
        cortes.push((b.puntas[1], b.acimutes[1]));
        let ultima = cortes.len() - 2;
        for (k, w) in cortes.windows(2).enumerate() {
            // Una curva que casi no gira no cambia nada.
            let Some(punto) = corte(w[0].0, w[0].1, w[1].0, w[1].1) else {
                continue;
            };
            v.push(Vertice {
                punto,
                radio,
                clotoides: [
                    if k == 0 { clotoides[0] } else { 0.0 },
                    if k == ultima { clotoides[1] } else { 0.0 },
                ],
            });
        }
    }
    v.push(quiebre(ultimo.puntas[1]));
    v.dedup_by(|b, a| {
        let [dx, dy] = resta(b.punto, a.punto);
        b.radio == 0.0 && a.radio == 0.0 && dx.hypot(dy) < 1e-6
    });
    Ok(v)
}

/// Arma el eje. Con coordenadas al milímetro dos curvas seguidas pueden no entrar por un pelo: se achican eso.
fn armar(v: &mut [Vertice]) -> Result<Eje, String> {
    for _ in 0..50 {
        match Eje::nuevo(v) {
            Err(Error::NoEntra { vertice: i, faltan }) if faltan < 0.1 => {
                let [dx, dy] = resta(v[i + 1].punto, v[i].punto);
                let k = 1.0 - 2.0 * (faltan + 1e-6) / dx.hypot(dy);
                v[i].radio *= k;
                v[i + 1].radio *= k;
            }
            Err(Error::ClotoidesLargas { vertice: i, maximo })
                if v[i].clotoides.iter().sum::<f64>() < maximo * 1.01 =>
            {
                let k = maximo * (1.0 - 1e-9) / v[i].clotoides.iter().sum::<f64>();
                v[i].clotoides = v[i].clotoides.map(|l| l * k);
            }
            otro => return otro.map_err(|e| e.to_string()),
        }
    }
    Err("las curvas no entran una al lado de la otra".to_owned())
}

/// Lo más que se aparta el eje de los lugares que da el archivo.
fn diferencia(eje: &Eje, pasos: &[Paso]) -> f64 {
    let mut peor: f64 = 0.0;
    let mut mirar = |p: [f64; 2]| {
        let puntas = [0.0, eje.largo()].into_iter().filter_map(|s| eje.en(s));
        let a_puntas = puntas.map(|l| {
            let [dx, dy] = resta(l.punto, p);
            dx.hypot(dy)
        });
        let d = eje.proyectar(p).map_or(f64::MAX, |(_, d)| d.abs());
        peor = peor.max(a_puntas.fold(d, f64::min));
    };
    for p in pasos {
        p.puntas.into_iter().for_each(&mut mirar);
        if let Clase::Arco(c, r, g) = p.clase {
            mirar(mas(c, p.acimutes[0] + p.lado * (g - PI) / 2.0, r));
        }
    }
    peor
}

impl Proyecto {
    fn eje_leido(&self, l: landxml_ejes::EjeLeido, avisos: &mut Vec<String>) -> Result<slm::Eje, String> {
        if let Some(p) = l.problema {
            return Err(p);
        }
        let leido = l.eje;
        let pasos = |v: &[landxml::Tramo]| -> Result<Vec<Paso>, String> {
            v.iter().filter_map(|t| paso(t, self.origen).transpose()).collect()
        };
        let mut v = poligonal(pasos(&leido.tramos)?)?;
        let eje = armar(&mut v)?;
        let d = diferencia(&eje, &pasos(&leido.tramos)?);
        if d > OTRO {
            return Err(format!("al armarlo queda a {} m de donde dice el archivo", num(d, 2)));
        }
        if d > AVISAR {
            avisos.push(format!(
                "queda hasta a {} cm de donde dice el archivo",
                num(d * 100.0, 1)
            ));
        }
        let largo: f64 = leido.tramos.iter().map(|t| t.largo).sum();
        if (largo - eje.largo()).abs() > AVISAR.max(largo * 1e-5) {
            avisos.push(format!(
                "mide {} m, y el archivo dice {} m",
                num(eje.largo(), 2),
                num(largo, 2)
            ));
        }
        avisos.extend(l.avisos);
        let vertices = (v.iter())
            .map(|v| slm::VerticeDeEje {
                norte: self.origen[1] + v.punto[1],
                este: self.origen[0] + v.punto[0],
                radio: v.radio,
                clotoides: v.clotoides,
                peralte: None,
                sobreancho: None,
            })
            .collect();
        let pelado = leido.nombre.trim();
        let pelado = if pelado.is_empty() { "Eje" } else { pelado };
        let mut e = eje_nuevo(pelado.to_owned(), vertices);
        e.inicio = leido.inicio;
        base(&e, self.origen)?;
        let mut probar = |e: &mut slm::Eje, que: &str, poner: &dyn Fn(&mut slm::Eje)| {
            let antes = e.clone();
            poner(e);
            if let Err(m) = base(e, self.origen) {
                *e = antes;
                avisos.push(format!("no se trajo {que}. {m}"));
            }
        };
        if !leido.ecuaciones.is_empty() {
            probar(&mut e, "la numeración de las progresivas", &|e| {
                e.ecuaciones = (leido.ecuaciones.iter())
                    .map(|[_, atras, adelante]| slm::Ecuacion {
                        atras: *atras,
                        adelante: *adelante,
                    })
                    .collect();
            });
        }
        if !leido.rasante.is_empty() {
            probar(&mut e, "la rasante", &|e| {
                e.rasante = (leido.rasante.iter())
                    .map(|[s, cota, largo]| slm::VerticeDeRasante {
                        distancia: s - leido.inicio,
                        cota: *cota,
                        largo: *largo,
                    })
                    .collect();
            });
        }
        Ok(e)
    }

    /// Agrega los ejes de un LandXML que está en el mismo sistema de coordenadas que el proyecto.
    pub fn traer_ejes(&mut self, texto: &str) -> Result<Traidos, String> {
        let leidos = landxml_ejes::leer(texto)?;
        if leidos.is_empty() {
            return Err("El archivo no trae ejes.".to_owned());
        }
        let mut avisos = Vec::new();
        let (mut todos, habia) = (self.ejes.clone(), self.ejes.len());
        for l in leidos {
            let nombre = l.eje.nombre.trim().to_owned();
            let mut suyos = Vec::new();
            match self.eje_leido(l, &mut suyos) {
                Ok(mut e) => {
                    let base = e.nombre.clone();
                    let mut k = 2;
                    while todos.iter().any(|o| o.nombre == e.nombre) {
                        e.nombre = format!("{base} ({k})");
                        k += 1;
                    }
                    avisos.extend(suyos.into_iter().map(|a| format!("{}: {a}.", e.nombre)));
                    todos.push(e);
                }
                Err(m) => avisos.push(format!("{nombre}: no se pudo traer, {}.", m.trim_end_matches('.'))),
            }
        }
        let cuantos = todos.len() - habia;
        if cuantos == 0 {
            return Err(avisos.join("\n"));
        }
        self.poner_ejes(todos)?;
        for (e, t) in self.ejes.iter().zip(&self.trazados).skip(habia) {
            if t.perfil.iter().flatten().next().is_none() {
                avisos.push(format!(
                    "{}: no pasa por el terreno. Revisá que el archivo esté en el mismo sistema de coordenadas.",
                    e.nombre
                ));
            }
        }
        Ok(Traidos { cuantos, avisos })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use super::*;

    /// Lugar respecto del centro, radio y clotoides.
    type V = ([f64; 2], f64, [f64; 2]);

    const HORA: [&str; 2] = ["2026-12-24", "10:00:00"];

    /// Un proyecto con un eje por esos vértices.
    fn con(v: &[V]) -> Proyecto {
        let mut p = Proyecto::ejemplo().unwrap();
        let c = p.centro();
        let vertices = (v.iter())
            .map(|(q, radio, clotoides)| slm::VerticeDeEje {
                norte: p.origen[1] + c[1] + q[1],
                este: p.origen[0] + c[0] + q[0],
                radio: *radio,
                clotoides: *clotoides,
                peralte: None,
                sobreancho: None,
            })
            .collect();
        p.poner_ejes(vec![eje_nuevo("Acceso".to_owned(), vertices)]).unwrap();
        p
    }

    /// Lo más que se separan dos ejes en la misma progresiva.
    fn separacion(a: &Proyecto, b: &Proyecto) -> f64 {
        let (a, b) = (&a.trazados[0].eje, &b.trazados[0].eje);
        assert!((a.largo() - b.largo()).abs() < 0.01, "{} {}", a.largo(), b.largo());
        let lugar = |e: &Eje, f: f64| e.en(f * e.largo()).unwrap().punto;
        (0..=400)
            .map(|i| f64::from(i) / 400.0)
            .map(|f| {
                let [dx, dy] = resta(lugar(a, f), lugar(b, f));
                dx.hypot(dy)
            })
            .fold(0.0, f64::max)
    }

    /// Las coordenadas con tres decimales, como las escribe casi todo programa.
    fn al_milimetro(t: &str) -> String {
        let mut salida = String::new();
        for parte in t.split_inclusive(['<', '>', ' ']) {
            let (n, fin) = parte.split_at(parte.len() - 1);
            match n.parse::<f64>() {
                Ok(v) if n.contains('.') => salida += &format!("{v:.3}{fin}"),
                _ => salida += parte,
            }
        }
        salida
    }

    fn vacio() -> Proyecto {
        Proyecto::ejemplo().unwrap()
    }

    #[test]
    fn ida_y_vuelta() {
        let casos: [&[V]; 5] = [
            // Curva con clotoides distintas, y otra para el lado contrario.
            &[
                ([-70.0, -30.0], 0.0, [0.0; 2]),
                ([-20.0, 20.0], 25.0, [8.0, 12.0]),
                ([30.0, -20.0], 20.0, [6.0, 0.0]),
                ([75.0, 5.0], 0.0, [0.0; 2]),
            ],
            // Un quiebre sin curva.
            &[
                ([-70.0, -30.0], 0.0, [0.0; 2]),
                ([0.0, 10.0], 0.0, [0.0; 2]),
                ([70.0, -10.0], 0.0, [0.0; 2]),
            ],
            // Casi media vuelta.
            &[
                ([-60.0, 0.0], 0.0, [0.0; 2]),
                ([60.0, 5.0], 8.0, [0.0; 2]),
                ([-60.0, 20.0], 0.0, [0.0; 2]),
            ],
            // Dos arcos seguidos hacia el mismo lado: la tangente del medio la comparten.
            &[
                ([-60.0, 0.0], 0.0, [0.0; 2]),
                ([-20.0, 0.0], 40.0, [0.0; 2]),
                ([-20.0 + 32.0, 32.0], 20.0, [0.0; 2]),
                ([-20.0 + 32.0, 70.0], 0.0, [0.0; 2]),
            ],
            // Clotoides solas, sin arco.
            &[
                ([-60.0, 0.0], 0.0, [0.0; 2]),
                ([0.0, 0.0], 40.0, [40.0 * PI / 6.0; 2]),
                ([50.0 * 0.866_025_403_784_438_6, 25.0], 0.0, [0.0; 2]),
            ],
        ];
        for (i, caso) in casos.into_iter().enumerate() {
            let p = con(caso);
            let t = p.landxml(HORA);
            for (t, tolerancia) in [(t.clone(), 1e-6), (al_milimetro(&t), 0.01)] {
                let mut q = vacio();
                let r = q.traer_ejes(&t).unwrap();
                assert_eq!((r.cuantos, r.avisos), (1, vec![]), "caso {i}");
                assert!(separacion(&p, &q) < tolerancia, "caso {i}: {}", separacion(&p, &q));
                // Y son los mismos vértices, salvo la vuelta larga, que se parte.
                if i != 2 {
                    assert_eq!(q.ejes[0].vertices.len(), caso.len(), "caso {i}");
                }
            }
        }
    }

    #[test]
    fn progresivas_y_rasante_vuelven() {
        let mut p = con(&[
            ([-70.0, -30.0], 0.0, [0.0; 2]),
            ([0.0, 20.0], 40.0, [10.0; 2]),
            ([70.0, -10.0], 0.0, [0.0; 2]),
        ]);
        let mut e = p.ejes.clone();
        e[0].inicio = 1000.0;
        e[0].ecuaciones = [(1050.0, 2000.0), (2030.0, 2025.0)]
            .map(|(atras, adelante)| slm::Ecuacion { atras, adelante })
            .to_vec();
        e[0].rasante = [(0.0, 105.0, 0.0), (60.0, 109.0, 30.0), (150.0, 107.0, 0.0)]
            .map(|(distancia, cota, largo)| slm::VerticeDeRasante { distancia, cota, largo })
            .to_vec();
        p.poner_ejes(e).unwrap();
        let t = p.landxml(HORA);
        // También sin la lectura de atrás, que en el formato es optativa.
        let sin = t.replace("staBack=\"1050\" ", "").replace("staBack=\"2030\" ", "");
        assert_ne!(t, sin);
        for t in [t, sin] {
            let mut q = vacio();
            assert!(q.traer_ejes(&t).unwrap().avisos.is_empty());
            let (a, b) = (&p.ejes[0], &q.ejes[0]);
            assert_eq!(
                (&a.nombre, a.inicio, &a.ecuaciones),
                (&b.nombre, b.inicio, &b.ecuaciones)
            );
            for (a, b) in a.rasante.iter().zip(&b.rasante) {
                assert!((a.distancia - b.distancia).abs() < 1e-9);
                assert_eq!((a.cota, a.largo), (b.cota, b.largo));
            }
            // Traído dos veces, el segundo lleva otro nombre.
            q.traer_ejes(&t).unwrap();
            assert_eq!(q.ejes[1].nombre, "Acceso (2)");
        }
    }

    /// Escrito a mano según el esquema, no por Solum. El origen es el centro del ejemplo.
    fn archivo(p: &Proyecto, unidad: &str, k: f64, geometria: &str) -> String {
        let c = [p.origen[1] + p.centro()[1], p.origen[0] + p.centro()[0]];
        let mut s = String::new();
        for (i, parte) in geometria.split(['{', '}']).enumerate() {
            if i % 2 == 0 {
                s += parte;
            } else {
                let v: Vec<f64> = parte.split(' ').map(|n| n.parse().unwrap()).collect();
                s += &format!("{} {}", (c[0] + v[0]) / k, (c[1] + v[1]) / k);
            }
        }
        format!(
            "<?xml version=\"1.0\"?><LandXML xmlns=\"http://www.landxml.org/schema/LandXML-1.2\" version=\"1.2\">\
             <Units>{unidad}</Units>{s}</LandXML>"
        )
    }

    #[test]
    fn de_otro_programa() {
        // Recta al este, tres cuartos de vuelta a la izquierda y recta al sur, con puntos por referencia.
        let geometria = r#"<CgPoints><CgPoint name="PC">{0 20}</CgPoint></CgPoints>
            <Alignments><Alignment name="Rulo" length="0" staStart="0"><CoordGeom>
            <Line dir="90"><Start>{0 -30}</Start><End pntRef="PC"/></Line>
            <Curve rot="ccw" radius="R10"><Start pntRef="PC"/><Center>{10 20}</Center><End>{10 10}</End></Curve>
            <Line><Start>{10 10}</Start><End>{-20 10}</End></Line>
            </CoordGeom></Alignment></Alignments>"#;
        let largo = 50.0 + 10.0 * 1.5 * PI + 30.0;
        for (unidad, k) in [
            ("<Metric linearUnit=\"meter\"/>", 1.0),
            ("<Imperial linearUnit=\"foot\"/>", 0.3048),
        ] {
            let mut p = vacio();
            let g = geometria.replace("R10", &(10.0 / k).to_string());
            let t = archivo(
                &p,
                unidad,
                k,
                &g.replace("rot=\"ccw\"", &format!("rot=\"ccw\" length=\"{}\"", 15.0 * PI / k)),
            );
            let r = p.traer_ejes(&t).unwrap();
            assert_eq!((r.cuantos, r.avisos), (1, vec![]));
            let e = &p.trazados[0].eje;
            assert!((e.largo() - largo).abs() < 1e-5, "{} {largo}", e.largo());
            let c = p.centro();
            // La mitad del arco: noreste del centro.
            let m = e.en(50.0 + 7.5 * PI).unwrap().punto;
            let d = 10.0 * (0.5_f64).sqrt();
            assert!((m[0] - c[0] - 20.0 - d).abs() < 1e-5 && (m[1] - c[1] - 10.0 - d).abs() < 1e-5);
        }
    }

    #[test]
    fn lo_que_no_se_puede_traer_se_dice() {
        let p = vacio();
        let con = |tramos: &str, perfil: &str| {
            archivo(
                &p,
                "<Metric linearUnit=\"meter\"/>",
                1.0,
                &format!(
                    "<Alignments><Alignment name=\"A\" staStart=\"100\"><CoordGeom>{tramos}</CoordGeom>\
                     <Profile>{perfil}</Profile></Alignment></Alignments>"
                ),
            )
        };
        let recta = "<Line><Start>{0 -30}</Start><End>{0 30}</End></Line>";
        for (tramos, dice) in [
            ("", "geometría"),
            ("<IrregularLine/>", "IrregularLine"),
            ("<Line><Start>{0 0}</Start></Line>", "le falta End"),
            ("<Line><Start>{0 0}</Start><End pntRef=\"9\"/></Line>", "«9»"),
            (
                "<Spiral length=\"9\" radiusStart=\"INF\" radiusEnd=\"50\" rot=\"cw\" spiType=\"bloss\">\
                 <Start>{0 0}</Start><PI>{0 6}</PI><End>{0 9}</End></Spiral>",
                "bloss",
            ),
            (
                "<Line><Start>{0 -30}</Start><End>{0 0}</End></Line><Line><Start>{5 0}</Start><End>{5 30}</End></Line>",
                "no se tocan",
            ),
        ] {
            let m = vacio().traer_ejes(&con(tramos, "")).unwrap_err();
            assert!(m.contains(dice), "{m}");
        }
        assert!(vacio().traer_ejes("<LandXML></LandXML>").is_err());
        // La rasante que no sirve se deja y el eje se trae igual.
        let mala = "<ProfAlign><PVI>100 105</PVI></ProfAlign>";
        let mut q = vacio();
        let r = q.traer_ejes(&con(recta, mala)).unwrap();
        assert!(r.cuantos == 1 && r.avisos.len() == 1 && r.avisos[0].contains("no se trajo la rasante"));
        // La asimétrica se simplifica avisando, y la segunda rasante no se mezcla.
        let rara = "<ProfAlign><PVI>100 105</PVI><UnsymParaCurve lengthIn=\"10\" lengthOut=\"20\">130 106</UnsymParaCurve>\
                    <PVI>160 105</PVI></ProfAlign><ProfAlign><PVI>100 1</PVI></ProfAlign>";
        let mut q = vacio();
        let r = q.traer_ejes(&con(recta, rara)).unwrap();
        assert!(
            r.avisos.iter().any(|a| a.contains("asimétrica"))
                && r.avisos.iter().any(|a| a.contains("más de una rasante"))
        );
        let v: Vec<_> = q.ejes[0].rasante.iter().map(|v| (v.distancia, v.largo)).collect();
        assert_eq!(v, [(0.0, 0.0), (30.0, 20.0), (60.0, 0.0)]);
        // Lejos del terreno.
        let lejos = con(recta, "")
            .replace("<Start>7", "<Start>6")
            .replace("<End>7", "<End>6");
        let r = vacio()
            .traer_ejes(&lejos)
            .map(|r| r.avisos.join(" "))
            .unwrap_or_else(|m| m);
        assert!(r.contains("no pasa por el terreno"), "{r}");
        // Un archivo cortado en cualquier parte no hace caer el programa.
        let entero = con(recta, rara);
        for i in (0..entero.len()).filter(|i| entero.is_char_boundary(*i)).step_by(7) {
            let _ = vacio_barato(&entero[..i]);
        }
    }

    fn vacio_barato(t: &str) -> usize {
        landxml_ejes::leer(t).map_or(0, |v| v.len())
    }
}

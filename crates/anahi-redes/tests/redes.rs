// SPDX-License-Identifier: GPL-3.0-or-later
#![allow(clippy::unwrap_used)]
use anahi_redes::{Clase, Conducto, Falta, Lugar, Material, Red, choques, flujo};

fn plano(_: Lugar) -> Option<f64> {
    Some(100.0)
}

fn pvc(nominal: u32) -> anahi_redes::Medida {
    *Material::Pvc.medidas().iter().find(|m| m.nominal == nominal).unwrap()
}

/// Colector de tres tubos hacia el este, y un ramal que llega a la segunda cámara.
fn red() -> Red {
    let mut r = Red::nueva("Cloaca".to_owned(), Clase::Cloacal);
    r.trazar(
        &[[0.0, 0.0], [80.0, 0.0], [160.0, 0.0], [240.0, 0.0]],
        pvc(160),
        0.5,
        &plano,
    )
    .unwrap();
    r.trazar(&[[80.0, 60.0], [80.1, 0.1]], pvc(160), 0.5, &plano).unwrap();
    r
}

#[test]
fn lo_propuesto_cumple_con_la_menor_excavacion() {
    let r = red();
    assert_eq!((r.camaras.len(), r.tubos.len()), (5, 4));
    // El ramal es posterior y no movió lo que estaba.
    let nueva = |r: &Red| {
        let mut r = r.clone();
        let todos: Vec<usize> = (0..r.tubos.len()).collect();
        r.proponer(&todos, &plano).unwrap();
        r
    };
    for r in [r.clone(), nueva(&r)] {
        assert!(
            r.revisar(&plano).tramos.iter().all(|t| t.faltas.is_empty()),
            "{:?}",
            r.revisar(&plano)
        );
    }
    let v = r.revisar(&plano);
    // Tapada de 1 m al comienzo, y medio por ciento de ahí en adelante.
    assert_eq!(r.tubos[0].cotas, [98.84, 98.44]);
    assert_eq!(r.tubos[2].cotas, [98.04, 97.64]);
    assert!((v.tramos[2].tapadas.unwrap()[1] - (100.0 - 97.64 - 0.156)).abs() < 1e-9);
    // Zanja del primero: ancho 0,66 y de 1,164 a 1,564 m de hondo.
    assert!((v.tramos[0].zanja - 80.0 * 0.66 * 1.364).abs() < 1e-6);
    assert!((v.profundidades[3].unwrap() - 2.36).abs() < 1e-9);
}

#[test]
fn marca_solo_los_que_no_cumplen() {
    let mut r = red();
    // El primero sin pendiente, el segundo sale más bajo que lo que llega el ramal, el tercero es más chico.
    r.tubos[0].cotas = [98.5, 98.44];
    r.tubos[3].cotas = [99.5, 99.3];
    r.tubos[2].medida = pvc(110);
    let v = r.revisar(&plano);
    let faltas = |i: usize| v.tramos[i].faltas.clone();
    assert!(matches!(faltas(0)[..], [Falta::PocaPendiente(p)] if (p - 0.00075).abs() < 1e-9));
    assert!(faltas(1).is_empty());
    assert!(matches!(faltas(2)[..], [Falta::MasChico(_)]));
    assert!(
        matches!(faltas(3)[..], [Falta::PocaPendiente(_), Falta::PocaTapada(t), Falta::Caida(c)]
        if (t - 0.344).abs() < 1e-9 && (c - 0.86).abs() < 1e-9)
    );
    // Fuera del terreno se dice.
    let medio = |p: Lugar| (p[0] < 200.0).then_some(100.0);
    let v = r.revisar(&medio);
    assert!(v.tramos[2].faltas.contains(&Falta::SinTerreno) && !v.tramos[1].faltas.contains(&Falta::SinTerreno));
}

#[test]
fn sigue_al_terreno_que_baja_y_pasa_por_debajo_de_un_bajo() {
    let loma = |p: Lugar| Some(100.0 - p[0] * 0.03 - 2.0 * (-((p[0] - 60.0) / 15.0).powi(2)).exp());
    let mut r = Red::nueva("P".to_owned(), Clase::Pluvial);
    r.trazar(
        &[[0.0, 0.0], [100.0, 0.0], [190.0, 0.0]],
        Material::Hormigon.medidas()[1],
        0.5,
        &loma,
    )
    .unwrap();
    let v = r.revisar(&loma);
    assert!(v.tramos.iter().all(|t| t.faltas.is_empty()), "{v:?}");
    // Justo en el bajo queda la tapada mínima.
    assert!((v.tramos[0].tapadas.unwrap()[0] - 0.8).abs() < 0.02, "{v:?}");
}

#[test]
fn escurrimiento_de_tablas() {
    // Tubo de 200 mm al 1 % con n = 0,013: 32,8 l/s y 1,04 m/s a tubo lleno.
    let lleno = flujo(1000.0, 0.2, 0.01, 0.013).unwrap();
    assert!((lleno.capacidad - 32.8).abs() < 0.05 && lleno.llenado == 1.0);
    // A la mitad lleva la mitad con la misma velocidad.
    let medio = flujo(lleno.capacidad / 2.0, 0.2, 0.01, 0.013).unwrap();
    assert!((medio.llenado - 0.5).abs() < 1e-6 && (medio.velocidad - 1.044).abs() < 2e-3);
    assert!((medio.arrastre - 9810.0 * 0.05 * 0.01).abs() < 1e-6);
    assert!(flujo(1.0, 0.2, -0.01, 0.013).is_none());
    let mut r = red();
    for c in &mut r.camaras {
        c.caudal = 1.0;
    }
    // Hasta la segunda cámara llegan la primera y el ramal, más lo propio.
    assert_eq!(r.caudales().unwrap(), [1.0, 3.0, 4.0, 1.0]);
}

#[test]
fn editar_la_red() {
    let mut r = red();
    assert_eq!(r.recorrido(1), [0, 1, 2]);
    assert_eq!(r.recorrido(3), [3, 1, 2]);
    // Un ramal que llega al medio de un tubo lo parte sin cambiarle la pendiente.
    let p = r.pendiente(0);
    r.trazar(&[[40.0, -30.0], [40.0, 0.2]], pvc(110), 0.5, &plano).unwrap();
    assert_eq!((r.camaras.len(), r.tubos.len()), (7, 6));
    assert!((r.pendiente(0) - p).abs() < 1e-12 && (r.pendiente(1) - p).abs() < 1e-12);
    // Al sacar el ramal queda la cámara de paso, y al sacarla vuelve a ser un tubo.
    r.borrar_tubo(5);
    assert_eq!(r.camaras.len(), 6);
    let paso = r.camaras.iter().position(|c| c.lugar == [40.0, 0.0]).unwrap();
    r.borrar_camara(paso);
    assert_eq!(r, red());
    // Una vuelta no se acepta, y la red queda como estaba.
    let e = r.trazar(&[[240.0, 0.0], [240.0, 50.0], [0.0, 0.0]], pvc(160), 0.5, &plano);
    assert!(e.unwrap_err().contains("vuelta"));
    assert_eq!(r, red());
    r.borrar_camara(1);
    assert_eq!((r.camaras.len(), r.tubos.len()), (2, 1));
    r.invertir(0);
    assert!(r.pendiente(0) < 0.0);
}

#[test]
fn encuentra_los_cruces_y_ninguno_de_mas() {
    let c = |red: usize, tubo: usize, a: [f64; 3], b: [f64; 3]| Conducto {
        de: [red, tubo],
        puntas: [[a[0], a[1]], [b[0], b[1]]],
        cotas: [a[2], b[2]],
        radio: 0.1,
        separacion: 0.2,
        camaras: [2 * tubo, 2 * tubo + 1],
    };
    let mut v = vec![c(0, 0, [0.0, 0.0, 10.0], [100.0, 0.0, 9.0])];
    // Cruzan por debajo: a 1 m, a 0,3 m (luz de 0,1) y tocándolo.
    v.push(c(1, 0, [20.0, -10.0, 8.8], [20.0, 10.0, 8.8]));
    v.push(c(1, 1, [50.0, -10.0, 9.2], [50.0, 10.0, 9.2]));
    v.push(c(1, 2, [80.0, -10.0, 9.2], [80.0, 10.0, 9.2]));
    // Paralelo a 0,35 m, y otro que no llega a cruzar.
    v.push(c(2, 0, [30.0, 0.35, 9.7], [40.0, 0.35, 9.6]));
    v.push(c(2, 1, [60.0, 5.0, 9.4], [60.0, 2.0, 9.4]));
    let h = choques(&v);
    let con: Vec<_> = h.iter().map(|h| h.tubos[1]).collect();
    assert_eq!(con, [[1, 1], [1, 2], [2, 0]]);
    assert!((h[0].luz - 0.1).abs() < 1e-3 && (h[1].luz + 0.2).abs() < 1e-3 && (h[2].luz - 0.15).abs() < 1e-3);
    assert!((h[0].lugar[0] - 50.0).abs() < 0.01 && h[0].lugar[1].abs() < 0.01);
    // En una misma red, los que se juntan en una cámara no cuentan.
    v[1] = c(0, 1, [100.0, 0.0, 9.0], [100.0, 50.0, 8.0]);
    v[1].camaras = [1, 2];
    assert_eq!(choques(&v).len(), 3);
}

/// Un escalón y después llano: ir pegado al escalón entierra todo lo que sigue.
#[test]
fn la_propuesta_mira_toda_la_red() {
    let escalon = |p: Lugar| Some(if p[0] < 40.0 { 104.0 - p[0] * 0.01 } else { 100.0 });
    let traza = |v: &[Lugar]| {
        let mut r = Red::nueva("E".to_owned(), Clase::Cloacal);
        r.criterios.pendiente_maxima = 0.15;
        r.trazar(v, pvc(160), 0.5, &escalon).unwrap();
        let v = r.revisar(&escalon);
        let mal = |f: &Falta| matches!(f, Falta::PocaTapada(_) | Falta::Caida(_) | Falta::LlegaBajo(_));
        assert!(!v.tramos.iter().flat_map(|t| &t.faltas).any(mal), "{v:?}");
        (r, v.tramos.iter().map(|t| t.zanja).sum::<f64>())
    };
    // Ninguna otra recta excava menos: se prueban todas, al centímetro y al medio por mil.
    let (r, zanja) = traza(&[[0.0, 0.0], [90.0, 0.0]]);
    let mut otra = r.clone();
    for z in 0..500 {
        for p in 10..300 {
            let z = 98.0 + f64::from(z) / 100.0;
            otra.tubos[0].cotas = [z, z - f64::from(p) * 5e-4 * 90.0];
            let t = &otra.revisar(&escalon).tramos[0];
            assert!(
                t.tapadas.unwrap()[0] < 1.0 - 1e-3 || t.zanja > zanja - 0.7,
                "{otra:?} {t:?} {zanja}"
            );
        }
    }
    // Con 200 m llanos después, el primero se guarda de bajar de más.
    let (r, _) = traza(&[[0.0, 0.0], [60.0, 0.0], [160.0, 0.0], [260.0, 0.0]]);
    assert!(r.tubos[0].cotas[1] > 98.4, "{:?}", r.tubos);
    // Con el escalón en el segundo tubo, conviene bajar antes y no caer en la cámara.
    traza(&[[-60.0, 0.0], [-5.0, 0.0], [90.0, 0.0]]);
}

/// Los ramales llegan a una cámara que el colector dejó honda: bajan para no caer.
#[test]
fn los_ramales_bajan_hasta_la_camara() {
    let zanja = |p: Lugar| Some(if p[0] > 10.0 && p[0] < 60.0 { 98.0 } else { 100.0 });
    let mut r = Red::nueva("R".to_owned(), Clase::Cloacal);
    r.trazar(&[[0.0, 0.0], [70.0, 0.0]], pvc(160), 0.5, &zanja).unwrap();
    r.trazar(&[[0.0, 40.0], [0.0, 0.0]], pvc(160), 0.5, &zanja).unwrap();
    // Trazado después del colector, ya mira su cota.
    let caen = |r: &Red| r.revisar(&zanja).tramos.iter().any(|t| !t.faltas.is_empty());
    assert!(!caen(&r), "{:?}", r.revisar(&zanja));
    r.proponer(&[0, 1], &zanja).unwrap();
    assert!(!caen(&r), "{:?}", r.revisar(&zanja));
    // Si para eso hay que pasarse de tapada, la caída queda y se avisa.
    r.criterios.tapada_maxima = 1.3;
    r.proponer(&[1], &zanja).unwrap();
    assert!(
        matches!(r.revisar(&zanja).tramos[1].faltas[..], [Falta::Caida(_)]),
        "{:?}",
        r.revisar(&zanja)
    );
}

/// Cierre de la 5.4: cada nudo lleva la pieza que corresponde, y un ángulo que no existe se rechaza.
#[test]
fn a_presion_solo_se_arma_con_piezas_que_existen() {
    let m = |d: u32| *Material::PvcPresion.medidas().iter().find(|m| m.nominal == d).unwrap();
    let mut r = Red::nueva("Agua".to_owned(), Clase::Agua);
    let (s, c) = 45f64.to_radians().sin_cos();
    // Recto, codo de 45°, y una derivación a 90° del primer tubo.
    r.trazar(
        &[[0.0, 0.0], [100.0, 0.0], [100.0 + 50.0 * c, 50.0 * s]],
        m(110),
        0.5,
        &plano,
    )
    .unwrap();
    r.trazar(&[[40.0, 0.0], [40.0, 60.0]], m(63), 0.5, &plano).unwrap();
    let pieza = |r: &Red, n: usize| r.piezas(n).unwrap().join(" + ");
    assert_eq!(pieza(&r, 0), "Tapón PVC PN 10 110");
    assert_eq!(pieza(&r, 1), "Codo 45° PVC PN 10 110");
    assert_eq!(pieza(&r, 3), "Te PVC PN 10 110 × 63");
    assert!(r.camaras.iter().all(|c| c.nombre.starts_with('N')));
    // Con la tapada justa y el eje de todos en el mismo lugar.
    let v = r.revisar(&plano);
    assert!(
        v.tramos
            .iter()
            .all(|t| t.faltas.is_empty() && t.tapadas.unwrap()[0] < 0.84),
        "{v:?}"
    );
    // Un giro de 30° no tiene codo; una derivación a 60° no tiene te. La red queda como estaba.
    let antes = r.clone();
    let (s, c) = 30f64.to_radians().sin_cos();
    let e = r.trazar(
        &[[0.0, 100.0], [50.0, 100.0], [50.0 + 40.0 * c, 100.0 + 40.0 * s]],
        m(110),
        0.5,
        &plano,
    );
    assert!(e.unwrap_err().contains("30° y no hay codo"));
    assert!(r.trazar(&[[70.0, 0.0], [90.0, -34.6]], m(63), 0.5, &plano).is_err());
    assert_eq!(r, antes);
    // Se puede cerrar una malla, y cambiar de diámetro pide reductor.
    let mut malla = Red::nueva("M".to_owned(), Clase::Incendio);
    malla
        .trazar(
            &[[0.0, 0.0], [80.0, 0.0], [80.0, 50.0], [0.0, 50.0], [0.0, 0.0]],
            m(110),
            0.5,
            &plano,
        )
        .unwrap();
    assert_eq!(
        (malla.camaras.len(), malla.tubos.len(), malla.recorrido(2).len()),
        (4, 4, 4)
    );
    malla.poner_medida(1, m(63));
    assert_eq!(pieza(&malla, 1), "Codo 90° PVC PN 10 110 + Reductor PVC PN 10 110 × 63");
    assert!(malla.revisar(&plano).tramos.iter().all(|t| t.faltas.is_empty()));
    // Al correr un nudo, el codo deja de existir y se avisa en un solo tubo.
    malla.camaras[2].lugar = [70.0, 50.0];
    let faltas = |r: &Red| {
        r.revisar(&plano)
            .tramos
            .iter()
            .flat_map(|t| t.faltas.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(faltas(&malla).len(), 2);
    assert!(matches!(faltas(&malla)[0], Falta::SinCodo(g) if g > 70.0 && g < 110.0));
}

#[test]
fn el_trazo_se_acomoda_a_los_codos() {
    let r = red_de_agua();
    let cerca = |a: Lugar, b: Lugar| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9;
    // Viniendo hacia el este, 40° se lleva a 45°, sobre la perpendicular al nuevo rumbo.
    let q = r.enderezar(Some([0.0, 0.0]), [10.0, 0.0], [20.0, 8.4]);
    assert!((q[0] - 10.0 - q[1]).abs() < 1e-9 && q[1] > 9.0, "{q:?}");
    // Desde el medio de un tubo solo se sale a 90°.
    assert!(cerca(r.enderezar(None, [50.0, 0.0], [57.0, 30.0]), [50.0, 30.0]));
    // En un lugar suelto, para donde se quiera.
    assert!(cerca(r.enderezar(None, [50.0, 40.0], [57.0, 33.0]), [57.0, 33.0]));
    // Y termina justo sobre el tubo al que se acerca.
    assert!(cerca(
        r.hasta_un_tubo([30.0, 40.0], [30.0, 0.6], 1.0).unwrap(),
        [30.0, 0.0]
    ));
    assert!(r.hasta_un_tubo([30.0, 40.0], [30.0, 5.0], 1.0).is_none());
}

fn red_de_agua() -> Red {
    let mut r = Red::nueva("Agua".to_owned(), Clase::Agua);
    r.trazar(&[[0.0, 0.0], [100.0, 0.0]], Material::Pead.medidas()[3], 0.5, &plano)
        .unwrap();
    r
}

/// Sobre un bajo del terreno, los dos nudos bajan y la tapada se cumple en todo el largo.
#[test]
fn a_presion_sigue_al_terreno() {
    let bajo = |p: Lugar| Some(100.0 - 1.5 * (-((p[0] - 60.0) / 15.0).powi(2)).exp());
    let mut r = Red::nueva("Agua".to_owned(), Clase::Agua);
    r.criterios.tapada_maxima = 3.0;
    r.trazar(
        &[[0.0, 0.0], [100.0, 0.0], [160.0, 0.0]],
        Material::Pead.medidas()[3],
        0.5,
        &bajo,
    )
    .unwrap();
    // Uno más, desde un nudo que ya está: no mueve lo anterior.
    let antes = r.tubos.clone();
    r.trazar(&[[100.0, 0.0], [100.0, 40.0]], Material::Pead.medidas()[3], 0.5, &bajo)
        .unwrap();
    assert_eq!(r.tubos[..2], antes);
    let v = r.revisar(&bajo);
    assert!(v.tramos.iter().all(|t| t.faltas.is_empty()), "{v:?}");
}

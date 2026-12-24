// SPDX-License-Identifier: GPL-3.0-or-later
//! Lee los lados de un terreno como vienen escritos en un título o un informe pericial.

use anahi_cogo::leer as angulo;
use anahi_formato::texto::numero;

/// Un lado: acimut en grados y distancia en metros.
pub type Lado = (f64, f64);

/// Un lado por renglón; los vacíos se saltean. De cada uno que no se entiende dice cuál es y por qué.
pub fn leer(texto: &str) -> (Vec<Lado>, Vec<String>) {
    let (mut lados, mut errores) = (Vec::new(), Vec::new());
    for (i, r) in texto.lines().enumerate().filter(|(_, r)| !r.trim().is_empty()) {
        match lado(r) {
            Ok(l) => lados.push(l),
            Err(e) => errores.push(format!("Renglón {}: {e}", i + 1)),
        }
    }
    (lados, errores)
}

/// Mayúsculas, y cada palabra que sirve en una letra o un signo.
fn simple(s: &str) -> String {
    let mut salida = String::with_capacity(s.len());
    let mut palabra = String::new();
    for c in s.to_uppercase().chars().chain([' ']) {
        if c.is_alphabetic() && c != 'º' {
            palabra.push(c);
            continue;
        }
        if !palabra.is_empty() {
            salida += match palabra.as_str() {
                "NORTE" => "N",
                "SUR" => "S",
                "ESTE" => "E",
                "OESTE" => "O",
                "GRADOS" | "GRADO" => "°",
                "MINUTOS" | "MINUTO" => "'",
                "SEGUNDOS" | "SEGUNDO" => "\"",
                otra => otra,
            };
            palabra.clear();
        }
        salida.push(match c {
            'º' => '°',
            '′' | '’' | '´' => '\'',
            '″' | '”' | '“' => '"',
            c => c,
        });
    }
    // Hay quien escribe los segundos con dos apóstrofos.
    salida.replace("''", "\"")
}

fn lado(renglon: &str) -> Result<Lado, String> {
    let s = simple(renglon);
    let (acimut, resto) = rumbo(&s).or_else(|| acimut(&s)).ok_or("no encuentro el rumbo")?;
    let acimut = acimut.ok_or("el ángulo no se entiende")?;
    // Lo que hay hasta la próxima palabra tiene que ser un solo número: si no, se podría tomar otro.
    let desde = resto
        .find(|c: char| c.is_ascii_digit())
        .ok_or("no encuentro la distancia")?;
    let hasta = resto[desde..]
        .find(char::is_alphabetic)
        .map_or(resto.len(), |k| desde + k);
    let numeros: Vec<&str> = resto[desde..hasta]
        .split(|c: char| !(c.is_ascii_digit() || ".,".contains(c)))
        .map(|n| n.trim_matches([',', '.']))
        .filter(|n| !n.is_empty())
        .collect();
    let [n] = numeros[..] else {
        return Err("hay más de un número donde va la distancia".to_owned());
    };
    Ok((acimut, distancia(n)?))
}

fn distancia(n: &str) -> Result<f64, String> {
    let con_punto = || numero(n, false).filter(|_| n.split_once('.').is_none_or(|(_, f)| f.len() != 3));
    numero(n, true)
        .or_else(con_punto)
        .filter(|d| *d > 0.0)
        .ok_or_else(|| match n.split_once('.') {
            Some((e, f)) if f.len() == 3 => {
                format!("«{n}» puede ser {e}{f} o {e},{f}: escribilo de una de esas formas")
            }
            _ => format!("la distancia «{n}» no se entiende"),
        })
}

/// Rumbo de cuadrante, `N 45 30 E` o `NE 45 30`, y lo que sigue.
fn rumbo(s: &str) -> Option<(Option<f64>, &str)> {
    let letra = |i: usize| s[i..].chars().next();
    let sola = |i: usize| !s[..i].chars().next_back().is_some_and(char::is_alphanumeric);
    for (i, ns) in s.char_indices().filter(|(i, c)| "NS".contains(*c) && sola(*i)) {
        let sigue = &s[i + 1..];
        let angulo_en = i + 1 + sigue.find(|c: char| c.is_alphanumeric())?;
        match letra(angulo_en)? {
            c if c.is_ascii_digit() => {
                let fin = angulo_en + s[angulo_en..].find(char::is_alphabetic)?;
                let eo = letra(fin).filter(|c| "EOW".contains(*c))?;
                let resto = &s[fin + 1..];
                if resto.starts_with(char::is_alphabetic) {
                    return None;
                }
                let medio = s[angulo_en..fin].trim_end_matches([' ', '-', ',', '.']);
                return Some((angulo(&format!("{ns} {medio} {eo}")), resto));
            }
            eo if "EOW".contains(eo) && !s[angulo_en + 1..].starts_with(char::is_alphabetic) => {
                let (g, resto) = separar(&s[angulo_en + 1..])?;
                return Some((angulo(&format!("{ns} {g} {eo}")), resto));
            }
            _ => {}
        }
    }
    None
}

/// Acimut desde el norte, y lo que sigue.
fn acimut(s: &str) -> Option<(Option<f64>, &str)> {
    let (g, resto) = separar(s)?;
    Some((angulo(g).filter(|a| (0.0..=360.0).contains(a)), resto))
}

/// Un ángulo sin letras y lo que viene después de él.
fn separar(s: &str) -> Option<(&str, &str)> {
    let digito = |c: char| c.is_ascii_digit() || ".,".contains(c);
    if let Some(i) = s.find('°') {
        // Con sus signos, el ángulo va desde el número antes de «°» hasta el último signo.
        let desde = s[..i]
            .trim_end()
            .rfind(|c| !digito(c))
            .map_or(0, |k| k + s[k..].chars().next().map_or(1, char::len_utf8));
        let hasta = s[i..].find(char::is_alphabetic).map_or(s.len(), |k| i + k);
        let fin = s[..hasta].rfind(['°', '\'', '"'])?;
        let largo = s[fin..].chars().next().map_or(1, char::len_utf8);
        return Some((&s[desde..fin + largo], &s[fin + largo..]));
    }
    // Sin signos, lo que está antes de dos puntos es el nombre del lado y el último número es la distancia.
    let s = s.split_once(':').map_or(s, |(_, r)| r);
    let desde = s.find(|c: char| c.is_ascii_digit())?;
    let hasta = s[desde..].find(char::is_alphabetic).map_or(s.len(), |k| desde + k);
    let cuerpo = s[desde..hasta].trim_end_matches([' ', ',', '.', ';', '-', '\t']);
    let corte = cuerpo.rfind(char::is_whitespace)?;
    Some((
        cuerpo[..corte].trim_end_matches([' ', ',', ';', '-', '\t']),
        &s[desde + corte..],
    ))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn como_vienen_escritos() {
        for s in [
            "N 45°30'36\" E 35,20",
            "N 45° 30′ 36″ E, 35,20 m",
            "Línea 1-2: N 45°30'36'' E; 35.20 mts, linda con el lote 4",
            "Lado 1-2 n-45-30-36-e con 35,20 m.",
            "Norte 45 grados 30 minutos 36 segundos Este, mide 35,20 metros",
            "NE 45°30'36\" 35,20 m",
            "N-E 45º30'36\" - 35,20",
            "N 45,51 E\t35,2",
            "45°30'36\" 35,20",
            "1-2: 45 30 36 35,20 m linda con calle 12",
            "Lado 3 45°30'36\" 35,20",
            "Az. 45,51° dist. 35,20",
            "45-30-36 35.2",
        ] {
            match lado(s) {
                Ok((a, d)) => assert!((a - 45.51).abs() < 1e-9 && (d - 35.2).abs() < 1e-9, "{s}: {a} {d}"),
                Err(e) => panic!("{s}: {e}"),
            }
        }
        assert_eq!(lado("S 10 W 1.250,5 m"), Ok((190.0, 1250.5)));
        assert_eq!(lado("Sur 80° Oeste 12"), Ok((260.0, 12.0)));
    }

    /// Ante la duda se pregunta: un lado mal leído pasa desapercibido.
    #[test]
    fn lo_dudoso_no_se_adivina() {
        for s in [
            "N 45 E 1.250 m",
            "45°30 36 35,20",
            "N 45 E 35,20 36,10",
            "N 95 E 10",
            "N 45 E",
            "35,20",
            "linda con Pérez",
            "N 45 E 0",
            "400 10",
            "Lote 5 N",
            "° ' \"",
            "é°",
        ] {
            assert!(lado(s).is_err(), "{s}: {:?}", lado(s));
        }
        let (l, e) = leer("N 0 E 10\n\nnada\nN 90 E 10");
        assert_eq!((l.len(), e.len()), (2, 1));
        assert!(e[0].starts_with("Renglón 3"));
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later
//! Íconos en SVG, con el trazo en blanco para teñirlos con el color del tema.

use eframe::egui::{self, Color32, Image, Rect, Ui, vec2};

use crate::iconos_nervi::NERVI;

/// Íconos propios de Solum, sobre la misma grilla de 24 y el mismo trazo que Nervi.
const SOLUM: &[(&str, f32, &str)] = &[
    (
        "seccion",
        24.0,
        r##"<path d="M3 20h18M3 15l5-6 4 3 4-7 5 4"/><path d="M8 13v3M12 15v1M16 9v7" />"##,
    ),
    (
        "ojo",
        24.0,
        r##"<path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z"/><circle cx="12" cy="12" r="2.8"/>"##,
    ),
    (
        "ojo_cerrado",
        24.0,
        r##"<path d="M2.5 10.5c2.5 3.3 5.7 5 9.5 5s7-1.7 9.5-5"/><path d="M5 13.2L3.5 15.5M12 15.5v3M19 13.2l1.5 2.3"/>"##,
    ),
    (
        "mapa",
        24.0,
        r##"<path d="M4 4h16v16H4z"/><path d="M4 14L14 4M4 20L20 4M10 20L20 10"/>"##,
    ),
    (
        "contraste",
        24.0,
        r##"<circle cx="12" cy="12" r="8.5"/><path d="M12 3.5a8.5 8.5 0 0 1 0 17z" fill="currentColor"/>"##,
    ),
    (
        "puntos",
        24.0,
        r##"<circle cx="12" cy="12" r="4"/><path d="M12 3v5M12 16v5M3 12h5M16 12h5"/>"##,
    ),
    (
        "tin",
        24.0,
        r##"<path d="M12 3L21 9.5 17.5 20h-11L3 9.5z"/><path d="M12 3v9M21 9.5L12 12M17.5 20L12 12M6.5 20L12 12M3 9.5L12 12"/>"##,
    ),
    (
        "curvas",
        24.0,
        r##"<path d="M3 7c4-4 6 2 10 0s5-3 8-1"/><path d="M3 13c4-4 6 2 10 0s5-3 8-1"/><path d="M3 19c4-4 6 2 10 0s5-3 8-1"/>"##,
    ),
    (
        "breakline",
        24.0,
        r##"<path d="M4 18l5-8 5 4 6-9"/><circle cx="4" cy="18" r="1.6"/><circle cx="9" cy="10" r="1.6"/><circle cx="14" cy="14" r="1.6"/><circle cx="20" cy="5" r="1.6"/>"##,
    ),
    (
        "eje",
        24.0,
        r##"<path d="M4 21C4 12 20 13 20 3" stroke-dasharray="4 2.2"/><path d="M2.5 14.5l4.5 1.8M10 9.5l3.2 4.2M17 5.5l5 1.4"/>"##,
    ),
    (
        "contorno",
        24.0,
        r##"<path d="M5 7l9-3 6 7-3 8-11 1z"/><circle cx="5" cy="7" r="1.6"/><circle cx="14" cy="4" r="1.6"/><circle cx="20" cy="11" r="1.6"/><circle cx="17" cy="19" r="1.6"/><circle cx="6" cy="20" r="1.6"/>"##,
    ),
    (
        "hueco",
        24.0,
        r##"<path d="M3 3h18v18H3z"/><path d="M8 8h8v8H8z" fill="currentColor"/>"##,
    ),
    (
        "exportar",
        24.0,
        r##"<path d="M12 4v11M7.5 10.5L12 15l4.5-4.5"/><path d="M4 16v4h16v-4"/>"##,
    ),
    (
        "historial",
        24.0,
        r##"<path d="M4 12a8 8 0 1 0 2.5-5.8L4 8.5M4 4v4.5h4.5"/><path d="M12 7.5V12l3 2"/>"##,
    ),
    (
        "lotes",
        24.0,
        r##"<path d="M3 5h18v14H3z"/><path d="M3 12h18M9 5v14M15 5v14"/>"##,
    ),
    (
        "redes",
        24.0,
        r##"<circle cx="5" cy="6" r="2.4"/><circle cx="19" cy="18" r="2.4"/><circle cx="7" cy="18" r="2.4"/><path d="M6.8 7.6l10.4 8.8M9.4 18h7.2"/><path d="M13.4 10.4l.4 3.3-3.3.2"/>"##,
    ),
    ("plataforma", 24.0, r##"<path d="M7 8h10l4 9H3z"/>"##),
    (
        "talud",
        24.0,
        r##"<path d="M3 6h7l8 12h3"/><path d="M12.6 10H18M15.4 14H18"/>"##,
    ),
];

const LOGO: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 708 900"><g fill="#C25934"><path d="M352 30L674 213 558 277 352 163 147 277 31 213z"/><path d="M352 279L674 464 558 527 410 448 328 492 147 391z"/><path d="M138 500L352 614 440 565 558 628 352 745 31 566z"/></g><g fill="#8E4029"><path d="M31 213L147 277V391L330 492 352 614 31 438z"/><path d="M352 163L558 277V393L352 279z"/><path d="M410 448L558 527V628L440 565z"/><path d="M31 566L352 745V867L31 687z"/></g><g fill="#3B2820"><path d="M147 277L352 163V279L147 391z"/><path d="M558 277L674 213V332L558 393z"/><path d="M328 492L410 448 440 565 352 614z"/><path d="M558 527L674 464V687L352 867V745L558 628z"/></g></svg>"##;

pub fn instalar(ctx: &egui::Context) {
    egui_extras::install_image_loaders(ctx);
    for (clave, r, cuerpo) in NERVI.iter().chain(SOLUM) {
        let trazo = 1.7 * r / 24.0;
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {r} {r}" fill="none" stroke="#fff" stroke-width="{trazo}" stroke-linecap="round" stroke-linejoin="round">{}</svg>"##,
            cuerpo.replace("currentColor", "#fff")
        );
        ctx.include_bytes(format!("bytes://{clave}.svg"), svg.into_bytes());
    }
    ctx.include_bytes("bytes://logo.svg", LOGO.as_bytes());
}

pub fn pintar(ui: &Ui, clave: &str, rect: Rect, color: Color32) {
    Image::from_uri(format!("bytes://{clave}.svg"))
        .tint(color)
        .fit_to_exact_size(rect.size())
        .paint_at(ui, rect);
}

pub fn logo(ui: &Ui, centro: egui::Pos2, alto: f32) {
    let r = Rect::from_center_size(centro, vec2(alto * 708.0 / 900.0, alto));
    Image::from_uri("bytes://logo.svg")
        .fit_to_exact_size(r.size())
        .paint_at(ui, r);
}

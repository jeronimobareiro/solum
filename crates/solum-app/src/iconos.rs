// SPDX-License-Identifier: GPL-3.0-or-later
//! Íconos en SVG, con el trazo en blanco para teñirlos con el color del tema.

use eframe::egui::{self, Color32, Image, Rect, Ui, vec2};

use crate::iconos_nervi::NERVI;

/// Íconos propios de Solum, sobre la misma grilla de 24 y el mismo trazo que Nervi.
const SOLUM: &[(&str, f32, &str)] = &[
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
        "contorno",
        24.0,
        r##"<path d="M5 6l9-2 6 6-2 9-11 1-4-7z" stroke-dasharray="3 2.6"/>"##,
    ),
    ("plataforma", 24.0, r##"<path d="M7 8h10l4 9H3z"/>"##),
    (
        "talud",
        24.0,
        r##"<path d="M3 6h7l8 12h3"/><path d="M12.6 10H18M15.4 14H18"/>"##,
    ),
    (
        "volumen",
        24.0,
        r##"<path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z"/><path d="M4 7.5l8 4.5 8-4.5M12 12v9"/>"##,
    ),
    (
        "medida",
        24.0,
        r##"<path d="M4 20L20 4M4 20v-5M4 20h5M20 4v5M20 4h-5"/>"##,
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

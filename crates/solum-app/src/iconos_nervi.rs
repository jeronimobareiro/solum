// SPDX-License-Identifier: GPL-3.0-or-later
//! Íconos tomados del catálogo de Nervi (GPL-3.0-or-later). Solo los que Solum usa.

pub const NERVI: &[(&str, f32, &str)] = &[
    (
        "ayuda",
        24.0,
        r##"<circle cx="12" cy="12" r="9"/><path d="M9.5 9.2a2.6 2.6 0 1 1 3.6 2.4c-.7.3-1.1.9-1.1 1.6"/><path d="M12 17h.01"/>"##,
    ),
    (
        "abrir",
        24.0,
        r##"<path d="M3 19V6a1 1 0 0 1 1-1h5l2 2h7a1 1 0 0 1 1 1v3"/><path d="M3 19l3-8h15.5l-3 8z"/>"##,
    ),
    (
        "guardar",
        24.0,
        r##"<path d="M5 3h11l4 4v12a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V4a1 1 0 0 1 1-1z"/><path d="M8 3v5h7V3"/><path d="M7.5 21v-6.5h9V21"/>"##,
    ),
    (
        "deshacer",
        24.0,
        r##"<path d="M9 14L4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 0 11H11"/>"##,
    ),
    (
        "rehacer",
        24.0,
        r##"<path d="M15 14l5-5-5-5"/><path d="M20 9H9.5a5.5 5.5 0 0 0 0 11H13"/>"##,
    ),
    ("cerrar", 24.0, r##"<path d="M6 6l12 12M18 6L6 18"/>"##),
    ("minimizar", 24.0, r##"<path d="M6 12h12"/>"##),
    (
        "maximizar",
        24.0,
        r##"<rect x="6" y="6" width="12" height="12" rx="1.5"/>"##,
    ),
    (
        "seleccionar",
        24.0,
        r##"<path d="M5.5 3.5l13 7-5.8 1.6-2.2 5.9z"/><path d="M12.8 12.2l5.2 6.3"/>"##,
    ),
    (
        "acercar",
        24.0,
        r##"<circle cx="10.5" cy="10.5" r="6.5"/><path d="M15.2 15.2L20.5 20.5"/><path d="M10.5 8v5M8 10.5h5"/>"##,
    ),
    (
        "alejar",
        24.0,
        r##"<circle cx="10.5" cy="10.5" r="6.5"/><path d="M15.2 15.2L20.5 20.5"/><path d="M8 10.5h5"/>"##,
    ),
    (
        "encuadrar",
        24.0,
        r##"<path d="M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5"/><rect x="8.5" y="8.5" width="7" height="7" rx="0.6"/>"##,
    ),
    (
        "vista_3d",
        24.0,
        r##"<path d="M4 8.5h11v11.5H4z"/><path d="M4 8.5L8.5 4H20v11.5L15 20M15 8.5L20 4"/>"##,
    ),
    (
        "vista_planta",
        24.0,
        r##"<rect x="3.5" y="3.5" width="17" height="17" rx="1"/><path d="M6.5 6.5h2.5v2.5H6.5zM15 6.5h2.5v2.5H15zM6.5 15h2.5v2.5H6.5zM15 15h2.5v2.5H15z"/>"##,
    ),
];

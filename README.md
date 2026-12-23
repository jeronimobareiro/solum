# Solum

Topografía, superficies y movimiento de tierras. Software libre, GPL-3.0-or-later.

**Estado: Fase 0.** Esto es una prueba de interfaz en egui, no la aplicación. El terreno es generado y los volúmenes se calculan por grilla.

```
cargo run --release -p solum-app
cargo test
```

- `crates/anahi-formato`: lectura de puntos en CSV, TXT y LandXML, y proyectos `.slm` ([formato](docs/formato-slm.md)).
- `crates/anahi-geom`: geometría mínima de Anahi, el núcleo de Solum.
- `crates/solum-app`: la ventana.

La letra Inter (`crates/solum-app/recursos/`) tiene licencia SIL OFL 1.1; ver `OFL.txt` en esa carpeta. Los íconos generales vienen de Nervi (GPL-3.0-or-later).

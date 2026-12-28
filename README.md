# Solum

Topografía, superficies y movimiento de tierras. Software libre, GPL-3.0-or-later.

**Estado: en desarrollo.** Ya importa puntos, arma y corrige el terreno, calcula una plataforma y guarda el proyecto. Todavía no reemplaza a un programa de obra.

```
cargo run --release -p solum-app
cargo test
```

El instalador de Windows se arma desde Linux con `instalador/windows/armar.sh CARPETA`. En `ejemplos/` hay proyectos y archivos de datos generados, no de una obra real.

- `crates/anahi-formato`: lectura de puntos en CSV, TXT y LandXML, y de ejes en LandXML, y proyectos `.slm` ([formato](docs/formato-slm.md)).
- `crates/anahi-geom`: geometría de Anahi, el núcleo de Solum.
- `crates/anahi-codigos`, `anahi-cogo`: líneas por código de campo y cálculos con coordenadas.
- `crates/anahi-dxf`, `anahi-nube`, `anahi-grilla`, `anahi-crudos`: dibujos DXF, nubes LAS, LAZ y E57, grillas GeoTIFF y ASCII, modelos de geoide, y mediciones de estación total.
- `crates/anahi-parcelas`: lotes que comparten sus linderos.
- `crates/anahi-redes`: redes cloacales y pluviales por gravedad, y de agua potable e incendio a presión.
- `crates/anahi-gis`: capas SHP, GeoJSON y KML, de ida y de vuelta.
- `crates/anahi-ifc`: modelos IFC4 para programas BIM.
- `crates/anahi-coord`: coordenadas UTM y factor de cuadrícula.
- `crates/anahi-memoria`: la memoria de cálculo y las láminas en PDF.
- `crates/anahi-proyecto`: un proyecto abierto, con sus resultados y su historial.
- `crates/solum-app`: la ventana.
- `crates/solum-consola`: el programa `solum`, que da los mismos resultados sin abrir la ventana.

La letra Inter (`crates/solum-app/recursos/`) tiene licencia SIL OFL 1.1; ver `OFL.txt` en esa carpeta. Los íconos generales vienen de Nervi (GPL-3.0-or-later).

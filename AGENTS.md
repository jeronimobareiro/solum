# Instrucciones para agentes

Solum: topografía, superficies y movimiento de tierras. Todo en Rust. El núcleo se llama **Anahi** (`crates/anahi-*`); la aplicación, `crates/solum-*`.

## Reglas

- **Sala limpia.** Nada copiado de programas comerciales: ni código, ni íconos, ni textos de manuales. Los formatos se implementan desde su especificación pública y se citan en el código. Si algo no está publicado, se dice y no se inventa.
- Licencia GPL-3.0-or-later. Cada archivo empieza con `// SPDX-License-Identifier: GPL-3.0-or-later`. Toda dependencia nueva tiene que ser compatible.
- Los crates `anahi-*` no dependen de egui, wgpu ni `solum-*`, no muestran nada en pantalla y no tienen `unsafe`.
- Fuera de las pruebas no hay `unwrap`, `expect` ni `panic`. Un archivo dañado da un error en castellano que dice qué falta y en qué línea; nunca se saltea un dato sin avisar.
- Nombres, comentarios, textos y commits en castellano. Los comentarios explican por qué, no qué.
- Cada feature cierra con la prueba que dice el plan, contra un valor calculado a mano o con otro método.

## Datos

- Coordenadas en `f64`, en metros. En los archivos, `norte`, `este`, `cota` absolutas. En `anahi-geom`, `x = este`, `y = norte`, `z = cota`, restado el origen local del proyecto (múltiplo de 1.000 m).
- Taludes en horizontal por vertical: 1,5 es 1,5:1. Pendientes como tangente: 0,05 es 5 %.
- Los puntos que entran de cualquier equipo salen como `anahi_formato::Lectura` (`PuntoLeido` más errores con su línea).

## Crates

| Crate | Qué hace |
|---|---|
| `anahi-geom` | TIN, breaklines, contornos, curvas, plataformas y volúmenes |
| `anahi-formato` | CSV, TXT, LandXML y el proyecto `.slm` ([formato](docs/formato-slm.md)) |
| `anahi-dxf` | Leer y escribir DXF |
| `anahi-grilla` | Grillas de alturas, GeoTIFF y ASCII de Esri, y modelos de geoide |
| `anahi-gis` | Capas SHP, GeoJSON y KML, con su tabla y su sistema de coordenadas |
| `anahi-ifc` | Escribir modelos IFC4 para programas BIM |
| `anahi-nube` | Nubes LAS, LAZ y E57, por bloques, y su aligerado |
| `anahi-crudos` | Mediciones de estación total GSI, SDR y JobXML, y su cálculo |
| `anahi-codigos` | Líneas a partir de los códigos de campo |
| `anahi-cogo` | Distancias, rumbos, intersecciones y cotas entre puntos |
| `anahi-eje` | Ejes de camino: planta, progresivas, rasante, volumen por secciones y sección tipo |
| `anahi-redes` | Redes por gravedad (tubos, cámaras, cotas propuestas e hidráulica) y a presión (codos, tes y accesorios de catálogo), con los choques entre todas |
| `anahi-coord` | UTM en WGS 84 y SIRGAS 2000, conversión y factor de cuadrícula |
| `anahi-memoria` | Los PDF de la memoria y de las láminas |
| `anahi-proyecto` | Un proyecto abierto: junta lo anterior, recalcula y lleva el historial |
| `solum-app` | La ventana |
| `solum-consola` | El mismo cálculo sin ventana: `solum obra.slm --json` |

Un formato o cálculo que no necesita los existentes va en un crate nuevo: `crates/*` ya está en el workspace, así que no hay que tocar ningún archivo compartido salvo `Cargo.lock`. Recibe y devuelve tipos simples propios (vectores de coordenadas y textos), no los de la ventana. Conectarlo a `solum-app` es un cambio aparte.

## Antes de subir

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Grillas de 70 × 50 generadas con rasterio 1.5.2 (GDAL) a partir de una fórmula; no son de ningún lugar real.

- `f32-lzw3.tif`: `f32`, LZW con predictor 3, WGS 84 / UTM 21S.
- `f64-tiles.tif`: `f64`, Deflate en cuadros de 32, SIRGAS 2000 / UTM 21S.
- `i16-geo.tif`: `i16`, latitud y longitud WGS 84.
- `punto-be.tif`: big-endian y con el amarre en el centro del píxel.
- `foto.tif`: tres bandas, para comprobar que se rechaza.

Modelos de geoide:

- `egm96.gtx`: recorte de EGM96 (NGA, dominio público) escrito en GTX con GDAL.
- `ejemplo.isg`: inventado, escrito a mano con la norma ISG 2.0.

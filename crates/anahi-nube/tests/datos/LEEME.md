# Archivos de prueba

| Archivo | Origen |
|---|---|
| `autzen.las`, `autzen.laz` | Recorte de una nube aérea real, en pies, con los mismos 106 puntos. Vienen de las pruebas de [las-rs](https://github.com/gadomski/las-rs), licencia MIT |
| `ladera.laz` | Plano inventado de 3.000 puntos, escrito con LASzip (C++) desde laspy |
| `escaneos.e57` | El mismo plano y un escaneo esférico girado, escritos con libE57Format (C++) desde pye57 |

Los dos inventados se escribieron con otra biblioteca que la que usa Solum para leer, así la prueba no se compara consigo misma.

`ladera.laz`: el punto `i` tiene columna `i % 60` y fila `i / 60`, cada 0,5 m desde este 435000,25 y norte 7240000,5. La cota es `100 + 0,05·x − 0,03·y`. Uno de cada diez es vegetación alta (5) y el resto suelo (2). El punto 7 está marcado como retirado.

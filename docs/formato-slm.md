# Formato de proyecto `.slm`, versión 1

Un `.slm` es un ZIP. Se puede abrir con cualquier descompresor y leer sin Solum. Los JSON van en UTF-8; las longitudes, en metros.

Guarda lo que la persona aportó o decidió. Los triángulos, las curvas y los volúmenes **no** se guardan: se recalculan al abrir.

| Miembro | Contenido |
|---|---|
| `mimetype` | `application/x-solum-proyecto`. Va primero y sin comprimir. |
| `solum.json` | Manifiesto: `formato` (`solum.proyecto`), `schema_version`, `generador` y `modulos`. |
| `proyecto.json` | Sistema de coordenadas, unidad, datos de la carátula, y papel, escalas y tablas (cuáles van, no lo que dicen) de las láminas. |
| `fuentes.json` | Archivo importado: nombre, SHA-256, cómo se leyó y descripción del bloque de puntos. |
| `fuentes/<sha256>/original` | El archivo importado, byte por byte. Un SHP va en un ZIP con los archivos que lo acompañan. De una nube de puntos o una grilla va una ficha en JSON, porque el archivo puede pesar gigabytes. |
| `fuentes/<sha256>/puntos.bin` | Puntos leídos: todos los nortes, todos los estes y todas las cotas, en `f64` little-endian. |
| `fuentes/<sha256>/fichas.json` | Línea del archivo, nombre y código de cada punto. |
| `fuentes/<sha256>/caras.json` | Solo si el archivo traía una superficie hecha: sus triángulos, por el lugar de cada punto. Con esto `fuentes` pasa a la versión 2. |
| `terreno.json` | Puntos excluidos, breaklines, contornos, huecos y datos de la superficie. |
| `ejes.json` | Opcional. Ejes de camino: vértices con su radio y sus clotoides, progresiva inicial y ecuaciones, rasante, bordes con ensanches, medidas de las secciones, sección tipo con sus capas y sus taludes (que pueden ser otros hasta una altura, llevar banquetas, y tener un muro donde pasarían de un `limite` en metros desde el eje, con la inclinación de su `cara`; con `al_natural`, los taludes llegan al terreno natural aunque haya una plataforma), `guias` (norte y este de la línea que sigue el borde de la calzada de cada lado; es una copia, no cambia si se mueve la línea dibujada), peralte (qué tabla lo da, con qué pendiente gira el borde y cuánto se da en la recta si no hay clotoide; un vértice puede traer el suyo), sobreancho (velocidad con la que se entra a la tabla y en cuánto se gana; un vértice puede traer el suyo), acarreo (línea de compensación del diagrama de masas y distancia libre), y velocidad de diseño con los límites que se controlan. Lo que va a lo largo del eje se guarda por distancia desde el comienzo, no por progresiva. |
| `lotes.json` | Opcional. `vertices`, en norte y este, y `lotes`: el nombre de cada uno y sus vértices por su lugar en esa lista, en sentido contrario al reloj. Dos vecinos usan los mismos vértices. |
| `redes.json` | Opcional. Cada red trae `nombre`, `clase` (`cloacal`, `pluvial`, `agua` o `incendio`), `criterios` (los límites que se controlan, con las pendientes en tanto por uno), `camaras` y `tubos`. Una cámara lleva `lugar` en norte y este, el `caudal` que entra ahí en litros por segundo y, si no va al ras del terreno terminado, la cota de su `tapa`. Un tubo va de la cámara `desde` a la `hasta`, por su lugar en la lista y en el sentido del agua, con su `medida` y las `cotas` del fondo por adentro en cada punta. En las redes a presión (`agua` e `incendio`), que llevan el módulo a la versión 2, los tubos se juntan por el eje, su sentido no dice nada, y un nudo puede llevar un `accesorio`: `valvula`, `hidrante` o `conexion`. El `juego` es lo que cada unión admite desviarse, en grados. |
| `comparacion.json` y `comparacion/<sha256>/` | Opcional. Otro levantamiento de la misma obra, con los mismos tres miembros que una fuente. |
| `explanacion.json` | Plataformas y factores de volumen. Versión 2, o 3 si usa caída, franjas o banquetas. |

## Reglas

- Las coordenadas son las del sistema del proyecto, siempre en el orden norte, este, cota.
- Los taludes son horizontal:vertical.
- Cada línea de `terreno.json` tiene una `clase`: `breakline`, `contorno` o `hueco`. Los contornos y los huecos son polígonos que se cierran solos; su cota no se usa y va en 0.
- Una línea puede traer `detalle`, y entonces `terreno` pasa a la versión 3. Su `tipo` es `proximidad` (pasa por los puntos medidos más cercanos), `muro` (con `alto` en metros e `izquierda`, que dice de qué lado está lo alto), `sobre_terreno` (no cambia la superficie) o `solo_vista` (un contorno o hueco que solo limita el dibujo). Sin `detalle` es una línea común.
- Una fuente leída de una medición de estación trae `correcciones`: las alturas que se cambiaron a mano.
- Una fuente leída de DXF, de una medición de estación o de una nube, o convertida desde otro sistema de coordenadas (`sistema_original`), lleva `fuentes` a la versión 3. Una leída de una grilla de alturas la lleva a la 4, y una de SHP, GeoJSON o KML, a la 5.
- Una breakline puede traer `puntos`: para cada vértice, su lugar en la fuente o `null`. Si ese punto se excluye, la línea lo saltea.
- Cada plataforma es un polígono: `vertices` trae norte y este de cada esquina y se cierra solo. `factores` trae `esponjamiento` (volumen suelto de cada m³ cortado) y `compactacion` (corte que pide cada m³ de relleno); los dos multiplican.
- Una plataforma puede traer `caida`, con `pendiente` tangente y `acimut` en grados hacia donde baja; `cota` es entonces la del centro del área, y las franjas y los taludes siguen esa inclinación. O `desniveles`, con lo que cada vértice está por encima de `cota`, en el mismo orden que `vertices`: adentro la superficie va por triángulos y afuera cada talud sale a escuadra de su lado. También `franjas`, la obra que la rodea de adentro hacia afuera: `hasta_cota` (`cota` y `talud`), `desnivel` (`sube`, negativo si baja, y `talud`) o `ancho` (`ancho` y `pendiente` tangente). También `banqueta_corte` y `banqueta_relleno`, con `cada` (metros de altura entre una y otra) y `ancho`.
- La versión 1 de `explanacion` guardaba rectángulos con `norte` y `este` del centro, `largo` (hacia el este) y `ancho`. Se sigue leyendo.
- Las clases de línea que no se conocen impiden abrir.
- `terreno.json` puede traer `edicion`, y entonces `terreno` pasa a la versión 2: `agregados` (puntos nuevos), `cotas` (lugar y cota corregida), `desplazamiento` (lo que subió cada punto de la fuente sin cota corregida), `lados` (norte y este de las puntas de cada lado de triángulo elegido a mano), `simplificados` y `error_simplificado`. Los puntos agregados se cuentan después de los de la fuente. Desde la versión 3 puede traer `geoide`: `modelo`, `sha256` del archivo del modelo y `ondulaciones`, lo que se le restó a la cota de cada punto de la fuente.
- Los puntos excluidos se nombran por su lugar en la fuente. La fuente no cambia nunca.
- Cada módulo del manifiesto declara `version`, `miembros` y `requerido`. Un módulo desconocido y no requerido se conserva al guardar. Uno requerido, o de una versión más nueva, impide abrir.
- Una `schema_version` más nueva impide abrir.
- Las huellas SHA-256 se controlan al abrir. Si algo no coincide, el proyecto no se abre.
- Se guarda en un archivo temporal que después reemplaza al anterior. Un corte de luz no deja un proyecto a medias.

## Límites de esta versión

Una sola fuente. Los pasos para deshacer no se guardan.

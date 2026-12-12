# BibleProyector 2.0 (Rust)

Software gratuito y de código abierto para proyectar textos bíblicos en la iglesia: pantalla de control para el operador y una ventana de salida para el proyector, la TV o OBS.

Esta versión es un *remake* completo en **Rust + egui** de la versión original en Python/PyQt6.

## Novedades respecto a la versión 1 (Python)

**Más rápido y ligero**
- Las Biblias se guardan en **SQLite con índice de búsqueda (FTS5)**: abrir una Biblia es instantáneo y solo se lee el capítulo que se muestra.
- La interfaz solo se redibuja cuando algo cambia, así que **en reposo usa 0 % de CPU**, incluso con un texto proyectado.
- Los fondos de video se decodifican en un proceso aparte (FFmpeg) a la resolución que elijas (480p/720p/1080p). La tarjeta gráfica escala el video, y la CPU ya no tiene que redimensionar cada cuadro.
- El desenfoque de imágenes se calcula una sola vez en segundo plano.
- Es un solo ejecutable de ~20 MB y no necesita instalar Python, Qt ni GStreamer.

**Más fácil de usar**
- **Buscador universal:** escribe en cualquier momento, sin hacer clic, `jn 3 16`, `1 co 13:4-7`, `salmo 23`, `1ra de Juan 4.8`, o palabras sueltas (`amor de Dios`). No importan los acentos ni las mayúsculas.
- **Vista previa y En vivo**, como en los programas profesionales: preparas el siguiente versículo mientras el público ve el actual.
- **Seguir la lectura:** con `→` y `←` avanzas o retrocedes versículo por versículo, también entre capítulos y libros. Funciona con un control remoto de presentaciones.
- **Rangos de versículos:** usa Shift + clic o Shift + flechas para proyectar 1 Co 13:4-7 completo, con números de versículo pequeños.
- **Ajuste automático del tamaño:** los textos largos se reducen solos para caber en la pantalla, y los cortos se ven grandes.
- **Lista del servicio:** prepara los pasajes del sermón antes del culto (Ctrl+D) y proyéctalos con doble clic.
- **Historial** de todo lo que se proyectó.
- **Pantalla en negro** (F8) y **Quitar texto** (Esc), que deja solo el fondo.
- **Estilos rápidos:** Clásico, Moderno, Alto contraste y Transmisión.
- **Modo «Tercio inferior»** para transmisiones en OBS, con fondo de croma.
- Fuentes incluidas (Crimson Text, Fira Sans, Poppins, Anton, Liberation) y también **todas las fuentes de tu sistema**.
- Contorno, sombra, interlineado, alineación (incluso justificado), márgenes, mayúsculas, posición y estilo de la referencia.
- Transiciones: ninguna, fundido o fundido con elevación.
- Fondos de **color, degradado (estático o animado), imagen con desenfoque y video en bucle**, con miniaturas.
- Selección de la **pantalla de salida** (monitor del proyector) y pantalla completa con F11 o doble clic.
- **Arrastrar y soltar:** suelta imágenes o videos para usarlos de fondo, o un `.json` para importar una Biblia.
- Tema oscuro o claro y tamaño de la interfaz ajustable (Ctrl + / Ctrl −).
- Todo se guarda solo: estilo, fondo, lista del servicio, historial y la última posición.

## ¿Por qué SQLite y no JSON?

| Formato | Carga | Búsqueda | Robustez | Herramientas |
|---|---|---|---|---|
| JSON (anterior) | Lee y analiza los 6.6 MB completos en cada inicio | Hay que recorrer todo | Un carácter dañado invalida el archivo entero | Editores de texto |
| MessagePack / CBOR | Más rápido que JSON, pero también carga todo | Recorrer todo | Igual que JSON | Pocas |
| bincode / rkyv (binario propio) | Muy rápido | Recorrer todo o crear tu propio índice | Depende de la versión del programa | Ninguna |
| XML (Zefania, OSIS) | Lento | Recorrer todo | Regular | Algunas |
| **SQLite + FTS5** ✅ | **Instantánea: solo lee el capítulo pedido** | **Índice de texto completo, sin acentos, en milisegundos** | **Transaccional y a prueba de cortes de luz** | DB Browser for SQLite, Python, cualquier lenguaje |

SQLite es la mejor opción: es un único archivo, funciona sin servidor y está probado en miles de millones de dispositivos. Además, otros programas bíblicos (MyBible, MySword) usan el mismo enfoque.

### Esquema del archivo `.sqlite`

```sql
meta(key, value)                       -- abreviatura, título, copyright, idioma
books(number, usfm, name, abbrev, chapters)
verses(id, book, chapter, verse, verse_end, text)   -- id = libro*1000000 + cap*1000 + vers
headings(book, chapter, before_verse, kind, text)   -- títulos de sección
verses_fts  -- índice FTS5 (unicode61, sin diacríticos) sobre verses.text
```

El `id` codifica la posición, así que leer un capítulo es un recorrido por rango de la clave primaria y no necesita otro índice.

### Agregar otras versiones

- En el programa, ve a **Ajustes → Importar Biblia (JSON)…** o arrastra el `.json` a la ventana.
- Desde la terminal también puedes usar `BibleProyector --importar biblia.json biblias/RVR1960.sqlite`.

Se aceptan dos formatos de JSON:
- el del repositorio [mrk214/bible-data-es-spa](https://github.com/mrk214/bible-data-es-spa), igual que `RVA2015_vid_1782.json`;
- el formato simple `[{"name": "Génesis", "chapters": [["v1", "v2", …], …]}, …]`.

Las Biblias se buscan en la carpeta `biblias/` junto al programa. Si esa carpeta no se puede escribir, se usa la carpeta de datos del usuario.

## Uso rápido

1. Pulsa **Activar salida** (F5) para abrir la pantalla del proyector.
2. Escribe la cita, por ejemplo `jn 3 16`, y pulsa **Enter**.
3. Pulsa **Enter** otra vez para proyectarla. Luego usa **→** para pasar al siguiente versículo.

| Atajo | Acción |
|---|---|
| Escribir | Buscar una cita o palabras |
| Enter / Espacio | Proyectar la selección |
| Shift + Enter (en la búsqueda) | Ir a la cita y proyectarla de inmediato |
| ↑ ↓ (Shift para un rango) | Elegir versículo |
| → ← / AvPág RePág | Versículo siguiente / anterior en vivo |
| Ctrl + → ← | Capítulo siguiente / anterior |
| Esc | Quitar el texto (queda el fondo) |
| F8 o Ctrl + B | Pantalla en negro |
| F5 | Activar o cerrar la salida |
| F11 o doble clic en la salida | Alternar pantalla completa y ventana |
| Ctrl + D | Agregar a la lista del servicio |
| F1 | Ayuda |

**OBS:** desactiva «Abrir en pantalla completa» y captura la ventana «BibleProyector — Salida». Otra opción es usar el estilo **Transmisión** (tercio inferior) con fondo de color **Verde croma**.

## Fondos

Las imágenes y los videos de las carpetas `fondos/` y `assets/imagenes`, `assets/videos` (junto al programa) aparecen en la galería. También puedes agregar los tuyos con **Agregar…** o arrastrándolos a la ventana.

Los fondos de video necesitan **FFmpeg**:
- **Windows:** el paquete de *Releases* ya incluye `ffmpeg.exe`. Si compilas tú, copia `ffmpeg.exe` junto a `BibleProyector.exe`.
- **Linux:** instálalo con `sudo apt install ffmpeg`.

En equipos modestos usa calidad **480p** o **720p** y **24–30 cuadros/s**.

## Compilar (desarrolladores)

Necesitas [Rust](https://rustup.rs) 1.88 o más reciente.

```bash
cargo run --release
cargo test --release   # pruebas: intérprete de citas, búsqueda, importador, Biblia real
```

En Linux (Debian/Ubuntu) también necesitas `sudo apt install libxkbcommon-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev`.

**Publicar versiones:** al subir una etiqueta (`git tag v2.0.0 && git push --tags`), GitHub Actions (`.github/workflows/release.yml`) compila para Windows y Linux. Después publica en *Releases* los zip listos para usar, con la Biblia, los fondos y, en Windows, FFmpeg.

### Estructura

```
src/
  main.rs        arranque, importación por línea de comandos
  app.rs         estado y lógica (navegación, proyección, atajos, fondos)
  ui.rs          interfaz de control
  output.rs      escena de proyección: fondo, texto auto-ajustado, transiciones, ventana de salida
  bible.rs       lectura de la Biblia en SQLite y búsqueda FTS5
  import.rs      conversión JSON → SQLite
  reference.rs   intérprete de citas en español
  books.rs       catálogo de libros, abreviaturas y alias
  background.rs  imágenes con desenfoque, miniaturas, video con FFmpeg
  fonts.rs       fuentes incluidas y del sistema
  settings.rs    configuración persistente
  theme.rs       tema visual
biblias/         Biblias en formato .sqlite
assets/          íconos y fuentes
```

## Créditos

- Texto bíblico RVA2015 © 2015 Editorial Mundo Hispano, obtenido del repositorio de [mrk214](https://github.com/mrk214/bible-data-es-spa).
- Interfaz hecha con [egui](https://github.com/emilk/egui). Íconos de [Phosphor](https://phosphoricons.com).
- Las licencias de las fuentes están en `licencias/`.

<p align="center">
  <img src="assets/icon.png" width="160" alt="Ícono de GlyphCraft: un cisne grabado cuyo cuello forma una letra S, sobre fondo rosa">
</p>

<h1 align="center">GlyphCraft</h1>

<p align="center">
  Editor de tipografías para macOS: desde dibujar cada letra hasta exportar la fuente lista para usar.<br>
  <a href="README.md">English</a> · <b>Español</b> · <a href="https://glyphcraft-app.vercel.app">Cómo la hicimos</a>
</p>

![Pantalla de dibujo de GlyphCraft con la letra «a» en edición, sus puntos y manejadores Bézier, y abajo una línea de texto de prueba](docs/editor-es.png)

![Vista general de GlyphCraft: grilla con los caracteres de la fuente; los que faltan dibujar dicen «vacía»](docs/overview-es.png)

> **Estado: en desarrollo (0.1.0).** Se puede usar para probar y aprender. Para un trabajo final conviene revisar las fuentes exportadas en otro programa.

## Qué hace

| Área | Qué permite |
|---|---|
| **Dibujo** | Curvas Bézier con pluma, puntos, rectángulo y elipse. Copiar, pegar y duplicar contornos. Abajo se ve el resultado en un texto real mientras se dibuja. |
| **Vista general** | Grilla con todos los caracteres, filtros, búsqueda y progreso. |
| **Componentes** | La «é» se arma con «e» más el acento. Si cambia la «e», se actualizan todas las letras que la usan. |
| **Espaciado y kerning** | Márgenes de cada letra y ajuste entre pares, como «AV», por máster. Con grupos, lo que se ajusta en «A» vale también para «Á». |
| **Másteres e interpolación** | Con un Light y un Bold se generan los pesos intermedios y la fuente variable. |
| **Filtros** | Engrosar, afinar, inclinar, espejar, escalar y limpiar contornos. |
| **Funciones OpenType** | Ligaduras, alternativas y reglas contextuales, con variables que se interpolan. |
| **Hinting** | Vista previa a tamaños chicos, con modos TrueType y PostScript. |
| **Color** | Capas COLR/CPAL y mapas de bits sbix. |
| **Guardado** | Aviso de cambios sin guardar, autoguardado y recuperación si la app se cierra mal. |
| **Extensiones** | Scripts en Python que leen y modifican la fuente. |

Importa TTF y OTF. Exporta OTF, TTF, WOFF (con una página HTML de prueba) y fuente variable. Al exportar une las formas superpuestas, sin tocar el dibujo, y guarda el kerning en `GPOS` y en `kern`.

La interfaz está en **español e inglés**. Sigue el idioma de la Mac, y se puede cambiar en **Ajustes → Idioma / Language**. Tiene temas oscuro, claro y de alto contraste. Una prueba automática revisa cada combinación de colores de la interfaz: 4,5:1 como mínimo para texto y 3:1 para íconos y controles.

## Cómo probarlo

Hace falta [Rust](https://rustup.rs) y una Mac. Por ahora no hay una versión para descargar.

```bash
git clone https://github.com/Mapa404/glyphcraft.git
cd glyphcraft
cargo run --release
```

Para tener una app que se abra con doble clic, hay que ejecutar `crear-app.command`: la deja en `dist/GlyphCraft.app`. La firma es local, así que sirve para la Mac donde se armó.

Para usar los scripts también hace falta `python3`. Un script se ejecuta con los permisos de tu usuario, así que conviene usar solo los que conozcas.

### Atajos

| Tecla | Acción |
|---|---|
| `N` `M` `R` `E` | Pluma, puntos, rectángulo, elipse |
| `H` `Z` `V` | Mover el lienzo, zoom, encuadrar |
| `G` `K` | Mostrar la grilla, mostrar otro máster de fondo |
| `⌘C` `⌘X` `⌘V` `⇧⌘D` | Copiar, cortar, pegar y duplicar contornos |
| `⌘S` `⌘E` `⌘Z` | Guardar, exportar, deshacer |

Los de herramientas se pueden cambiar en **Ajustes**.

## Cómo está hecho

Rust, con [egui](https://github.com/emilk/egui) para la interfaz.

| Archivo | Contenido |
|---|---|
| `src/model.rs` | Modelo de la fuente: glifos, másteres, componentes, kerning e interpolación |
| `src/edit.rs` | Pantalla de dibujo |
| `src/views.rs`, `src/kern_panel.rs` | Las demás pantallas |
| `src/i18n.rs` | Todos los textos de la pantalla, en español e inglés |
| `src/theme.rs`, `src/widgets.rs` | Colores, controles e íconos |
| `src/keys.rs` | Atajos |
| `src/session.rs` | Avisos, autoguardado y recuperación |
| `src/clipboard.rs` | Copiar y pegar contornos |
| `src/union.rs` | Unión de formas al exportar |
| `src/geom.rs` | Geometría Bézier y dibujo en píxeles |
| `src/features.rs` | Lenguaje de funciones OpenType |
| `src/tools.rs` | Filtros, hinting y scripts |
| `src/export.rs` | Escritura de los archivos de fuente |
| `src/io.rs` | Proyectos `.tipo`, importación y ajustes |
| `src/mac.rs` | Salida con ⌘Q en macOS |
| `src/sample.rs` | Fuente de ejemplo |
| `src/tests.rs`, `src/lang_tests.rs` | Pruebas de la interfaz y de los idiomas |
| `examples/make_icon.rs` | Dibuja el ícono con código |

Las pruebas se corren con `cargo test`.

## Limitaciones conocidas

- La fuente variable usa el kerning del máster más liviano en todos los pesos.
- El hinting automático de TrueType deforma algunas letras en tamaños muy chicos, y se ve solo en la vista previa: no se guarda en el archivo exportado.
- Hay un solo eje de diseño por fuente.
- Las funciones OpenType aceptan una parte de la sintaxis `.fea`, no toda.
- Al salir desde el Dock no pregunta: guarda una copia y la ofrece la próxima vez.
- Se copian contornos enteros, no puntos sueltos ni componentes.
- Las ventanas de abrir y guardar siguen el idioma de la Mac, no el de la app.
- La fuente de ejemplo trae 33 de 127 letras dibujadas. Los signos nuevos (`€ « » —` y otros) están en la grilla, todavía vacíos.

## Origen y créditos

GlyphCraft es un proyecto de [Mapa Bianchi](https://mapabianchi.online), que definió el producto, sus funciones y la identidad. El código lo escribió Claude Code a través de [Craft Anything](https://github.com/storytold/craft-anything).

Tomó como referencia [BirdFont](https://birdfont.org), de Johan Mattsson. Para construirlo se analizó la versión gratuita de BirdFont 6.15.1, y de ahí salen varios atajos y algunas medidas y valores por defecto, señalados en los comentarios del código. La paleta y los íconos son propios. GlyphCraft no está afiliado a BirdFont ni cuenta con su aval.

## Licencia

[GPL-3.0 o posterior](LICENSE), la misma familia de licencia que usa el código abierto de BirdFont.

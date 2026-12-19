<p align="center">
  <img src="assets/icon.png" width="160" alt="GlyphCraft icon: an engraved swan whose neck forms the letter S, on a pink background">
</p>

<h1 align="center">GlyphCraft</h1>

<p align="center">
  A font editor for macOS: from drawing each glyph to exporting a font ready to use.<br>
  <b>English</b> · <a href="README.es.md">Español</a> · <a href="https://glyphcraft-app.vercel.app">How we made it</a>
</p>

![GlyphCraft's drawing view: the glyph "a" being edited, with its points and Bézier handles, and a line of test text below](docs/editor-en.png)

![GlyphCraft's overview: a grid with every character in the font; the ones still to draw are marked "empty"](docs/overview-en.png)

> **Status: in development (0.1.0).** Good for trying out and learning. For final work, check the exported fonts in another program.

## What it does

| Area | What you can do |
|---|---|
| **Drawing** | Bézier curves with a pen, points, rectangle and ellipse tools. Copy, paste and duplicate outlines. Test text below updates as you draw. |
| **Overview** | Grid of every character, with filters, search and progress. |
| **Components** | "é" is built from "e" plus the accent. Change the "e" and every glyph that uses it follows. |
| **Spacing and kerning** | Sidebearings for each glyph and pair adjustments such as "AV", per master. With kerning groups, what you set for "A" also applies to "Á". |
| **Masters and interpolation** | From a Light and a Bold, it generates the weights in between and a variable font. |
| **Filters** | Embolden, lighten, slant, mirror, scale and clean up outlines. |
| **OpenType features** | Ligatures, alternates and contextual rules, with variables that interpolate. |
| **Hinting** | Preview at small sizes, with TrueType and PostScript modes. |
| **Color** | COLR/CPAL layers and sbix bitmaps. |
| **Saving** | Warns about unsaved changes, autosaves, and offers to recover your work if the app quits unexpectedly. |
| **Extensions** | Python scripts that read and change the font. |

It imports TTF and OTF. It exports OTF, TTF, WOFF (with an HTML test page) and variable fonts. Overlapping shapes are merged on export, without touching your drawing, and kerning goes out in both `GPOS` and `kern`.

The interface is in **English and Spanish**. It follows your Mac's language, and you can change it under **Settings → Idioma / Language**. There are dark, light and high-contrast themes. An automated test checks every color pair in the interface: at least 4.5:1 for text and 3:1 for icons and controls.

## Try it

You need [Rust](https://rustup.rs) and a Mac. There's no download yet.

```bash
git clone https://github.com/Mapa404/glyphcraft.git
cd glyphcraft
cargo run --release
```

To get an app you can open with a double-click, run `crear-app.command`. It builds `dist/GlyphCraft.app`. The signature is local, so the app works on the Mac where it was built.

Scripts need `python3`. A script runs with your user's permissions, so only run the ones you know.

### Shortcuts

| Key | Action |
|---|---|
| `N` `M` `R` `E` | Pen, points, rectangle, ellipse |
| `H` `Z` `V` | Move the canvas, zoom, fit |
| `G` `K` | Show the grid, show another master in the background |
| `⌘C` `⌘X` `⌘V` `⇧⌘D` | Copy, cut, paste and duplicate outlines |
| `⌘S` `⌘E` `⌘Z` | Save, export, undo |

Tool shortcuts can be changed in **Settings**.

## How it's built

Rust, with [egui](https://github.com/emilk/egui) for the interface.

| File | Contents |
|---|---|
| `src/model.rs` | Font model: glyphs, masters, components, kerning and interpolation |
| `src/edit.rs` | Drawing view |
| `src/views.rs`, `src/kern_panel.rs` | The other views |
| `src/i18n.rs` | Every text on screen, in Spanish and English |
| `src/theme.rs`, `src/widgets.rs` | Colors, controls and icons |
| `src/keys.rs` | Shortcuts |
| `src/session.rs` | Warnings, autosave and recovery |
| `src/clipboard.rs` | Copying and pasting outlines |
| `src/union.rs` | Merging shapes on export |
| `src/geom.rs` | Bézier geometry and rasterizing |
| `src/features.rs` | OpenType feature language |
| `src/tools.rs` | Filters, hinting and scripts |
| `src/export.rs` | Writing font files |
| `src/io.rs` | `.tipo` projects, import and settings |
| `src/mac.rs` | Quitting with ⌘Q on macOS |
| `src/sample.rs` | Sample font |
| `src/tests.rs`, `src/lang_tests.rs` | Interface and language tests |
| `examples/make_icon.rs` | Draws the icon in code |

Run the tests with `cargo test`.

## Known limitations

- The variable font uses the lightest master's kerning at every weight.
- Automatic TrueType hinting distorts some glyphs at very small sizes, and it's only shown in the preview, not written to the exported file.
- One design axis per font.
- OpenType features accept part of the `.fea` syntax, not all of it.
- Quitting from the Dock doesn't ask: it keeps a copy and offers it next time.
- Outlines are copied whole, not as single points or components.
- Open and save dialogs follow the Mac's language, not the app's.
- The sample font has 33 of 127 glyphs drawn. The new punctuation (`€ « » —` and others) is in the grid, still empty.

## Origin and credits

GlyphCraft is a project by [Mapa Bianchi](https://mapabianchi.online), who defined the product, its features and its identity. The code was written by Claude Code through [Craft Anything](https://github.com/storytold/craft-anything).

It's based on [BirdFont](https://birdfont.org), by Johan Mattsson. To build it, the free version of BirdFont 6.15.1 was analyzed: several shortcuts and some measurements and defaults come from there, as noted in comments in the code. The palette and icons are its own. GlyphCraft isn't affiliated with or endorsed by BirdFont.

## License

[GPL-3.0 or later](LICENSE), the same license family as BirdFont's open source code.

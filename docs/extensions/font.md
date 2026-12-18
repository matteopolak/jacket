# Font

`#import "Extensions/Font"` loads font files, rasterizes glyphs with FreeType, measures and lays out strings, and makes signed distance glyphs that scale. It also reads what a font file says about itself, including whether its license lets a program ship it. [UI](ui.md) draws its text with it, and it runs on WebAssembly too.

```jai
#import "Extensions/Font";

text: Text_System;
defer free(*text);

font, ok := load_font(*text, "fonts/Inter-Regular.ttf");
style := Text_Style.{ font = font, size = 16 };
width := text_width(*text, "Hello", style);
```

## Fonts

- A `Text_System` owns the fonts, the glyph caches and two atlases. `free` releases all of it.
- `load_font` and `load_font_data` return a `Font_Id`. Loading the same file or bytes again returns the same id.
- `.SANS` and `.MONO` are the default fonts. `load_system_fonts` fills them from the platform's fonts, and `JAI_UI_FONT` and `JAI_UI_MONO_FONT` override them. `set_default_font` points either one at a loaded font.
- `add_fallback` adds a font that is searched for glyphs the chosen font lacks.
- With no font file loaded, every font has synthetic fixed metrics, so layout and tests need no file. `add_synthetic_font` asks for that on purpose.

## Measuring and drawing

- Sizes are points. `set_scale` sets how many device pixels a point is, and glyphs are rasterized at that many pixels.
- `text_width`, `glyph_advance`, `text_offset_x` and `index_at_x` measure and hit-test a line. `font_metrics` gives ascent, descent and line height.
- `pair_kerning` applies FreeType's pair kerning to the sans fonts. Mono text is never kerned.
- `shaped_run` lays a string out once and caches it. Drawing reads the run's glyphs, each with its place in the coverage atlas (`Text_System.atlas`). A renderer uploads an atlas when its `version` changes.
- `get_sdf_glyph` gives a glyph as a signed distance field, measured in ems. One glyph serves every draw size. `sdf_atlas_image` returns that atlas.
- Bitmap fonts, such as BDF fonts or a TrueType font's embedded bitmaps, are drawn as full or empty coverage.

## Font files

- `font_info` and `font_info_data` read a face's family, style, weight, slant and embedding permission (`fsType`) without loading it.
- `may_package` says whether a program may ship the font, and why not when it may not.
- `scan_system_fonts` lists the installed families with their faces. `pick_face` chooses a face by weight and slant.

Nothing is downloaded. There is no complex-script shaping or right-to-left text yet.

Run the tests with `jacket test --path stdlib/Extensions/Font`. `memory-font.jai` loads a font from memory and draws its glyph, and runs on wasm32 and wasm64.

# Font

`#import "Extensions/Font"` loads font files, rasterizes glyphs with FreeType, shapes text with HarfBuzz, measures and lays out strings, and makes signed distance glyphs that scale. It also reads what a font file says about itself, including whether its license lets a program ship it. [UI](ui.md) draws its text with it, and it runs on WebAssembly too.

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
- `.SANS` and `.MONO` are the default fonts. `load_system_fonts` fills them from the platform's fonts (Helvetica Neue and Menlo on macOS, Segoe UI and Consolas on Windows, the first of Inter, Noto, Ubuntu, DejaVu and Liberation that is installed on Linux), and `JAI_UI_FONT` and `JAI_UI_MONO_FONT` override them. `set_default_font` points either one at a loaded font.
- `.SANS_SEMIBOLD` and `.MONO_SEMIBOLD` draw the same fonts heavier, for titles and emphasis; `weighted(font, weight)` picks one from a `Font_Weight`. `load_system_fonts` loads the upright face of the same family nearest weight 600 (at least 600: the bold face where a family has no semibold, such as Helvetica Neue), from the font's own file or a sibling file such as `DejaVuSans-Bold.ttf`. A family with no such face draws the heavier styles in the regular font, and `set_default_font` clears the heavier face of the role it sets.
- `add_fallback` adds a font that is searched for glyphs the chosen font lacks.
- With no font file loaded, every font has synthetic fixed metrics, so layout and tests need no file. `add_synthetic_font` asks for that on purpose.

## Measuring and drawing

- Sizes are points. `set_scale` sets how many device pixels a point is, and glyphs are rasterized at that many pixels: a 14 point font on a 2x display is a 28 pixel bitmap, not a 14 pixel one scaled up.
- A glyph is anti-aliased coverage, hinted lightly: the outline is fitted to the pixel rows and left alone across, so a glyph keeps the width the shaper measured. `glyph_at_phase` gives the same glyph shifted right by a quarter, half or three quarters of a pixel (`SUBPIXEL_PHASES` positions), so text placed between pixels keeps even spacing; each phase is rasterized on first use and cached. The UI draws every glyph on the nearest phase, with its baseline on a whole pixel.
- `text_width`, `glyph_advance`, `text_offset_x` and `index_at_x` measure and hit-test a line. `font_metrics` gives ascent, descent and line height.
- `caret_step` moves a caret one place left or right as the line shows it, and `range_extents` gives the stretches a byte range covers on screen, more than one where the direction changes.
- `shaped_run` lays a string out once and caches it. Drawing reads the run's glyphs, each with its place in the coverage atlas (`Text_System.atlas`) and its offset from the pen. A renderer uploads an atlas when its `version` changes.
- Text in an OpenType or TrueType font is shaped with HarfBuzz. The string is split into runs of one direction by the bidirectional algorithm, and each run into pieces that one font (the chosen one or a fallback) has glyphs for. So kerning, ligatures, marks and Arabic joining follow the font, and Hebrew and Arabic read right to left. A run's `clusters` say where each piece of the text shows; carets and hit tests use them. Bitmap fonts and the synthetic font are laid out a code point at a time.

```jai
add_fallback(*text, arabic_font);                       // for glyphs `font` lacks
run := shaped_run(*text, "abc \xd7\x90\xd7\x91", .{ font = font, size = 16 });
for run.clusters if it.rtl { /* the Hebrew letters, shown right to left */ }
```

- `pair_kerning` gives the adjustment the shaper makes to a pair (the font's GPOS or `kern` kerning; FreeType's for a bitmap font), for code that places glyphs itself. Mono text is never kerned.
- `get_sdf_glyph` gives a glyph as a signed distance field, measured in ems. One glyph serves every draw size. `sdf_atlas_image` returns that atlas.
- `shaped_sdf_run` shapes a line for SDF glyphs, in ems, with a font per span (`Font_Span`), and caches it like `shaped_run`. Its glyphs come from `get_sdf_glyph_by_index`, which takes the shaper's glyph id.
- Bitmap fonts, such as BDF fonts or a TrueType font's embedded bitmaps, are drawn as full or empty coverage.

## Font files

- `font_info` and `font_info_data` read a face's family, style, weight, slant and embedding permission (`fsType`) without loading it.
- `may_package` says whether a program may ship the font, and why not when it may not.
- `scan_system_fonts` lists the installed families with their faces. `pick_face` chooses a face by weight and slant.

Nothing is downloaded. Line breaking is the caller's: `Extensions/Unicode` finds where a line may break.

Run the tests with `jacket test --path stdlib/Extensions/Font`. `memory-font.jai` loads a font from memory and draws its glyph, and runs on wasm32 and wasm64. The tests that need a real font run with `--needs test_font` and read it from `JAIC_TEST_FONT_PATH`.

# Font

`Extensions/Font` loads font files, rasterizes glyphs with FreeType, shapes text with HarfBuzz, measures and lays out strings and makes signed distance glyphs that scale. It also reads what a font file says about itself, including whether its license lets a program ship it. [UI](ui.md) draws its text with it, and it runs on wasm too.

With no font file loaded every font has synthetic, fixed metrics, so layout and tests need no file:

```jai
#import "Basic";
#import "Extensions/Font";

main :: () {
    text: Text_System;
    defer free(*text);

    style := Text_Style.{ font = .SANS, size = 16 };
    print("% %\n", text_width(*text, "Hello", style), index_at_x(*text, "Hello", style, 20));
    print("%\n", font_metrics(*text, .SANS, 16).line_height);

    set_scale(*text, 2);
    print("%\n", text_width(*text, "Hello", style));
}
```

```text
48 2
20
48
```

## Fonts

A `Text_System` owns the fonts, the glyph caches and two atlases, and `free` releases it all. `load_font(*text, path)` and `load_font_data` return a `Font_Id`, the same one for the same file or bytes again. `load_system_fonts` fills `.SANS` and `.MONO` from the platform (Helvetica Neue and Menlo on macOS, Segoe UI and Consolas on Windows, and on Linux the first installed of Inter, Noto, Ubuntu, DejaVu and Liberation), which `JAI_UI_FONT` and `JAI_UI_MONO_FONT` override, and `set_default_font` points either at a loaded font. `.SANS_SEMIBOLD` and `.MONO_SEMIBOLD` are the same fonts heavier, for titles and emphasis, and `weighted(font, weight)` picks one from a `Font_Weight`. `load_system_fonts` loads the upright face of the family nearest weight 600 but at least that (the bold face in a family without a semibold, such as Helvetica Neue), from the font's file or a sibling such as `DejaVuSans-Bold.ttf`, and a family with none draws them regular. `set_default_font` clears the heavier face of the role it sets. `add_fallback` adds a font searched for glyphs the chosen one lacks, and `add_synthetic_font` asks for synthetic metrics on purpose.

## Measuring and drawing

Sizes are points, `set_scale` says how many device pixels a point is, and glyphs are rasterized at that many pixels, so a 14 point font on a 2x display is a 28 pixel bitmap rather than a 14 pixel one scaled up. Glyphs are anti-aliased coverage hinted lightly, the outline fitted to pixel rows but not columns so a glyph keeps the width the shaper measured. `glyph_at_phase` gives one shifted right by a quarter, half or three quarters of a pixel (`SUBPIXEL_PHASES`), rasterized on first use and cached, so text between pixels keeps even spacing, and the UI draws every glyph at the nearest phase with its baseline on a whole pixel.

`text_width`, `glyph_advance`, `text_offset_x` and `index_at_x` measure and hit-test a line and `font_metrics` gives ascent, descent and line height. `caret_step` moves a caret one place left or right as the line shows it, and `range_extents` gives the stretches a byte range covers on screen, more than one where direction changes.

`shaped_run` lays a string out once and caches it. Drawing reads the run's glyphs, each with its place in the coverage atlas (`Text_System.atlas`) and offset from the pen, and a renderer uploads an atlas when its `version` changes. OpenType and TrueType text is shaped with HarfBuzz: the string is split into runs of one direction by the bidirectional algorithm, and each into pieces that one font (the chosen one or a fallback) covers, so kerning, ligatures, marks and Arabic joining follow the font and Hebrew and Arabic read right to left. A run's `clusters` say where each piece of text shows, which carets and hit tests use. Bitmap fonts, such as BDF or a TrueType font's embedded bitmaps, and the synthetic font are laid out a code point at a time, bitmaps drawn as full or empty coverage. A glyph too large for the 1024 by 1024 atlas keeps its place in the run but is not drawn, which is logged once.

```jai fragment
add_fallback(*text, arabic_font);                       // for glyphs `font` lacks
run := shaped_run(*text, "abc \xd7\x90\xd7\x91", .{ font = font, size = 16 });
for run.clusters if it.rtl { /* the Hebrew letters, shown right to left */ }
```

`pair_kerning` gives the adjustment the shaper makes to a pair (GPOS or `kern`, or FreeType's for a bitmap font) for code that places glyphs itself; monospace text is never kerned. `get_sdf_glyph` gives a glyph as a signed distance field measured in ems, so one serves every size, with `sdf_atlas_image` for that atlas, and `shaped_sdf_run` shapes a line for them in ems with a font per `Font_Span`, caching like `shaped_run`, its glyphs coming from `get_sdf_glyph_by_index` with the shaper's glyph id.

## Font files

`font_info` and `font_info_data` read a face's family, style, weight, slant and embedding permission (`fsType`) without loading it, `may_package` says whether a program may ship it and why not, `scan_system_fonts` lists installed families and `pick_face` chooses a face by weight and slant. Nothing is downloaded, and line breaking is the caller's, [`Unicode`](unicode.md) finding where a line may break.

`jacket test --path stdlib/Extensions/Font` runs the tests. `memory-font.jai` loads a font from memory and draws a glyph, on wasm32 and wasm64 too, and the tests needing a real font run with `--needs test_font` and read `JAIC_TEST_FONT_PATH`.

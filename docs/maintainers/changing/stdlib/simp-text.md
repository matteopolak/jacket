# Changing Simp text effects and font cache

Notes for changing the code behind [Simp text effects and font cache](../../../stdlib/simp-text.md).

## Making a change

Glyph choice is in `font_glyph` and layout is in `lay_out_prepared_glyphs`. A new effect needs a flag in `stdlib/Simp/types.jai` and a branch in `font_glyph`.

## What it relies on

FreeType through `stdlib/internal/rendering/glyph-atlas.jai`.

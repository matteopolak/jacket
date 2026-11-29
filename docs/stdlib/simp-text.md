# Simp text effects and font cache

## What it is

`Simp` draws text in two steps: `prepare_text` (or `begin_prepare_text`, `append_prepare_text`, `end_prepare_text`) turns a string into glyphs, and `draw_prepared_text` lays those glyphs out as quads and draws them. The code is in `stdlib/internal/rendering/dynamic-fonts.jai`.

## How it works

`Font_Effects` choose which glyph the font uses for a character:

- `.SMALLCAPS` and `.LINING_FIGURES` substitute glyphs when the font has the matching OpenType feature. Digits skip small caps when both are set.
- `.NO_KERNING` and `.LEFT_JUSTIFIED` change nothing. Simp does no kerning or justification.

`prepare_text` applies its `effect_flags` and measures the width with the glyphs it chose. `generate_quads_for_prepared_text` and `draw_prepared_text` take their own `effects` and look the glyph up again from each character, so the effects given when drawing are the ones drawn, whatever the text was prepared with. The pen moves by the advances of the glyphs drawn, so draw with the flags you prepared with when the width matters. `end_prepare_text` keeps the glyphs as prepared.

`get_font_at_size(path, name, ...)` reuses a font when the same file (`path` and `name` together) was loaded at the same size and scale. The byte-slice overload matches on the memory.

## How to change it

Glyph choice is in `font_glyph`; layout is in `lay_out_prepared_glyphs`. A new effect needs a flag in `stdlib/Simp/types.jai` and a branch in `font_glyph`.

## Dependencies

FreeType through `stdlib/internal/rendering/glyph-atlas.jai`.

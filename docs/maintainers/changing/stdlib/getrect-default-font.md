# Changing GetRect default font

Notes for changing the code behind [GetRect default font](../../../stdlib/getrect-default-font.md).

## Making a change

- **Size:** `DEFAULT_FONT_HEIGHT_FRACTION` in `stdlib/internal/numerics/ui_text.jai`.
- **Font:** replace the file in `stdlib/internal/fonts/` together with its licence, and change the path in `read_bundled_font`.
- **Tests:** `stdlib/GetRect/tests/default-font.jai`.

## What it relies on

- `Draw_Procs.get_font_at_size`: Simp's by default.
- Noto Sans, under the SIL Open Font License 1.1 (`stdlib/internal/fonts/OFL.txt`). It adds about 600 KB to a program that imports GetRect.

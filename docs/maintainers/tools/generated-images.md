# Generated images

The README banner and its terminal captures are generated; don't edit them by hand.

## README banner

`docs/images/banner.svg` is the README header: the logo beside a hand-drawn "Jacket". `tools/dev/readme_banner.py` generates it.

The wordmark is [Lilita One](https://fonts.google.com/specimen/Lilita+One) (SIL Open Font License 1.1, which allows embedding and converting outlines). Its glyphs are converted to paths and drawn with rough.js, so the image needs no font and renders in an `<img>`. The logo is embedded unchanged. The wordmark is ink-coloured, and a `<style>` block in the SVG turns it off-white in dark mode. The logo keeps its dark outline in both modes.

To regenerate, follow the commands in the script's docstring. It needs Python with `fonttools`, plus Node and network access for rough.js (`tools/dev/readme_banner_rough.ts`); nothing shipped uses them. To change the look, edit `WORD`, `KERN`, `ROUGH` or the layout constants at the top of the script and rerun.

## README terminal captures

`docs/assets/readme/*.svg` are the command outputs the README shows: `users.svg`, `new.svg`, `run.svg` and `test.svg`. They are made from real runs, not drawn: `docs/assets/readme/screens.md` lists the commands, `jacket doc` runs them in `docs/examples/readme/` and keeps the coloured output in `screens.console.json`, and `crates/jacket/src/doc/console_svg.rs` writes the SVGs. The files are listed under `console-files` in the root `jacket.toml`, so `jacket doc --check` (run by CI) fails when a command's output or an image is out of date. Details of the `svg=` setting are in [jacket doc](../../tools/jacket-doc.md#settings-doc-in-jackettoml).

To regenerate after the tools' output changes:

```sh
jacket doc --accept
```

`--accept` also rewrites every guide's console blocks whose output changed, so review the diff and keep only the files under `docs/assets/readme/`. The blocks are `cache` blocks: delete `screens.console.json` to run them again. The code samples in the README (`users.jai`, `greeting.jai`) are copies of `docs/examples/readme/users/users.jai` and `docs/examples/readme/hello/tests/greeting.jai`; change both together.

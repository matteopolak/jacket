#!/usr/bin/env python3
"""Generate the bundled colour themes of Extensions/UI from their upstream palettes.

Each theme is read from its official repository at the commit pinned in `tools/test-data.toml`, and written as
a theme file (`theme_to_json` format) under `stdlib/Extensions/UI/themes/`, with the upstream license beside it.
`stdlib/Extensions/UI/bundled_themes.jai` lists them. The upstream colours are mapped to the theme's roles
in the `THEMES` table below; the colours the palettes do not name (hover and pressed shades, borders, shadows)
are mixed from the ones they do.

    python3 tools/generators/gen_themes.py            # write the files
    python3 tools/generators/gen_themes.py --check    # fail if a checked-in file differs
"""

import argparse
import json
import re
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT
from toolkit.test_data import repo_file

FOLDER = "stdlib/Extensions/UI/themes"
LIST = "stdlib/Extensions/UI/bundled_themes.jai"

# The ids of the bundled themes, each one a file `themes/<id>.json` and `themes/<id>.LICENSE`.
IDS = [
    "catppuccin-mocha",
    "catppuccin-latte",
    "dracula",
    "nord",
    "gruvbox-dark",
    "tokyo-night",
    "one-dark",
    "solarized-dark",
    "solarized-light",
]

# The files `outputs` writes, spelled out so `check_generated.py` can read them.
OUTPUTS = [
    "stdlib/Extensions/UI/bundled_themes.jai",
    "stdlib/Extensions/UI/themes/catppuccin-mocha.json",
    "stdlib/Extensions/UI/themes/catppuccin-mocha.LICENSE",
    "stdlib/Extensions/UI/themes/catppuccin-latte.json",
    "stdlib/Extensions/UI/themes/catppuccin-latte.LICENSE",
    "stdlib/Extensions/UI/themes/dracula.json",
    "stdlib/Extensions/UI/themes/dracula.LICENSE",
    "stdlib/Extensions/UI/themes/nord.json",
    "stdlib/Extensions/UI/themes/nord.LICENSE",
    "stdlib/Extensions/UI/themes/gruvbox-dark.json",
    "stdlib/Extensions/UI/themes/gruvbox-dark.LICENSE",
    "stdlib/Extensions/UI/themes/tokyo-night.json",
    "stdlib/Extensions/UI/themes/tokyo-night.LICENSE",
    "stdlib/Extensions/UI/themes/one-dark.json",
    "stdlib/Extensions/UI/themes/one-dark.LICENSE",
    "stdlib/Extensions/UI/themes/solarized-dark.json",
    "stdlib/Extensions/UI/themes/solarized-dark.LICENSE",
    "stdlib/Extensions/UI/themes/solarized-light.json",
    "stdlib/Extensions/UI/themes/solarized-light.LICENSE",
]
DOWNLOADS = True

# Every colour of `Theme`, in the order of the struct (tools/generators/test_gen_themes.py checks it against theme.jai).
ROLES = [
    "background", "surface", "surface_raised", "surface_hover", "surface_pressed", "text", "text_muted", "accent",
    "accent_text", "outline", "selection", "caret", "error", "warning", "success", "surface_overlay", "outline_strong",
    "shadow", "highlight", "info", "sidebar", "editor_surface", "panel", "panel_outline",
    "ansi_black", "ansi_red", "ansi_green", "ansi_yellow", "ansi_blue", "ansi_magenta", "ansi_cyan", "ansi_white",
    "ansi_bright_black", "ansi_bright_red", "ansi_bright_green", "ansi_bright_yellow", "ansi_bright_blue",
    "ansi_bright_magenta", "ansi_bright_cyan", "ansi_bright_white",
    "syntax_keyword", "syntax_type", "syntax_function", "syntax_variable", "syntax_constant", "syntax_number",
    "syntax_string", "syntax_comment", "syntax_directive", "syntax_operator", "syntax_punctuation", "syntax_property",
    "syntax_parameter", "syntax_macro", "syntax_namespace", "syntax_type_parameter", "syntax_enum_member",
    "syntax_decorator", "syntax_format_specifier",
    "text_strong", "text_secondary", "accent_soft",
]
ANSI = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"]


def rgb(text):
    text = text.lstrip("#")
    return tuple(int(text[i : i + 2], 16) for i in (0, 2, 4))


def hexa(color, alpha=1.0):
    """`#RRGGBB`, or `#RRGGBBAA` when the alpha is below one."""
    r, g, b = color if len(color) == 3 else color[:3]
    text = f"#{r:02X}{g:02X}{b:02X}"
    if alpha < 1.0:
        text += f"{round(alpha * 255):02X}"
    return text


def mix(a, b, t):
    """The colour `t` of the way from a to b, on the encoded values."""
    return tuple(round(x + (y - x) * t) for x, y in zip(a, b))


def linear(channel):
    value = channel / 255
    return value / 12.92 if value <= 0.04045 else ((value + 0.055) / 1.055) ** 2.4


def luminance(color):
    r, g, b = (linear(c) for c in color)
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def contrast(a, b):
    la, lb = sorted((luminance(a), luminance(b)), reverse=True)
    return (la + 0.05) / (lb + 0.05)


def jsonc(text):
    """JSON with `//` comments and trailing commas, as the editors' theme files are written."""
    out = []
    i = 0
    in_string = False
    while i < len(text):
        c = text[i]
        if in_string:
            out.append(c)
            if c == "\\":
                out.append(text[i + 1])
                i += 1
            elif c == '"':
                in_string = False
        elif c == '"':
            in_string = True
            out.append(c)
        elif text.startswith("//", i):
            end = text.find("\n", i)
            i = len(text) if end < 0 else end
            continue
        else:
            out.append(c)
        i += 1
    return json.loads(re.sub(r",(\s*[}\]])", r"\1", "".join(out)))


# ---- the upstream palettes -------------------------------------------------------------------------------------


def catppuccin(flavor):
    """The palette of one flavor: color name -> rgb, and the terminal colors."""
    data = json.loads(repo_file("catppuccin-palette", "palette.json"))[flavor]
    colors = {name: rgb(c["hex"]) for name, c in data["colors"].items()}
    ansi = data["ansiColors"]
    colors["ansi"] = [rgb(ansi[n]["normal"]["hex"]) for n in ANSI] + [rgb(ansi[n]["bright"]["hex"]) for n in ANSI]
    return colors


def dracula():
    text = repo_file("dracula-vscode", "src/dracula.yml").decode()
    colors = {name: rgb(value[:7]) for name, value in re.findall(r"&(\w+)\s+'(#[0-9A-Fa-f]{6,8})'", text)}
    colors["ansi"] = [colors[f"COLOR{i}"] for i in range(16)]
    return colors


def nord():
    text = repo_file("nord", "src/nord.css").decode()
    return {f"nord{i}": rgb(value) for i, value in re.findall(r"--nord(\d+):\s*(#[0-9a-fA-F]{6})", text)}


def gruvbox():
    text = repo_file("gruvbox", "colors/gruvbox.vim").decode()
    return {name: rgb(value) for name, value in re.findall(r"call s:Color\('(\w+)',\s*\['(#[0-9a-fA-F]{6})'", text)}


def vscode_theme(entry, path):
    """A VS Code theme file: its workbench colors, and its syntax colors by scope."""
    data = jsonc(repo_file(entry, path).decode())
    scopes = {}
    for rule in data["tokenColors"]:
        found = rule.get("scope", [])
        for scope in [found] if isinstance(found, str) else found:
            color = rule["settings"].get("foreground")
            if color and scope not in scopes:
                scopes[scope] = rgb(color[:7])
    return {k: rgb(v[:7]) for k, v in data["colors"].items() if re.fullmatch(r"#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?", v or "")}, scopes


def solarized():
    text = repo_file("solarized", "vim-colors-solarized/colors/solarized.vim").decode()
    return {name: rgb(value) for name, value in re.findall(r'^" (\w+)\s+(#[0-9a-f]{6})\s+\d+/\d+', text, re.M)}


# ---- the mapping of palettes to roles --------------------------------------------------------------------------


def theme_catppuccin(flavor):
    p = catppuccin(flavor)
    dark = flavor != "latte"
    return dict(
        dark=dark,
        background=p["crust"],
        sidebar=p["mantle"],
        editor_surface=p["base"],
        panel=p["mantle"],
        surface=p["mantle"],
        surface_raised=p["surface0"],
        surface_hover=p["surface1"],
        surface_pressed=p["base"],
        text=p["text"],
        text_muted=p["subtext0"],
        accent=p["mauve"],
        outline=p["surface1"],
        outline_strong=p["surface2"],
        selection=(p["overlay2"], 0.25),
        caret=p["rosewater"],
        error=p["red"],
        warning=p["yellow"] if dark else p["peach"],
        success=p["green"],
        info=p["sky"] if dark else p["sapphire"],
        ansi=p["ansi"],
        # Latte's yellow, pink and sky are under 2.5:1 on its background, so code uses its darker colors.
        syntax=dict(
            keyword=p["mauve"],
            type=p["yellow"] if dark else p["teal"],
            function=p["blue"],
            variable=p["text"],
            constant=p["peach"] if dark else p["maroon"],
            number=p["peach"] if dark else p["maroon"],
            string=p["green"],
            comment=p["overlay1"] if dark else p["overlay2"],
            directive=p["pink"] if dark else p["lavender"],
            operator=p["sky"] if dark else p["sapphire"],
            punctuation=p["overlay2"] if dark else p["subtext0"],
            property=p["lavender"],
            parameter=p["maroon"],
            macro=p["pink"] if dark else p["red"],
            namespace=p["yellow"] if dark else p["teal"],
            type_parameter=p["flamingo"],
            enum_member=p["teal"],
            decorator=p["peach"],
            format_specifier=p["pink"] if dark else p["lavender"],
        ),
    )


def theme_dracula():
    p = dracula()
    return dict(
        dark=True,
        background=p["BGDarker"],
        sidebar=p["BGDark"],
        editor_surface=p["BG"],
        panel=p["BGDark"],
        surface=p["BGDark"],
        surface_raised=p["BGLight"],
        surface_hover=p["BGLighter"],
        surface_pressed=p["BG"],
        text=p["FG"],
        text_muted=mix(p["FG"], p["COMMENT"], 0.45),
        accent=p["PURPLE"],
        outline=p["BGLighter"],
        outline_strong=p["COMMENT"],
        selection=(p["SELECTION"], 0.9),
        caret=p["FG"],
        error=p["RED"],
        warning=p["ORANGE"],
        success=p["GREEN"],
        info=p["CYAN"],
        ansi=p["ansi"],
        syntax=dict(
            keyword=p["PINK"],
            type=p["CYAN"],
            function=p["GREEN"],
            variable=p["FG"],
            constant=p["PURPLE"],
            number=p["PURPLE"],
            string=p["YELLOW"],
            comment=mix(p["COMMENT"], p["FG"], 0.15),
            directive=p["PINK"],
            operator=p["PINK"],
            punctuation=p["FG"],
            property=p["FG"],
            parameter=p["ORANGE"],
            macro=p["CYAN"],
            namespace=p["CYAN"],
            type_parameter=p["ORANGE"],
            enum_member=p["PURPLE"],
            decorator=p["GREEN"],
            format_specifier=p["PINK"],
        ),
    )


def theme_nord():
    n = nord()

    def c(i):
        return n[f"nord{i}"]

    return dict(
        dark=True,
        background=mix(c(0), (0, 0, 0), 0.18),
        sidebar=c(0),
        editor_surface=c(0),
        panel=c(0),
        surface=c(0),
        surface_raised=c(1),
        surface_hover=c(2),
        surface_pressed=c(0),
        text=c(4),
        text_muted=mix(c(4), c(3), 0.4),
        accent=c(8),
        outline=c(1),
        outline_strong=c(3),
        selection=(c(9), 0.35),
        caret=c(4),
        error=c(11),
        warning=c(13),
        success=c(14),
        info=c(7),
        ansi=[c(1), c(11), c(14), c(13), c(9), c(15), c(8), c(5), c(3), c(11), c(14), c(13), c(9), c(15), c(7), c(6)],
        syntax=dict(
            keyword=c(9),
            type=c(7),
            function=c(8),
            variable=c(4),
            constant=c(9),
            number=c(15),
            string=c(14),
            comment=mix(c(3), c(4), 0.4),
            directive=c(9),
            operator=c(9),
            punctuation=c(6),
            property=c(7),
            parameter=c(4),
            macro=c(12),
            namespace=c(7),
            type_parameter=c(7),
            enum_member=c(15),
            decorator=c(12),
            format_specifier=c(13),
        ),
    )


def theme_gruvbox_dark():
    g = gruvbox()
    return dict(
        dark=True,
        background=g["dark0_hard"],
        sidebar=g["dark0_hard"],
        editor_surface=g["dark0"],
        panel=g["dark0_hard"],
        surface=g["dark0_hard"],
        surface_raised=g["dark1"],
        surface_hover=g["dark2"],
        surface_pressed=g["dark0"],
        text=g["light1"],
        text_muted=g["light4"],
        accent=g["bright_orange"],
        outline=g["dark2"],
        outline_strong=g["dark3"],
        selection=(g["bright_yellow"], 0.25),
        caret=g["light1"],
        error=g["bright_red"],
        warning=g["bright_yellow"],
        success=g["bright_green"],
        info=g["bright_aqua"],
        ansi=[g["dark0"], g["neutral_red"], g["neutral_green"], g["neutral_yellow"], g["neutral_blue"], g["neutral_purple"], g["neutral_aqua"], g["light4"],
              g["dark4"], g["bright_red"], g["bright_green"], g["bright_yellow"], g["bright_blue"], g["bright_purple"], g["bright_aqua"], g["light1"]],
        syntax=dict(
            keyword=g["bright_red"],
            type=g["bright_yellow"],
            function=g["bright_green"],
            variable=g["light1"],
            constant=g["bright_purple"],
            number=g["bright_purple"],
            string=g["bright_green"],
            comment=g["gray_245"],
            directive=g["bright_aqua"],
            operator=g["bright_orange"],
            punctuation=g["light4"],
            property=g["bright_blue"],
            parameter=g["bright_blue"],
            macro=g["bright_aqua"],
            namespace=g["bright_aqua"],
            type_parameter=g["bright_yellow"],
            enum_member=g["bright_purple"],
            decorator=g["bright_aqua"],
            format_specifier=g["bright_orange"],
        ),
    )


def theme_tokyo_night():
    ui, scopes = vscode_theme("tokyo-night", "themes/tokyo-night-color-theme.json")

    def u(key):
        return ui[key]

    s = scopes
    return dict(
        dark=True,
        background=u("sideBar.background"),
        sidebar=u("sideBar.background"),
        editor_surface=u("editor.background"),
        panel=u("panel.background"),
        surface=u("sideBar.background"),
        surface_raised=u("input.background"),
        surface_hover=u("list.activeSelectionBackground"),
        surface_pressed=u("list.hoverBackground"),
        text=u("editor.foreground"),
        text_muted=mix(u("editor.foreground"), u("foreground"), 0.6),
        accent=s["entity.name.function"],
        outline=u("panel.border"),
        outline_strong=u("editorLineNumber.foreground"),
        selection=(u("editor.selectionBackground"), 0.55),
        caret=u("editorCursor.foreground"),
        error=u("editorError.foreground"),
        warning=u("editorWarning.foreground"),
        success=s["string"],
        info=u("editorInfo.foreground"),
        ansi=[u(f"terminal.ansi{n}") for n in ["Black", "Red", "Green", "Yellow", "Blue", "Magenta", "Cyan", "White"]]
        + [u(f"terminal.ansiBright{n}") for n in ["Black", "Red", "Green", "Yellow", "Blue", "Magenta", "Cyan", "White"]],
        syntax=dict(
            keyword=s["keyword"],
            type=s["support.type"],
            function=s["entity.name.function"],
            variable=u("editorCursor.foreground"),
            constant=s["constant.numeric"],
            number=s["constant.numeric"],
            string=s["string"],
            comment=mix(u("editorLineNumber.foreground"), u("foreground"), 0.55),
            directive=s["meta.preprocessor"],
            operator=s["keyword.operator"],
            punctuation=s["keyword.operator"],
            property=s["variable.other.property"],
            parameter=s["variable.parameter"],
            macro=s["meta.preprocessor"],
            namespace=s["entity.name.namespace"],
            type_parameter=s["support.type"],
            enum_member=s["variable.other.enummember"],
            decorator=s["entity.other.attribute-name"],
            format_specifier=s["keyword.operator"],
        ),
    )


def theme_one_dark():
    ui, scopes = vscode_theme("one-dark", "themes/OneDark-Pro.json")

    def u(key):
        return ui[key]

    s = scopes
    return dict(
        dark=True,
        background=u("editorGroup.border"),
        sidebar=u("sideBar.background"),
        editor_surface=u("editor.background"),
        panel=u("editor.background"),
        surface=u("sideBar.background"),
        surface_raised=u("list.hoverBackground"),
        surface_hover=u("button.background"),
        surface_pressed=u("input.background"),
        text=u("editor.foreground"),
        text_muted=mix(u("editor.foreground"), u("editor.background"), 0.35),
        accent=s["entity.name.function"],
        outline=u("editorGroup.border"),
        outline_strong=u("focusBorder"),
        selection=(u("editor.selectionBackground"), 0.55),
        caret=u("editorCursor.foreground"),
        error=s["entity.name.tag"],
        warning=s["entity.name.type"],
        success=s["string"],
        info=s["support.function"],
        ansi=[u(f"terminal.ansi{n}") for n in ["Black", "Red", "Green", "Yellow", "Blue", "Magenta", "Cyan", "White"]]
        + [u(f"terminal.ansiBright{n}") for n in ["Black", "Red", "Green", "Yellow", "Blue", "Magenta", "Cyan", "White"]],
        syntax=dict(
            keyword=s["keyword"],
            type=s["entity.name.type"],
            function=s["entity.name.function"],
            variable=s["variable"],
            constant=s["constant"],
            number=s["constant.numeric"],
            string=s["string"],
            comment=mix(u("editorLineNumber.foreground"), u("editor.foreground"), 0.35),
            directive=s["keyword"],
            operator=s["support.function"],
            punctuation=u("editor.foreground"),
            property=s["entity.name.tag"],
            parameter=s["entity.other.attribute-name"],
            macro=s["entity.name.function"],
            namespace=s["entity.name.namespace"],
            type_parameter=s["entity.name.type"],
            enum_member=s["support.function"],
            decorator=s["entity.other.attribute-name"],
            format_specifier=s["support.function"],
        ),
    )


def theme_solarized(dark):
    p = solarized()
    if dark:
        bg, sidebar, raised, text, strong, muted, comment = p["base03"], p["base03"], p["base02"], p["base1"], p["base1"], p["base0"], p["base01"]
    else:
        bg, sidebar, raised, text, strong, muted, comment = p["base3"], p["base3"], p["base2"], p["base01"], p["base01"], p["base00"], mix(p["base1"], p["base00"], 0.3)
    window = p["base02"] if dark else bg
    if not dark:
        raised = mix(raised, bg, 0.5) # base2 under base01 text is 4.4:1
    return dict(
        dark=dark,
        background=window,
        sidebar=sidebar,
        editor_surface=bg,
        panel=sidebar,
        surface=sidebar,
        surface_raised=raised,
        surface_hover=mix(raised, text, 0.12),
        surface_pressed=bg,
        text=text,
        text_muted=muted,
        accent=p["blue"],
        outline=mix(bg, text, 0.15),
        outline_strong=comment,
        selection=(p["blue"], 0.3),
        caret=strong,
        error=p["red"],
        warning=p["yellow"],
        success=p["green"],
        info=p["cyan"],
        ansi=[p["base02"], p["red"], p["green"], p["yellow"], p["blue"], p["magenta"], p["cyan"], p["base2"],
              p["base03"], p["orange"], p["base01"], p["base00"], p["base0"], p["violet"], p["base1"], p["base3"]],
        syntax=dict(
            keyword=p["green"],
            type=p["yellow"],
            function=p["blue"],
            variable=text,
            constant=p["cyan"],
            number=p["cyan"],
            string=p["cyan"],
            comment=comment,
            directive=p["orange"],
            operator=p["green"],
            punctuation=text,
            property=p["blue"],
            parameter=p["violet"],
            macro=p["orange"],
            namespace=p["yellow"],
            type_parameter=p["yellow"],
            enum_member=p["cyan"],
            decorator=p["magenta"],
            format_specifier=p["orange"],
        ),
    )


# id -> (name, the licensed repository entries of tools/test-data.toml with their license files, the mapping)
THEMES = {
    "catppuccin-mocha": ("Catppuccin Mocha", "catppuccin-palette", lambda: theme_catppuccin("mocha")),
    "catppuccin-latte": ("Catppuccin Latte", "catppuccin-palette", lambda: theme_catppuccin("latte")),
    "dracula": ("Dracula", "dracula-vscode", theme_dracula),
    "nord": ("Nord", "nord", theme_nord),
    "gruvbox-dark": ("Gruvbox Dark", "gruvbox", theme_gruvbox_dark),
    "tokyo-night": ("Tokyo Night", "tokyo-night", theme_tokyo_night),
    "one-dark": ("One Dark", "one-dark", theme_one_dark),
    "solarized-dark": ("Solarized Dark", "solarized", lambda: theme_solarized(True)),
    "solarized-light": ("Solarized Light", "solarized", lambda: theme_solarized(False)),
}
assert list(THEMES) == IDS

LICENSE_FILES = {
    "catppuccin-palette": "LICENSE",
    "dracula-vscode": "LICENSE",
    "nord": "license",
    "gruvbox": "LICENSE.md",
    "tokyo-night": "LICENSE.txt",
    "one-dark": "LICENSE.txt",
    "solarized": "LICENSE",
}


def surfaces(spec):
    """The window, the title bar, the status bar and the editor share one colour, the extreme of the two a palette names (the
    darkest in a dark theme, the lightest in a light one); the sidebar and the panels are one step in from it."""
    spec = dict(spec)
    pick = min if spec["dark"] else max
    window = pick([spec["background"], spec["editor_surface"]], key=luminance)
    sidebar = spec["sidebar"]

    if sidebar == window:
        sidebar = spec["surface"] if spec["surface"] != window else mix(window, spec["text"], 0.05)

    spec["background"] = window
    spec["editor_surface"] = window
    spec["sidebar"] = sidebar
    spec["panel"] = sidebar

    return spec


def roles_of(spec):
    """Every colour role of a theme as `#RRGGBB[AA]`, from the palette mapping `spec`."""
    dark = spec["dark"]
    out = {}

    def put(name, color, alpha=1.0):
        out[name] = hexa(color, alpha)

    bg = spec["editor_surface"]
    spec = surfaces(spec)
    for name in ("background", "surface", "surface_raised", "surface_hover", "surface_pressed", "text", "text_muted", "accent",
                 "outline_strong", "caret", "error", "warning", "success", "info", "sidebar", "editor_surface", "panel"):
        put(name, spec[name])
    put("outline", spec["outline"])
    put("panel_outline", spec["text"], 0.1)
    color, alpha = spec["selection"]
    put("selection", color, alpha)
    accent = spec["accent"]
    candidates = [bg, (0, 0, 0), (255, 255, 255)]
    put("accent_text", max(candidates, key=lambda c: contrast(c, accent)))
    # The emphasis roles: titles and what is current go a step past the text colour, secondary text sits halfway to the muted one,
    # and the accent washes a selected row.
    pole = (255, 255, 255) if dark else (0, 0, 0)
    put("text_strong", mix(spec["text"], pole, 0.7))
    put("text_secondary", mix(spec["text"], spec["text_muted"], 0.5))
    put("accent_soft", accent, 0.18)
    put("surface_overlay", spec["surface_raised"])
    put("shadow", (0, 0, 0), 0.5 if dark else 0.18)
    put("highlight", (255, 255, 255), 0.05 if dark else 0.9)

    for i, color in enumerate(spec["ansi"]):
        names = ANSI
        put(("ansi_" + names[i]) if i < 8 else ("ansi_bright_" + names[i - 8]), color)
    for name, color in spec["syntax"].items():
        put("syntax_" + name, color)
    missing = [r for r in ROLES if r not in out]
    extra = [r for r in out if r not in ROLES]
    if missing or extra:
        raise SystemExit(f"theme roles differ: missing {missing}, extra {extra}")
    return out


def render_theme(spec):
    roles = roles_of(spec)
    lines = ",\n".join(f'    "{name}": "{roles[name]}"' for name in ROLES)
    return "{\n" + lines + "\n}\n"


def outputs():
    """The text of every generated file, by repo-relative path."""
    files = {}
    dark_flags = {}
    for theme_id, (name, entry, build) in THEMES.items():
        spec = build()
        dark_flags[theme_id] = spec["dark"]
        files[f"{FOLDER}/{theme_id}.json"] = render_theme(spec)
        files[f"{FOLDER}/{theme_id}.LICENSE"] = repo_file(entry, LICENSE_FILES[entry]).decode().rstrip("\n") + "\n"
    rows = [
        f'    .{{ "{i}", "{THEMES[i][0]}", {str(dark_flags[i]).lower()}, #run,host theme_file(tprint("%themes/{i}.json", #filepath)) }},'
        for i in IDS
    ]
    files[LIST] = (
        "// Generated by tools/generators/gen_themes.py from the pinned palettes in tools/test-data.toml. Do not edit.\n\n"
        "// The bundled themes made from upstream palettes, with the theme file of each.\n"
        "BUNDLED_DATA_THEMES :: Bundled_Data.[\n" + "\n".join(rows) + "\n];\n"
    )
    return files


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--check", action="store_true", help="fail if a checked-in file differs")
    args = parser.parse_args()
    files = outputs()
    stale = []
    for relative, text in files.items():
        path = ROOT / relative
        if args.check:
            if not path.exists() or path.read_text(encoding="utf-8") != text:
                stale.append(relative)
        else:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8", newline="\n")
    if stale:
        print("stale: " + ", ".join(stale), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())

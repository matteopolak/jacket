# jaifmt (Jai formatter)

`jaifmt` formats Jai source, and is itself written in Jai. What it prints depends on your tokens, comments and line breaks, and not on how you spaced them. It never re-wraps a line, and you choose how a list is laid out with a trailing comma. When its output would not lex to the same tokens as the input, it refuses to write it, so formatting cannot change what a program means.

## Formatting files

```sh
jacket fmt                       # format the project
jacket fmt --check               # list the files that would change and exit 1
jacket fmt src tests             # these files and folders
jacket fmt --stdin < in.jai      # print the formatted input, for editors
```

`jacket fmt` passes your arguments to `jaifmt`, which is also installed on its own. A folder is searched for `*.jai` files, skipping dot-folders and symbolic links. With no path it formats the folder of the nearest `jacket.toml`, or the current folder when there is none. Files are formatted in parallel (`-j N` sets how many at once), and the output is the same either way. A file is only replaced once its new text is written in full, so an interrupted run leaves the old one.

`--stdin --range START:END` formats only the statements that the byte range touches, and `--stdin --check` exits 1 when the input is not formatted. `--is-ignored <file>` answers whether the settings ignore a file, exiting 0 when they do and 1 when they do not. The [command-line reference](../reference/tools.md#formatting) lists every flag.

| Status | Meaning |
| --- | --- |
| 0 | success |
| 1 | `--check` found files to change |
| 2 | usage error, unreadable file or settings, input that does not lex, or a failed token check |

## Lists

The comma after a list's last item picks its layout, for call arguments, parameter and return lists, and `.{ }`, `.[ ]` and `{ }` literals:

```jai
f(a, b,
  c,);        // one item per line, `)` on its own line
f(a,
  b, c);      // becomes f(a, b, c);
```

With the comma each item gets its own line, except that the items of an array literal without named items stay on the lines you wrote them on, so tables keep their rows. Without it a list written over several lines is joined into one when that fits `max-width`, and keeps its breaks otherwise. Nested lists each follow their own comma. A list that holds a comment or a `{ }` body is never joined, and neither is one with a directive just before a comma (`#c_call,`).

A comma after a return type either ends that item of the list or adds another return value, and `jaifmt` reads it as the compiler does. A parenthesized return list, `-> (bool, string)`, ends at its `)`. In an argument, parameter or literal list, the comma adds a return value only if the text up to the next `,` or closing bracket reaches a `{`, so it separates parameters in `(cb: (int) -> int, x: int)` and return values in `.{ run = (x: int) -> bool, string { ... } }`. A list is left as written when a return type in it cannot be read, such as one with `ifx`.

[Format rules](jaifmt-rules.md) shows every rule and setting with the code before and after.

## What changes

- Non-empty `{ }` bodies go on their own lines, and statements separated by `;` are split. Braceless bodies, continued expressions and trailing comments stay as written.
- Trailing whitespace goes, runs of blank lines are capped, and the file ends with one newline. Blank lines are only added where a line break already exists.
- Indentation follows bracket nesting, and a continuation line keeps its offset from where its statement starts.
- Spacing is none or one space, with no alignment.
- Strings, here-strings, `#asm` bodies and everything between `// jaifmt: off` and `// jaifmt: on` are left exactly as they are.
- The `jai` blocks in doc comments are formatted too. A block that does not format cleanly is left as written.

A file with more than 1000 open brackets at once is refused, as the compiler refuses it.

## Settings

Settings are the `[format]` table of the nearest `jacket.toml`. Keys it leaves out come from its [workspace](workspaces.md)'s `[workspace.format]` and then from the files above it. `--config` names another file, `--set KEY=VALUE` overrides one key, and `--no-config` reads no file at all. An unknown key is an error that names its line.

```toml
[format]
indent-width = 4            # 1-16
case-indent = 4             # default: indent-width
case-body-indent = 4        # default: indent-width
max-blank-lines = 2
max-width = 100             # a joined list must fit; `-v` reports longer lines
brace-style = "same_line"   # or "preserve"
blank-lines-between-items = true        # around file-level items
blank-line-after-declarations = false   # the rest are off unless you ask
blank-lines-around-blocks = false
blank-line-between-cases = false
blank-line-before-comments = false
blank-line-after-guards = false
blank-line-before-return = false
format-doc-examples = true  # format the jai blocks in `//` comments
ignore = ["tests/corpus/**", "generated/*.jai"]   # relative to this file

[doc.format]                # overrides for the examples in doc comments only
blank-line-after-declarations = false
```

`ignore` patterns work like [jailint's path patterns](jailint.md#path-patterns). `[doc.format]` takes any `[format]` key except `ignore` and `format-doc-examples`, and inherits the ones it leaves out.

## Using it as a module

The formatter is [`Extensions/Jai_Format`](../extensions/README.md), which takes text and gives text with no file access, so you can call it from your own program:

```jai
#import "Extensions/Jai_Format";

config, config_error := parse_config(toml_text);
formatted, error := format_source(source, config);   // free `formatted`; "" on failure
```

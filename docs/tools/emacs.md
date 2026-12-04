# Emacs

`editors/emacs/` is the Emacs 29+ package for Jai. `jai-mode` claims `.jai` files, highlights them from the shared [keyword list](../../editors/lexicon.json), handles comments, indentation and `imenu`, and registers the [`jailsp`](../compiler/language-server.md) language server with Eglot, so `M-x eglot` works with no configuration. lsp-mode is supported as an option.

## Install

The package is not on MELPA. Install it from the repository with `package-vc`.

```elisp
(use-package jai-mode
  :vc (:url "https://github.com/matteopolak/jacket" :lisp-dir "editors/emacs" :main-file "jai-mode.el")
  :hook (jai-mode . eglot-ensure))
```

Without `use-package`, run `M-x package-vc-install` with the same URL, or load a checkout:

```elisp
(add-to-list 'load-path "/path/to/jacket/editors/emacs")
(require 'jai-mode)
```

`jailsp` must be on `exec-path`, as `jacket` and `jaic` are after a [normal install](releases.md). To use another binary, set `jai-server-program` (and `jai-server-arguments`).

## What you get

- **Highlighting.** Keywords, types, constants, directives (`#import`, `#run`, ...), notes (`@foo`), polymorphic names (`$T`), numbers with separators and exponents, string escapes, declarations (`name :: (...)`, `Name :: struct`) and here-strings (`#string END ... END`). The word lists between the `GENERATED` markers in `jai-mode.el` come from `editors/lexicon.json`; `node editors/vscode/scripts/build-grammar.ts` rewrites them.
- **Comments.** `//` and nesting `/* */`; `M-;` writes `// `.
- **Indentation.** A line inside brackets is indented one `jai-indent-offset` (4) past the line that opened them; a closing bracket lines up with that line. Strings and comments keep their indentation. Run `jaifmt` (`M-x eglot-format`) for the project's own style.
- **`imenu`.** Types, procedures and `#import`s.
- **Projects.** The nearest `jacket.toml` above a file is the project root, so Eglot starts one server per workspace even outside a Git repository. Otherwise `project.el` decides.

## Eglot

`jai-mode` adds `(jai-mode . jai--eglot-contact)` to `eglot-server-programs`. `M-x eglot` in a Jai buffer starts `jailsp`; `eglot-ensure` on `jai-mode-hook` starts it when a file opens. Hover, completion, go to definition, rename, code actions (including the `jailint` fixes), inlay hints, signature help and formatting use Eglot's usual commands.

- **Diagnostics.** Flymake shows the compiler's errors and the `jailint` findings. Unused code uses `eglot-diagnostic-tag-unnecessary-face`.
- **Semantic tokens.** `jailsp` sends them, and Eglot in Emacs 29 and 30 ignores them, so `jai-mode`'s own highlighting stays in effect. An Emacs or Eglot with semantic-token support draws them on top.
- **Deprecated.** `#deprecated` uses are published with the deprecated tag; Eglot draws them with `eglot-diagnostic-tag-deprecated-face` (struck through by default).

## lsp-mode

When lsp-mode is installed, `jai-mode` registers a `jailsp` client with `lsp-register-client` after lsp-mode loads. lsp-mode is never required.

```elisp
(use-package lsp-mode
  :hook (jai-mode . lsp-deferred))
```

Turn on `lsp-semantic-tokens-enable` to draw `jailsp`'s semantic tokens with lsp-mode's `lsp-face-semhl-*` faces.

## Changing it

**Layout.**

- `jai-mode.el` is the whole package: the generated word lists, the syntax table, `font-lock`, `jai-indent-line`, `imenu-generic-expression`, and the two `with-eval-after-load` registrations (`eglot`, `lsp-mode`).
- `tests/jai-mode-tests.el` holds the ERT tests for activation, highlighting, indentation, `imenu` and the registrations.
- `tests/jai-eglot-tests.el` starts Eglot against a real `jailsp` on `tests/fixtures/project` (`main.jai.in`, copied to `main.jai` so the repository lint skips its deliberate error) and checks hover and a published diagnostic. It reads the server from `JAILSP`.

**Common changes.**

- **A keyword or directive:** change `editors/lexicon.json` (see `crates/jaic-syntax/src/lexicon.rs`) and rerun `node editors/vscode/scripts/build-grammar.ts`; `--check` fails when `jai-mode.el` is stale.
- **A face or a construct:** edit `jai-font-lock-keywords`.
- **Indentation:** `jai-indent-line` follows brackets only. `jai-indent-offset` sets the width.

**Tests.**

```sh
just emacs-test            # builds a debug jailsp, runs everything
just emacs-test --unit     # the ERT tests without the Eglot session
```

Both fail, naming the install, when `emacs` is missing or older than 29. The `emacs-package` job in `ci.yml` installs Emacs from Ubuntu's package archive and runs `just emacs-test`.

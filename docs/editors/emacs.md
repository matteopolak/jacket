# Emacs

`editors/emacs/` is the Emacs package for Jai, for Emacs 29 or newer. Its `jai-mode` takes `.jai` files, highlights and indents them, and registers [`jailsp`](language-server.md) with Eglot, so `M-x eglot` works with nothing to configure.

## Install

The package isn't on MELPA. It lives in a subfolder of the Jacket repository, which `package-vc` can install from if you tell it where to look:

```elisp
(package-vc-install '(jai-mode :url "https://github.com/matteopolak/jacket"
                               :lisp-dir "editors/emacs"
                               :main-file "jai-mode.el"))
(add-hook 'jai-mode-hook #'eglot-ensure)
```

From Emacs 30, `use-package` can say the same thing in one form. The `:vc` keyword doesn't exist in 29:

```elisp
(use-package jai-mode
  :vc (:url "https://github.com/matteopolak/jacket" :lisp-dir "editors/emacs" :main-file "jai-mode.el")
  :hook (jai-mode . eglot-ensure))
```

If you already have a checkout, load it from there instead:

```elisp
(add-to-list 'load-path "/path/to/jacket/editors/emacs")
(require 'jai-mode)
```

`jailsp` must be on `exec-path`, where a [normal install](../tools/install.md) puts it along with `jaic` and `jacket`. To run a different binary, set `jai-server-program`, and `jai-server-arguments` if it needs any.

## Editing

Highlighting covers keywords, types, constants, directives such as `#import` and `#run`, notes, polymorphic names like `$T`, numbers with separators and exponents, string escapes, declarations and here-strings. The word lists between the `GENERATED` markers in `jai-mode.el` come from `editors/lexicon.json`, which `node editors/vscode/scripts/build-grammar.ts` writes into the file.

Indentation is simple on purpose: a line inside brackets goes `jai-indent-offset` columns (4) past the line that opened them, a closing bracket lines up with that line, and strings and comments are left where they are. For your project's actual style, run the formatter with `M-x eglot-format`. Comments are `//` and nesting `/* */`, with `M-;` writing `// `, and `imenu` lists types, procedures and `#import`s.

The project root is the nearest folder above the file with a `jacket.toml`, so each project gets its own server even without a Git repository. With no such file, `project.el` decides.

## Eglot

Hover, completion, go to definition, rename, code actions (the `jailint` fixes among them), inlay hints, signature help and formatting are Eglot's usual commands. Flymake shows the compiler's errors and the lint findings, fades unused code with `eglot-diagnostic-tag-unnecessary-face` and strikes through uses of anything `#deprecated` (`eglot-diagnostic-tag-deprecated-face`).

`jailsp` sends semantic tokens, but the Eglot that comes with Emacs 29 and 30 ignores them, so what you see is `jai-mode`'s own highlighting. A version that supports them draws them on top.

## lsp-mode

If you use lsp-mode, `jai-mode` registers a `jailsp` client once lsp-mode has loaded. It is never required.

```elisp
(use-package lsp-mode
  :hook (jai-mode . lsp-deferred))
```

Set `lsp-semantic-tokens-enable` to draw the server's semantic tokens with the `lsp-face-semhl-*` faces.

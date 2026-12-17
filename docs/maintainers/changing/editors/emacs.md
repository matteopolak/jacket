# Changing Emacs

Notes for changing the code behind [Emacs](../../../editors/emacs.md).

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

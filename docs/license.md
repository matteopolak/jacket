# License

The repository (compiler, language server, wasm build, `stdlib/` and `tools/`) is licensed under the GNU Affero General Public License, version 3 or later (`AGPL-3.0-or-later`). The full text is in `LICENSE`. The parts listed under **Reusable tools** below have other terms.

- **Derivatives stay open.** A modified jaic, or software built from its code, must be distributed under the AGPL with its source and notices.
- **Network use counts.** Running a modified jaic as a service (a hosted compiler or playground) obliges you to offer its source to that service's users.
- **Commercial use is allowed.** The AGPL rules out proprietary forks.
- **Your programs are yours.** `LICENSE-EXCEPTION` is an additional permission under AGPLv3 section 7. It covers `stdlib/`, including `stdlib/prelude/`. Code that the stdlib contributes to a compiled program does not bring the AGPL along, whether it is imported, linked, inlined or produced at compile time. Ship the program under any license. The exception does not cover the compiler, the language server, the formatter or other tools, or the stdlib distributed alone.
- **Your documentation sites are yours.** Section 5 of `LICENSE-EXCEPTION` covers the files `jacket doc` puts in every site: the browser compiler and formatter, scripts, styles, icons and templates. Publish the site under any license, without offering their source. It covers them as Jacket released them, inside such a site: a modified browser compiler, or one used elsewhere, stays under the AGPL. Third-party notices stay with the files.
- **The stdlib can be copied.** `stdlib/` is also licensed under MIT OR Apache-2.0, at your option (`stdlib/LICENSE.md`, with texts in `stdlib/LICENSE-MIT` and `stdlib/LICENSE-APACHE`). A module copied into another project can ship under that project's license, keeping the copyright notice. The texts sit in `stdlib/` because releases ship that folder.
  - Files with their own license, notice or copyright header keep their own terms. These include Unicode data, the SDL controller database, the Noto Sans font under the SIL Open Font License, clang-binding notices and third-party test fixtures.
- **Reusable tools are MIT OR Apache-2.0.** These parts are licensed under MIT OR Apache-2.0, at your option, with the texts beside them:
  - the editor grammars and settings (`editors/lexicon.json`, `editors/vscode/syntaxes/`, the `*language-configuration.json` files, `editors/vscode/snippets/`; `editors/LICENSE.md`);
  - the Neovim plugin (`editors/nvim/LICENSE.md`);
  - the `argdef`, `argdef-derive`, `structeq` and `structeq-derive` crates;
  - `tools/rust-spacing`.

  The rest of the VS Code extension stays AGPL. These parts must not depend on an AGPL crate or file, so that a copy of one stands alone. Every other crate declares the AGPL with `license.workspace = true`.
- **Third-party projects keep their licenses.** The projects in `corpus/upstream/` are fetched for testing only and are not committed. [Third-party material](third-party.md) lists every copied, translated or closely modelled item with its upstream, license and notice.
- **LLVM is compatible.** Its license is `Apache-2.0 WITH LLVM-exception`.

## Changing the license

Changing the license or the exception needs every copyright holder's agreement. If a new directory ships code into compiled programs, add it to `LICENSE-EXCEPTION`, `README.md` and this page.

The license lives in `LICENSE`, `LICENSE-EXCEPTION`, `stdlib/LICENSE.md` (with `stdlib/LICENSE-MIT` and `stdlib/LICENSE-APACHE`), `editors/LICENSE.md`, `editors/nvim/LICENSE.md`, the `license` field of `crates/argdef`, `crates/argdef-derive`, `crates/structeq`, `crates/structeq-derive` and `tools/rust-spacing`, and `[workspace.package]` of the root `Cargo.toml`. Third-party code added to `stdlib/` must bring its own license file, which the MIT and Apache-2.0 grant does not cover, and a row in [third-party.md](third-party.md).

# Documentation

Jacket is a toolchain for the Jai language: the compiler `jaic`, the build tool `jacket`, the language server `jailsp`, the formatter `jaifmt`, the linter `jailint`, and a standard library written in Jai. The API reference is at https://jacket.matteopolak.com.

New to Jai or Jacket? Install it ([install channels](tools/install.md)) and read [the book](book/README.md), which teaches the language and the tools with programs you can run on the page. [Features](features.md) lists everything Jacket supports, with a link to each feature's page.

## Learn

- [The book](book/README.md): from a first program to metaprogramming, testing, benchmarking, dependencies and other targets.

## The language

- [Language reference](language/index.md): one page per topic, each citing the public source of its rules.
- [Compile-time execution](language/compile-time-execution.md), [the compiler interface](language/compiler-interface.md) and [build programs](language/build-system.md).
- Additions of `jaic`: [float constants](extensions/float-locals.md) and [distinct integer types](extensions/distinct-from.md).
- [Code, video and post sources](sources/README.md) that the reference cites.

## Tools

- [`jacket`](tools/jacket.md) and its [`jacket.toml`](tools/jacket.md#jackettoml), [build profiles](tools/build-profiles.md) ([in a metaprogram](extensions/build-profile.md)), the [output folder](tools/output-folder.md), [dependencies](tools/dependencies.md) and the [update notice](tools/update-notice.md).
- [`jaic` command line](tools/cli.md), [diagnostics](tools/diagnostics.md), [stack traces](tools/stack-traces.md), [debugging compile-time code](tools/debugging-compile-time-code.md), [compile-time limits](tools/compile-time-limits.md) and [doc comments](tools/doc-comments.md).
- [`jacket test`](tools/jacket-test.md), [`jacket bench`](tools/jacket-bench.md), [`jacket doc`](tools/jacket-doc.md) and [`jacket migrate`](tools/jacket-migrate.md).
- [`jaifmt`](tools/jaifmt.md) ([settings](tools/jaifmt-rules.md)) and [`jailint`](tools/jailint.md).
- [The playground](tools/playground.md).
- [Install](tools/install.md), [prerequisites](tools/prerequisites.md), [environment variables](tools/environment.md) and [community chat](tools/community-chat.md).
- [Bindings from C headers](tools/bindings-comments.md) and [bundled native libraries](tools/native-libraries.md).

The [command-line reference](reference/tools.md) lists every flag and environment variable, and the [lint rules](reference/lint-rules.md) list every rule. Both are generated from the code by `tools/generators/generate_reference_docs.py`. The docs site's [front page](reference/home.md) is in the same folder.

## Editors

[Editors](editors/README.md) covers the [language server](editors/language-server.md), [VS Code](editors/vscode-extension.md), [Neovim](editors/neovim-plugin.md), [Emacs](editors/emacs.md), [Zed](editors/zed-extension.md), [Helix](editors/other-editors.md), [workspace trust](editors/workspace-trust.md) and [`jacket.toml` in the editor](editors/jacket-toml-in-the-editor.md).

## Targets

[Targets and native builds](targets/README.md) covers [Windows](targets/windows.md), [Android](targets/android.md), [iOS](targets/ios.md), [WebAssembly](targets/wasm-target.md), [embedded boards](targets/embedded.md), [other targets](book/other-targets.md), [toolchain discovery](targets/toolchain-discovery.md), [sanitizers](targets/sanitizers.md), [debug information](targets/debug-info.md) and [debugger visualizers](targets/debugger-visualizers.md).

## Standard library and extensions

- The [API reference](https://jacket.matteopolak.com) documents every module of `stdlib/`.
- [Extensions](extensions/README.md): one page per module that only Jacket has, and [how they are organized](extensions/organization.md).
- [PostgreSQL](postgres/README.md): the client, typed queries, the ORM, schemas and migrations.
- How parts of the standard library behave: [default allocator](stdlib/default-allocator.md), [memory debugger](stdlib/memory-debugger.md), [float conversion](stdlib/float-conversion.md), [MeowHash input safety](stdlib/meow-hash-safety.md), [ICO files](stdlib/ico-files.md), [GetRect default font](stdlib/getrect-default-font.md), [Simp text](stdlib/simp-text.md), [reactive UI](stdlib/ui-reactive.md) and [Android APK signing](stdlib/android-apk-signing.md).

## Examples

- [The game engine](engine.md): a 3D engine and editor in Jai (`examples/engine`), native and in the browser.

## Contributing

[CONTRIBUTING.md](../CONTRIBUTING.md) starts contributors. The [maintainer documentation](maintainers/README.md) covers the compiler's internals, development, testing, CI and releases. [License](license.md) and [third-party material](third-party.md).

# C library bindings

The standard library's foreign declarations are generated. `stdlib/Bindings_Generator` reads a library's public headers with libclang and writes the Jai declarations, and every header comes from a source pinned by version and hash in `tools/bindings/sources.json`. Hand-written code imports the generated module and wraps or renames what it needs. A `#foreign` declaration or a copy of a C struct or constant written by hand under `stdlib/` fails `tools/ci/check_foreign_declarations.py`, which runs with the repository checks and the pre-commit hook.

Never edit a generated file; each one starts with the sources it came from. Change the generator, its options, or the pin, and generate again.

Our own C code, such as the shim a release builds for audio output, is read the same way: put a header in the repository and let a generator module read it, so the C compiler checks the shim against the same declarations.

## The two generators

Libraries that ship with jacket or with the system (POSIX, Windows, macOS, Android, Linux and the like) are modules of `tools/bindings/generator`, which writes into `stdlib/`. Third-party libraries such as SDL, ImGui, FreeType or stb are [recipes](../../tools/recipes.md) under `tools/bindings/recipes`, which build any version on a user's machine. For those, the standard library keeps a small hand-written module over `Extensions/Bindings/<Name>`, and `tools/bindings/default_declarations.py` writes the text for the recipe's default version:

```sh
python3 tools/bindings/default_declarations.py            # every recipe
python3 tools/bindings/default_declarations.py xxhash     # one
python3 tools/bindings/default_declarations.py --check    # fail when a file is stale
```

`python3 tools/ci/recipe_licences.py` reads every file a default version can compile and fails when one asks for a notice that the recipe's `license` and `notices` don't carry (`--all-versions` for every pinned one). Packaging a release checks the files the compilers really read, so a release fails on a notice nobody ships.

CI's `library recipes` job tests the recipes a pull request changes on Linux, Windows and macOS, and daily it tests every version and each upstream's newest unlisted release, printing the `versions` line for those that pass. The build code's tests are `cargo nextest run -p jacket recipe dep_bindings`; the ones that compile a library need `JACKET_TEST_BINDGEN=path/to/jaibindgen` and `--run-ignored all`.

The text is committed under `bindings/any/`, so a checkout, a cross compile and the browser compiler read it with nothing built. A library whose types differ on a system has `declarations/<os>.jai` beside `declarations.jai`, and the command writes the files of the system it runs on. A checkout fills the rest of `bindings/` with `jacket dep fill --out bindings [NAME]`, and `--declarations <TRIPLE>` writes a target's declarations without compiling anything.

`Metal` is read from Apple's metal-cpp headers this way but has no committed text. A checkout that imports it needs `jacket dep fill metal --out bindings` once.

## Regenerating

```sh
just build --release true
python3 tools/bindings/generator/generate.py                    # every module
python3 tools/bindings/generator/generate.py --module Linux     # one
python3 tools/bindings/generator/generate.py --check            # exit 1 when a file is stale
```

The first run downloads the pinned sources into `.work/bindings/`. The generator runs under the release `jaic`, loads the libclang of the pinned LLVM (`DEVELOPER_TOOLS_LLVM_PREFIX` names another install of that version) and never that of Xcode or the system, whose older versions drop macro comments. It formats its output with the checkout's `jaifmt`.

Windows modules are read from the pinned MinGW-w64 headers, and modules that also differ on Windows need `x86_64-w64-mingw32-gcc` on `PATH`. `nvidia_aftermath` reads an SDK that needs an NVIDIA login, so download one of the archives pinned as `nsight_aftermath` and pass it with `--aftermath-sdk`.

CI runs `--check` on macOS when the generator or a declarations file changes, and nightly.

## macOS bindings

The `macOS`, `POSIX` and SDL3 modules read Apple SDKs, so their output depends on one Xcode: the `xcode` version in `.github/pins.json`, which the macOS CI jobs select. The generator refuses any other SDK, including one of the right version whose headers differ from the hash in `sources.json` (`cd tools && python3 -m toolkit.xcode digest [SDK]` prints it). Apple's header comments are not copied into the output.

On a Mac without that Xcode, `--unpinned-sdk`, `--unpinned-ios-sdk` and `--unpinned-ios-simulator-sdk` name an SDK to read instead. The files they write say so and must not be committed. To get the pinned output, run the CI job by hand, download its `macos-bindings` artifact and apply it:

```sh
gh workflow run ci.yml --ref BRANCH -f jobs=bindings-macos -f bindings_patch=true
git apply macos-bindings.patch
```

To move to another Xcode, change `xcode` in `.github/pins.json` and the SDK entries under `host` in `sources.json` (version and hashes), run the job and commit the result with the pins.

Objective-C frameworks are bound only as far as the standard library calls them. A module's entry names the symbols (`only`) and the class methods (`objc_methods`) to write.

## Parts and merged readings

`POSIX` and `Windows` are too large to parse in every program, so each is written as parts, one module for each group of headers, under `stdlib/internal/bindings/posix/` and `stdlib/internal/bindings/windows-api/`. The umbrella module imports them all, and a library module imports only the parts it names, which keeps programs that load it small. `generate.jai` says which header goes to which part, and the generator works out the imports between parts and fails if they form a cycle. A part may hold hand-written files beside the generated ones.

A module that is read for several CPUs or systems is also written once: what every reading declares alike is written plainly, and each difference goes in an `#if CPU` or `#if OS` block.

## What the Windows headers don't say

The headers type most Windows parameters as plain integers. The generator takes from Microsoft's win32metadata which parameters are enums or `BOOL`, and which are optional and so default to `null`. The few places where public Jai code expects another type, name, default or member are listed in `windows-types.json`, `windows-parameters.json` and `windows-members.json` under `tools/bindings/generator`. Every entry there cites the public code that needs it, as `owner/repository, path:line`, and the generator stops on an entry that no longer matches the headers.

## Header comments

C header comments become Markdown through one transform for every library, `stdlib/internal/developer-tools/generator-comment-markdown.jai`. `tools/developer_checks/check_developer_doc_comments.py` checks its exact output, and `tools/bindings/generator/comment_survey.py` counts which comment styles and tags the fetched headers use, which is how to tell what is worth handling.

## Header sources

`tools/bindings/sources.json` pins every upstream source the repository reads: the libraries, the Debian sysroot, MinGW-w64, win32metadata, the Android NDK, the wasi-libc headers and the Apple SDKs, along with the recipes that build the native libraries. Scripts read it through `tools/toolkit/upstream.py`.

An entry holds a `revision` (a tag or commit), an `archive` or single `files` with their hashes, the `license` files that releases ship, and `latest`, which says how to find a newer release. An entry that is only moved by hand has `latest: null` and says why.

```json
"lz4": {
  "repository": "lz4/lz4",
  "revision": "v1.10.0",
  "version": "^v(.+)$",
  "archive": {
    "url": "https://github.com/lz4/lz4/releases/download/{revision}/lz4-{version}.tar.gz",
    "sha256": "5375...",
    "root": "lz4-{version}"
  },
  "files": {"lib/lz4.h": "26b8..."},
  "license": ["lib/LICENSE"],
  "latest": {"git": "https://github.com/lz4/lz4.git", "tag": "^v1\\.\\d+\\.\\d+$"}
}
```

```sh
python3 tools/bindings/sources.py list                # each source and its pinned version
python3 tools/bindings/sources.py check               # which have a newer release; exit 1 if any
python3 tools/bindings/sources.py fetch [SOURCE...]   # fill the cache
python3 tools/bindings/sources.py update [SOURCE...]  # move to the newest release and regenerate
```

`update` prints the declarations that each new release added, removed and changed. Review them, run the module's tests and commit the pin together with the declarations. CI never updates a pin; the scheduled report lists the sources that are behind.

## Adding a library

For a third-party library, write a recipe ([format](../../tools/recipes.md)), which pins its own versions. For a part of a platform, pin its headers in `sources.json`, add the module to `MODULES` in `tools/bindings/generator/generate.py` with the sources it reads, and describe what to bind in `generate.jai`. The generator's options are documented on `Generate_Bindings_Options` in `stdlib/Bindings_Generator`. A test in `stdlib/Bindings_Generator/tests` covers each rule the generator applies to C declarations.

# Assets

`load_asset(path)` loads a file that a program ships with, such as a texture, sound or level, by relative path. It works natively, in `-os wasm` programs and in the browser playground, where the page fetches the file. Usage is in the module's doc comment; this page covers the host protocol.

## Paths and loading

- Only relative paths are accepted: no leading `/`, `..`, empty component, `\`, `:` or NUL, so behaviour is the same everywhere.
- Natively, the file is read from the working directory first, then from next to the executable.
- Without an asset host (no `assets` option, or a WASI command), the module falls back to `read_entire_file`.
- Playground bundles list an example's `assets/` folder in the `"assets"` key of its `<name>.json` index.

## Browser setup

Configure the browser side with `createEngine(bytes, { assets: { base, limit } })`.

In the playground, the module calls the host procedure `jai_asset_fetch`, which suspends the program while the page fetches the file and so needs JSPI. `engine.mjs`:

- resolves the path under `assets.base` and refuses results outside it,
- fetches with `credentials: "same-origin"` and `redirect: "follow"`, so a host that authenticates by cookie or redirects (GitHub Codespaces port forwarding) still serves the files,
- refuses a response whose final URL, after redirects, is on another origin or outside `assets.base`,
- caps the size at `assets.limit` (16 MiB by default).

## Packages

`free_package(*pack)` releases a package read with `Simple_Package`, which has no deinitializer for a `Load_Package`:

```jai
#import "Simple_Package";
#import "Extensions/Assets";

pack: Load_Package;
assert(init_from_file(*pack, "assets.pack"));
free_package(*pack);
```

- It releases the entries and the lookup table, and leaves the package empty.
- For a package read by `init_from_file`, it also releases the file bytes in `package.data`. Bytes handed to `init_from_memory` stay yours; the reader records that it did not allocate them (`owns_data`).
- Entry names and payload views point into `package.data` and dangle after the call.
- The readers in `stdlib/Simple_Package` set `Load_Package.owns_data`. A new reader that allocates `data` must set it.

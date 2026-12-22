# Assets

`Extensions/Assets` loads a file that a program ships with, such as a texture, sound or level, by relative path: from disk natively, and by `fetch` in the browser playground and in `-os wasm` programs on a page that serves assets.

```jai
#import "Basic";
#import "File";
#import "Extensions/Assets";

main :: () {
    write_entire_file("greeting.txt", "hello from disk");

    bytes, ok := load_asset("greeting.txt");
    defer array_free(bytes);
    print("% %\n", ok, cast(string) bytes);

    missing, found := load_asset("no/such/file.png");
    print("% %\n", found, missing.count);

    _, absolute := load_asset("/etc/hosts");
    print("%\n", absolute);
    file_delete("greeting.txt");
}
```

```text
true hello from disk
false 0
false
```

The bytes come from `context.allocator`. Only relative paths are accepted, with no leading `/`, no `..`, empty component, `\`, `:` or NUL, so a program behaves the same everywhere. Natively the path is tried from the working directory first and then next to the executable. Without an asset host, as on a page with no `assets` option or in a WASI command, the module falls back to `read_entire_file`.

## In the browser

The page configures it with `createEngine(bytes, { assets: { base, limit } })`, and the module then calls the host procedure `jai_asset_fetch`, which suspends the program while the page fetches the file and so needs JSPI. `engine.mjs` resolves the path under `assets.base`, refusing results outside it, fetches with `credentials: "same-origin"` and `redirect: "follow"`, so a host that authenticates by cookie or redirects (GitHub Codespaces port forwarding) still works, refuses a response whose final URL is on another origin or outside the base, and caps the size at `assets.limit`, 16 MiB by default. Playground bundles list an example's `assets/` folder in the `"assets"` key of its `<name>.json` index.

## Packages

`free_package(*pack)` releases what reading a package with `Simple_Package` allocated, since a `Load_Package` has no deinitializer: the entries, the lookup table and, for a package read by `init_from_file`, the file's bytes in `package.data`. Bytes you passed to `init_from_memory` stay yours, which the reader records in `owns_data`, and a new reader that allocates `data` has to set it. Entry names and payload views point into `package.data` and dangle afterwards.

```jai fragment
pack: Load_Package;
assert(init_from_file(*pack, "assets.pack"));
free_package(*pack);
```

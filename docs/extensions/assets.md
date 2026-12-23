# Assets

`Extensions/Assets` loads a file that a program ships with, such as a texture, sound or level, by relative path: from disk natively, and by `fetch` in the browser playground and in `-os wasm` programs on a page that serves assets. It only reads; [Storage](storage.md) keeps what a program saves for its user, and [File](file.md) writes files natively.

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

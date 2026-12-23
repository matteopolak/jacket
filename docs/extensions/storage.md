# Storage

`Extensions/Storage` keeps what a program saves for its user, such as settings and save games, as bytes under names. It isn't for the files a program ships with ([Assets](assets.md) reads those) or for turning values into text ([Json](json.md) does that).

The program says its own name, which is the folder its saves go in, so two programs never share saves and renaming the executable loses none:

```jai,skip_on(wasm)
#import "Basic";
Storage :: #import "Extensions/Storage"(NAME = "docs-storage-example");

main :: () {
    text := "volume=7\n";
    saved := Storage.save("settings.txt", cast([] u8) text);
    print("%\n", saved);

    bytes, error := Storage.load("settings.txt");
    defer array_free(bytes);
    print("% %", error, cast(string) bytes);

    names, listed := Storage.list();
    defer Storage.free_names(names);
    print("% %\n", listed, names);

    print("% %\n", Storage.delete("settings.txt"), Storage.delete("settings.txt"));
}
```

```text
NONE
NONE volume=7
NONE ["settings.txt"]
NONE NOT_FOUND
```

`NAME` is required and has to be a folder name: letters, digits, `-`, `_` and `.`, starting with a letter or digit, at most 64 bytes, not ending in `.` and not a Windows device name. Leaving it out, or giving another kind of name, is a compile error.

## Names and errors

`save`, `load`, `delete` and `list` take names that are relative and use `/`, such as `saves/slot-1.json`, and every platform refuses the same ones: what `asset_path_is_relative` of [Assets](assets.md) refuses, and also a `.` component, characters Windows can't have (`< > " | ? *` and control characters), a trailing `.` or space, a Windows device name such as `con` or `nul.txt`, a component over 200 bytes, a name over 1024, and a component that ends like the temporary file of an atomic write. `is_storage_name` asks without saving. Names that differ only in letter case are one save on Windows and macOS and two elsewhere, and macOS alone also reads a composed letter (`é`) and the same letter written with a combining mark as one.

| Error | Meaning |
|---|---|
| `NOT_FOUND` | nothing is saved under the name |
| `BAD_NAME` | the name is refused, or one save would have to be a folder of another (`a` and `a/b`) |
| `FULL` | the disk, the browser's quota or the page's limits have no room |
| `UNAVAILABLE` | there is nowhere to save here |
| `FAILED` | the system refused or failed |

`save` returns an error that you must look at. Nothing falls back to memory: a save that can't be kept says so.

## Where saves are

| Target | Place |
|---|---|
| Linux, macOS, Windows | a folder named `NAME` in the user's settings folder, `config_directory` of [`Extensions/File`](file.md) |
| Android | the app's private files folder, for a program built on [`Extensions/Android_App`](android-app.md) |
| iOS | the app's private settings folder |
| WASI | the folder `$XDG_CONFIG_HOME` or `$HOME/.config` on the file system the command is given |
| Web page | IndexedDB, in the space the page names |

A save writes a new file beside the old one and renames it over, so a reader finds the old bytes or the new. Deleting a save leaves its folders in place, so that another copy of the program saving into one is not disturbed; an empty folder gives way to a save of its name.

## In a web page

A page opts in with `storage`, for the interpreter (`createEngine`) and for a compiled program (`instantiateProgram`), and names the space:

```js
const engine = await createEngine(bytes, { storage: { space: "my-game", limit: 16 * 1024 * 1024, quota: 64 * 1024 * 1024 } });
```

A program reads and writes only the saves of the space the page gives it, under its `NAME`. A page that runs other people's code gives each program its own space: the playground gives an example, the scratch buffer and each shared link's files a space of their own, and each example on a documentation page has one too. `limit` bounds one value (16 MiB by default) and `quota` the values and names of a whole space (64 MiB). The host keeps saves in IndexedDB, which works in workers, and a call suspends the program while the database answers, so it needs JSPI. A page with no `storage`, or a browser that refuses to open IndexedDB, makes every call return `UNAVAILABLE`.

The page procedures are `jai_storage_save`, `_load`, `_delete`, `_list`, `_size` and `_take`, declared in `stdlib/internal/bindings/wasm-host` and answered by `crates/jai-wasm/js/engine.mjs`. `tools/browser/check_storage_browser.ts` checks both kinds of program in a headless Chrome.

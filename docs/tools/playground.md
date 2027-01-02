# The playground

The [playground](https://jacket.matteopolak.com/playground) compiles and runs Jai in your browser. The compiler, interpreter, formatter, language server and standard library all run there as WebAssembly, so `#import "Basic"` works and your code never leaves your machine. The Run buttons in the [book](../book/README.md) and on API pages use the same engine, and every site built by [`jacket doc`](jacket-doc.md) has a playground of its own.

## Using it

The Examples menu loads a workspace of one or more files, and the Files panel adds, renames and deletes files and folders. Run compiles and runs the program, and Format runs [`jaifmt`](jaifmt.md). Diagnostics, hover and completion come from the [language server](../editors/language-server.md), and definitions in the standard library open read-only. You can also set the arguments, the standard input, the step limit (20 million to 20 billion), and the indent width and brace style that Format uses.

The address holds the files and these options, so copying it shares the program, and the last program you worked on is restored when you open the page without one.

## What a program can do

A program runs under the interpreter with WebAssembly as its target (`OS == .WASM`). It can read its own workspace and the standard library, and the files it writes are kept in memory for that run. There is no real clock, so time advances a microsecond per call and sleeping returns at once. Threads take turns on a single host thread, so a busy wait has to poll with an atomic read, `pause` or `sched_yield`. A program that exceeds the step limit stops with "execution budget exhausted".

Processes, sockets, native windows and native libraries do not exist there, and calling a foreign procedure that the page does not provide fails with ``foreign procedure `x` is not available here``. Four things reach outside:

- [`load_asset`](../extensions/assets.md) fetches files over the network.
- The [HTTP client](../extensions/http-client.md#in-a-web-page) can ask servers that allow this site, without cookies, authentication or a referrer.
- [`Extensions/Storage`](../extensions/storage.md) saves in the browser's IndexedDB.
- [WebGPU](../extensions/webgpu.md) programs draw on the page's canvas.

Saved data stays with the code: each example has its own, as does the scratch buffer, and a shared link's data belongs to the files in the link, so no link can read another program's.

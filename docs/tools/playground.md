# The playground

The [playground](https://jacket.matteopolak.com/playground) compiles and runs Jai in your browser. The compiler, interpreter, formatter and language server are all there as WebAssembly, along with the whole standard library, so `#import "Basic"` works and your code never leaves your machine. The documentation site runs on the same engine, which is what the Run button on a doc comment's or [book](../book/README.md) example uses.

## What a program can do

A program runs under the interpreter with WebAssembly as its target (`OS == .WASM`). It can read its own workspace and the standard library, and the files it writes are kept in memory for that run. There's no real clock, so time advances a microsecond per call and sleeping returns at once. Threads take turns on a single host thread, which means a busy wait has to poll with an atomic read, `pause` or `sched_yield`, and a step budget stops a program that runs too long before it can freeze the page.

Processes, sockets, native windows and native libraries don't exist there, and calling a foreign procedure that the page doesn't provide fails with ``foreign procedure `x` is not available here``. Four things reach outside: [`load_asset`](../extensions/assets.md) fetches files over the network, the [Http client](../extensions/http-client.md#in-a-web-page) asks servers that allow this site, without cookies, authentication or a referrer, [`Extensions/Storage`](../extensions/storage.md) saves in the browser's IndexedDB, and [WebGPU](../extensions/webgpu.md) programs draw on the page's canvas. What is saved stays with the code: each example has its own saves, so does the scratch buffer, and a shared link's saves belong to the files in the link, so no link reads another program's.

The Format button runs [`jaifmt`](jaifmt.md), and diagnostics, hover, completion and the rest come from the [language server](../editors/language-server.md).

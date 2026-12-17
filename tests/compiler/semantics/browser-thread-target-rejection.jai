// Deliberate public-module rejection: reviewed Thread is not a browser WASM API.
#import "Thread"; // jailint: allow(unused_import) the import itself is what the target rejects

main :: () {}
// Ours: which standard modules jaic accepts on the browser (WASM) target

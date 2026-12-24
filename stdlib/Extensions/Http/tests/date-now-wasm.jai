// test: compile_fail only(.WASM)
Http :: #import "Extensions/Http";

// Reviewed native adapter only; a WASM request must diagnose the missing export.
main :: () {
    cache: Http.Date_Cache;
    text := Http.http_date_now(*cache); // jailint: allow(unused_variable) the call itself is what must be diagnosed
}

//= stderr
//| date-now-wasm.jai:7:18: error[unknown-module-member]: module `Extensions/Http` has no exported member `http_date_now`
//|         text := Http.http_date_now(*cache); // jailint: allow(unused_variable) the call itself is what must be diagnosed
//|                      ^^^^^^^^^^^^^
//| help: a member with a similar name exists: `http_date`
//| help: `http_date_now` is declared in the `Extensions/Http` module for Linux, Windows, macOS, iOS and Android only
//|

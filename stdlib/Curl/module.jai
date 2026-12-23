// Bindings for the system libcurl, the C library for URL transfers (HTTP, SMTP, FTP and many more).
//
// This module is the C API as it stands: `curl_easy_init`, `curl_easy_setopt`, `curl_easy_perform` and the rest keep their
// C names, arguments and results, with `CURLcode` and the option enums as Jai enums. Nothing is wrapped, so the C rules
// apply: a handle from `curl_easy_init` is released with `curl_easy_cleanup`, strings handed to libcurl must be
// NUL-terminated (`temp_c_string`), `curl_global_init` runs once per program before the first handle is made, and
// every transfer function blocks until the transfer is over unless the multi interface is used. Failure is a `CURLcode`
// other than `.OK`, and `curl_easy_strerror` turns it into text. The libcurl shared library has to be installed on the
// machine that runs the program; it is not part of the toolchain. `Mail` is built on this module, and `Extensions/Http`
// is the HTTP client that needs no C library.
//
// ```jai,no_run
// curl_global_init(0);
//
// easy := curl_easy_init();
// assert(easy != null);
// defer curl_easy_cleanup(easy);
//
// curl_easy_setopt(easy, .URL, temp_c_string("https://example.com/"));
// code := curl_easy_perform(easy);
//
// if code != .OK print("transfer failed: %\n", to_string(curl_easy_strerror(code)));
// ```

// test: skip_on(.WASM, reason = "binds the system libcurl, which has no wasm build")

#module_parameters()(
    // Accepted so a program that asks for the system libcurl on Linux compiles. This module links the system libcurl on every
    // platform, so the value changes nothing.
    // Sources: [@yasinkaraaslan/sdk.jai, sdk.jai:3499], [@giopat/kiwix-syncher, main.jai:155], [@maladroitthief/advent-of-code, 2025/main.jai:4]
    LINUX_USE_SYSTEM_LIBRARY := false
);

// The declarations are the recipe's. `Mail` imports them by the same path, so a project's own `Curl` module never
// reaches the library's code.
using Declarations :: #import "Extensions/Bindings/Curl";

// The check of native libraries reads this note: libcurl comes from the machine that runs the program.
#scope_file
curl_system :: #library,system "curl"; @native(external)

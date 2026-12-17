# Changing Tls

Notes for changing the code behind [Tls](../../../extensions/tls.md).

- Explicit-parameter EC keys, which LibreSSL writes, are handled by a patch to mbedTLS's `pkparse.c` (`prepare_mbedtls_pkparse` in `tools/native_libs/build_native_libs.py`). The patch fails loudly if an mbedTLS pin bump moves the code; recheck it then.
- Another mbedTLS function: declare it in `bindings.jai` (opaque `*void` objects). A `static inline` function or struct field goes through `tools/native_libs/mbedtls/jai_mbedtls.c`.
- SNI selection, tickets, OCSP stapling and resumption: `build_server` and `build_client` in `config.jai`. `sni_callback` in `stream.jai` already sees the name first. ALPN-to-protocol choice for HTTP is `choose_protocol` in `Http/server.jai`.
- Library options (suites, record sizes, versions): edit the config header, then run `PYTHONPATH=tools python3 tools/native_libs/build_native_libs.py mbedtls`.
- Tests are in `stdlib/Extensions/Tls/tests/`. `tls.jai` runs per backend natively and under `-interp`. `interop.jai` talks to `openssl s_client` and `s_server`, and is skipped without OpenSSL 3 or on Windows.
- Test certificates are string constants in `tests/fixtures/certs.jai`, regenerated with `fixtures/make_certs.sh`. They are valid 2020 to 2120 and for tests only.

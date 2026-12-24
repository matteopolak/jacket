# GameNetworkingSockets, protobuf-lite and libsodium recipes: draft notes

## To put in the tree

- `recipes/*` into `tools/bindings/recipes/` (folders and `tests/` as laid out here).
- `tools/bindings/check_gns_protos.py` into `tools/bindings/`.
- `integration/shipped.rs.entries` into `crates/jacket/src/recipe/shipped.rs`.
- `integration/recipe_tests.py.patch`: GameNetworkingSockets' headers name no version.
- `third-party.md.rows` and `recipes.md.paragraphs` into `docs/`.
- Nothing runs the check script in CI yet.

## Differs from what was decided

- The `.pb` files are files beside the recipe, not a patch: `recipe/patch.rs` reads the file it changes,
  so a patch cannot create one. They add about 1 MB to the jacket executable.
- On Windows the GameNetworkingSockets recipe also compiles protobuf's lite units (from `@protobuf-lite`).
  The generated code reads data of protobuf (`fixed_address_empty_string`), which crosses a DLL only
  through `__declspec(dllimport)`; marking that would break the static link. So GNS's Windows libraries
  hold protobuf, whose licence is shipped in `Protobuf_Lite`'s folder and not in GNS's.
  Not tried: a program linking both static libraries on Windows.
- `GOOGLE_PROTOBUF_NO_RTTI` and LITE_RUNTIME: lite has no `DebugString`, so the patch prints the type name
  in four log lines of `steamnetworkingsockets_p2p.cpp`.

## Checked

- The three source hashes are of the archives at the recipes' URLs.
- Both patches apply with `git apply`; the `.pb` files are protoc 21.12's from the patched protos, and the
  check script passes on them and fails on a changed one.
- `recipe_licences.check` (on a copy of `tools/`) finds nothing uncovered in the three.
- The three modules generate for Linux x64 with `target/debug/jaibindgen`, and the three test programs
  type-check, also with `-no_dce`. This used libclang 18 and a hand-written request like `build.rs`'s, not
  `jacket dep sync`.
- The C functions the GNS and libsodium modules name have a definition in the source (a text search,
  which does not evaluate `#if`).

## Not verified: nothing was compiled, linked or run

- Recipe parsing by jacket itself (only as TOML), and the `recipe` cargo tests.
- Every compile. In particular:
  - GNS against protobuf-lite (the reading for full-runtime uses was by search).
  - `-std=gnu++17` and `-fthreadsafe-statics` after the builder's `-std=c++14 -fno-threadsafe-statics`.
  - libsodium with these defines instead of `configure`'s: all 141 units on each system, and that
    `crypto_aead_aes256gcm_is_available()` is 1. Without `-DHAVE_AVX_ASM` on `runtime.c` it would be 0 on x86.
    Speed differs from upstream's, which has assembly for salsa20 and curve25519.
  - protobuf-lite with no `config.h`.
- Exports: the `.so` and `.dylib` link with `-Bsymbolic` and the export list, and whether each name the
  module takes from the inline unit is exported. The prefixes were checked against the Linux mangled names only.
- protobuf-lite's DLL export list by name (`google`, `protobuf_lite_`), which may be large.
- Windows (MSVC) and macOS in full, and arm64. The modules were generated for Linux x64 only, so
  `omit-functions` and layout asserts are untried elsewhere.
- That `bindings/` filled with all recipes defines no symbol twice (`recipe_tests.py --filled`):
  GNS's SHA-1 (`SHA1Init` and such) and libsodium's names are the ones to watch.
- The test programs at run time: the socket pair over loopback, and `GameNetworkingSockets_Kill`.
- The `--new` job: the tag patterns (`{version}-RELEASE`, `v{version}`) against the repositories' tags.
  protobuf's newer tags need Abseil, so `--new` will report a release this recipe cannot build.

## Limits

- arm64 without the AES extensions (Raspberry Pi 4) asserts when a connection is encrypted. GNS's CMake
  refuses libsodium on all non-x86 CPUs; libsodium 1.0.19 and newer has an Arm AES-256-GCM, so the recipe
  takes `>=1.0.19`.
- The `operator` methods of `CSteamID`, `CGameID`, `SteamNetworkingIPAddr` and `SteamNetworkingIdentity`
  are left out (the generator cannot write them), as are the game server accessors and the custom allocator.
- Built without WebRTC and without Steam's relay (SDR); ICE is GNS's own client.

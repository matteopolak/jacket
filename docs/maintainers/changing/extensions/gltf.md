# Changing Gltf

Notes for changing the code behind [Gltf](../../../extensions/gltf.md).

- Add core fields in `types.jai`, reference and layout rules in `validate.jai`, and binary interpretation in `accessor.jai`.
- Preserve validation order: storage precedes accessor reads, which precede graph and semantic checks.
- `schema.jai` handles constraints that cannot survive typed defaults.
- Keep regression fixtures in `tests/`. Do not weaken the invalid-fixture expectation to hide missing checks.
- Add a new extension by declaring a struct with `@json` notes in `extensions.jai`. The defaults and names come from the Khronos extension text.
- Dependencies are `Extensions/Json`, `Base64`, `Hash_Table`, `Basic`, `String`, `Extensions/Linear` (also its scalar functions), `Extensions/Image` and, off wasm, `File`. The Unix file resolver uses the repository's POSIX bindings.

### Verification

Fetch the pinned Khronos sample archive and core validator fixtures through the portable data workflow:

```sh
PYTHONPATH=tools python3 tools/portable/build_portable.py data
PYTHONPATH=tools python3 tools/conformance/gltf/fetch.py --samples
jacket test --path stdlib/Extensions/Gltf --needs gltf_samples
jacket test --path stdlib/Extensions/Gltf --interp
jailint -D warnings stdlib/Extensions/Gltf/*.jai
jaifmt stdlib/Extensions/Gltf
```

- `tools/conformance/gltf/fetch.py` uses SHA-256-pinned archives and a gitignored download cache. Generated fixtures go under `target/gltf-conformance`, or `JACKET_OUTPUT_DIR/gltf-conformance`. Missing fixtures fail with the command that fetches them.
- The portable data command fetches only the validator fixtures. The sample models are a 1.1 GB download, fetched with `--samples` and tested only under `--needs gltf_samples`. CI does both in one Linux leg (`gltf_samples` in `tools/ci/ci_changes.py`).
- The sample test checks both `glTF` and `glTF-Binary` variants. It skips three: both `SheenWoodLeatherSofa` variants (WebP image sources) and `MeshoptCubeTest/glTF` (quantized attributes). Their extensions are not interpreted. There are no expected core failures.
- The same test decodes every typed material extension the samples use and fails if one does not decode.
- The sample test runs natively only (`@only(.NATIVE)`). The interpreter runs the focused tests.
- The validator test requires rejection of every core fixture whose pinned report contains errors. Extension-specific validator fixtures are not checked.
- Tests that read files (`tests/files.jai`, `tests/conformance.jai`) are skipped on wasm. The rest run under `jacket test --interp -- -os=wasm`.

Run `jacket bench --path stdlib/Extensions/Gltf` to measure loading the pinned BoxTextured JSON asset, including its external buffer and PNG image. The benchmark reports JSON input throughput and includes resource IO, validation and freeing. The development cross-check uses Khronos's `gltf-validator` npm package through `npx`. It is not a runtime or CI dependency.

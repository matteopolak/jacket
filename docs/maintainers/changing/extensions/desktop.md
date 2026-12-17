# Changing Desktop

Notes for changing the code behind [Desktop](../../../extensions/desktop.md).

- Platform code lives in `cocoa*.jai` and `windows*.jai`. `module.jai` holds the shared types and the Linux stubs, and `events.jai` the pump and composition queue. A new platform needs `create_native_menu`, `destroy_native_menu`, `native_file_dialog` and the text hooks behind the same signatures.
- Keep the module self-contained. It may not add public API to `Input`, `Window_Creation` or other non-Extensions modules. It hooks in from outside instead.
- `Native_Menu`'s fields are platform handles. Callers only pass the pointer around.
- Menu strings are borrowed only while `create_native_menu` runs.

Tests:

```sh
(cd stdlib/Extensions/Desktop && jacket test -j 3)
```

`tests/` covers menu validation and installation, the composition queue and Windows IMM32 decoding. The menu and IME tests need a desktop session; real input methods and native menu appearance cannot be checked headlessly. `stdlib/Extensions/UI/tests/native-menus.jai` and `composition.jai` cover the UI routing with synthetic events.

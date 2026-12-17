# Import library fixtures

Import-library metadata for `provider.def`; they are not DLLs. Regenerate with:

```def
LIBRARY independently_named_42.dll
EXPORTS
    ordinary_entry
```

```sh
llvm-dlltool -m i386:x86-64 -d provider.def -l ms-x64.lib
llvm-dlltool -m arm64 -d provider.def -l ms-arm64.lib
x86_64-w64-mingw32-dlltool -m i386:x86-64 -d provider.def -l gnu-x64.a
```

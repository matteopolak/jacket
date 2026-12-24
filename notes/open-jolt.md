# Jolt Physics and ozz-animation

Paused until the next release.

## What works

- The C++ generator fixes on this branch, each with a test.
- The ozz-animation 0.17.0 recipe: its test loads the sample skeleton and animation and samples a pose on Linux x64. It builds to about 0.8 MB static, 0.5 MB shared and 0.3 MB of declarations.
- Jolt 5.7.0 bindings generate from the draft recipe in `notes/jolt.toml`.

## What is left

- ozz: real runs on Linux arm64, Windows x64 and macOS.
- Jolt: building its library. It failed to compile as C++14; the draft now sets C++17, which has not been tried.
- Jolt: the test (a stack of boxes on a floor, with a contact callback in Jai), the recipe list, the licence table, the docs, the changelog and the other systems.

## Generator gaps

- A virtual method that cannot be written still drops its whole record when it has no by-value wrapper (`binding_struct_body` in `binding-declaration-emission.jai`). No reduced case needs it yet.
- Jolt's headers still report many omissions: template specializations, `operator new[]` and `operator delete[]`, and initializers with no Jai form.
- Records with template or multiple bases are opaque bytes, so a `BoxShape` pointer needs a cast to `Shape`.
- Caller-owned Jolt shapes need `SetEmbedded` from `RefTarget<Shape>`, a class template. Check that it is bound.
- Operators, `IArchive`'s `>>` and vector parameters of C libraries are not bound. A vtable slot that passes a vector is untyped.

# Open: Assimp, Steam Audio, Slang, GameNetworkingSockets

- Assimp: full licence check (`--fill`) not repeated after adding the notices it asked for.
- Assimp: run on Linux arm64, Windows x64 and macOS, and the recipe test runner's own run; not done.
- Assimp: clashes between its static library's symbols and other recipes' (`--filled`), not checked.
- Assimp: compressed size in a release archive, not measured (unpacked on Linux x64: 91 MB).
- Steam Audio: run on Linux arm64, Windows x64 and macOS; its static library against other recipes (`--filled`); not done.
- Steam Audio: Intel IPP, Embree, Radeon Rays, TrueAudio Next and MinGW targets are left out.
- Nix: `recipe-sources.nix` cannot fetch a source pinned as `files`, which `gl` and `steam-audio` use.
- Assimp: Draco-compressed glTF, VRML (converter is GPL) and Cinema 4D (needs Maxon's SDK) are left out.
- Assimp: not yet sent to review.
- Slang, GameNetworkingSockets: drafts only, nothing built.

# Paused until the next release: Assimp, Steam Audio, Slang, GameNetworkingSockets

## Works

| Recipe | Linux x64 | Linux arm64 | Windows x64 | macOS |
| --- | --- | --- | --- | --- |
| Assimp | passes | passed before the last commit; not run since | not passing yet | not run |
| Steam Audio | passes | passes | passes | not run |
| Slang | draft, nothing built | | | |
| GameNetworkingSockets | draft, type-checked only | | | |

Assimp on Windows x64 failed twice: `/utf-8` (fixed), then the 20-minute command limit. The last commit
compiles the source once instead of twice for that; it has run on Linux x64 only.

## Left

- Review of the Assimp and Steam Audio commits.
- Assimp: run the final recipe on Linux arm64, Windows x64 and macOS.
- Steam Audio: run on macOS.
- Both: clashes of their static libraries' symbols with other recipes' (`--filled`), not checked.
- Assimp: full licence check (`--fill`) not repeated after adding the notices it asked for.
- Assimp: compressed size in a release archive, not measured (unpacked on Linux x64 before the last commit:
  about 91 MB).
- Assimp leaves out Draco-compressed glTF, VRML (converter is GPL) and Cinema 4D (needs Maxon's SDK).
- Steam Audio leaves out Intel IPP, Embree, Radeon Rays, TrueAudio Next and MinGW targets.
- Take current `next`: the Nix fix for sources pinned as `files` (`gl`, `steam-audio`) is there.
- Slang, GameNetworkingSockets: drafts in `notes/drafts/`, each with its own `NOTES.md`.

## Decisions

- 1a: `[build.prebuilt]` gets an optional `static` and extra runtime files under their own names; the package
  check must find them and their licences. Needed for Slang; not implemented.
- 2a: the CIPIC HRTF's request for a written acknowledgment is stated in `docs/third-party.md` and
  `docs/tools/recipes.md`. Done.
- 3a: GameNetworkingSockets' generated protobuf files stay beside the recipe, with a check that regenerates
  and compares. They are compiled into the `jacket` executable, which cannot read recipe files from a share
  folder. In the draft.
- On Arm without AES, an encrypted connection must be refused with a clear error, never an assert. If libsodium
  offers no other way, the doc page says so. Not implemented: the draft still asserts.

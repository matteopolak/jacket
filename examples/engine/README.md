# Jacket Engine

A 3D game engine and editor written in Jai and built with jaic. It renders through WebGPU, so the same game
runs natively and in the browser. Everything in it is written here: physics, networking, animation, audio
mixing and the editor UI. It is also a large program for benchmarking the compiler and the language server.

```jai
#import,dir "../../modules/Engine";
#import,dir "../../modules/Engine_Math";

main :: () {
    if !run_game(.{ title = "Hello, engine" }, (game: *Game) {
        spawn_camera(game, .{ 0, 2.5, 6 }, look_at = .{ 0, 0.5, 0 });
        spawn_sun(game);
        spawn_shape(game, .PLANE);
        box := spawn_shape(game, .BOX, .{ 0, 0.5, 0 }, color = .{ 0.85, 0.2, 0.2, 1 });
        add(*game.world, box, Spin.{ speed = 1 });
    }) exit(1);
}
```

## Run it

The window-system libraries come from `tools/native_libs/build_native_libs.py` and wgpu-native from `tools/bindings/fetch_wgpu_native.py`.
`JAIC_NATIVE_LIBS` must point at them.

| What | How |
| --- | --- |
| The tests (headless, no window) | `cd examples/engine && jacket test` |
| The smallest game | `cd games/hello && jaic main.jai -exe hello && ./hello` |
| Particles | `cd games/particles_demo && jaic main.jai -exe particles_demo && ./particles_demo` |
| The editor (opens the showcase project) | `cd editor && jaic main.jai -exe editor && ./editor` |
| The showcase game | `cd games/showcase && jaic build.jai && ./showcase` |
| A scripted game | `cd games/scripted_demo && jaic build.jai && ./scripted_demo`; to edit it, `cd editor && jaic build.jai - ../games/scripted_demo editor && ./editor --project ../games/scripted_demo` |
| Editor plugins | files in a project's `editor/` folder (`games/showcase/editor` has four); `cd editor && jaic build.jai - ../games/showcase editor && ./editor --project ../games/showcase` builds them in, and `--hot-reload` swaps them as you edit; see [Editor extensions](../../docs/engine.md#editor-extensions) |
| Hot reload | `cd editor && jaic main.jai -exe editor && ./editor --project ../games/scripted_demo --hot-reload` |
| Multiplayer | `cd games/arena`, build `main.jai` and `server.jai`, then `./arena-server` and `./arena --join 127.0.0.1:7777` (or just `./arena` to host and play) |
| In the browser | `cd games/web_demo && jacket build --target web main.jai`, then serve `target/out/web/debug` over http; see [docs/engine.md](../../docs/engine.md#in-the-browser) |
| glTF samples | `python3 tools/fetch_samples.py` (CC0 models, pinned by sha256) |

Each program folder (`editor` and every game) has a `jacket.toml` naming its entry, so `jacket build` and `jacket run` inside
it build that program. Format and lint settings come from `examples/jacket.toml`. The language server finds every
program when the folder opens and checks a file under `modules/` inside a program that imports it, so types and hovers
work there.

## Layout

- `modules/Engine`: the game loop, the ECS, assets, input, the renderer, animation, audio, the profiler and the platform.
- `modules/Engine_Math`: vectors, quaternions and matrices.
- `modules/Physics` and `modules/Physics2D`: deterministic rigid-body physics in plain Jai.
- `modules/Net`: multiplayer with an authoritative server, prediction and replication.
- `editor`: the editor.
- `modules/Script_Build`: builds a program with a project's scripts.
- `games`: `hello`, `web_demo` (assets, sound and keys in the browser), `net_minimal` (multiplayer in about 50 lines),
  `arena` (a multiplayer sample), `scripted_demo` (a game written as scripts) and `showcase` (a project with a scene for
  each part of the engine).
- `web`: the page that compiles a game in the browser and runs it. `jacket build --target web` makes a page of its own.
- `tools`: `web_smoke.mjs` runs a built web site in headless Chromium.
- `tests`: the test suite.

How it fits together: [docs/engine.md](../../docs/engine.md).

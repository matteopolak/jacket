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

![The editor with the showcase project open](games/showcase/screenshots/editor.png)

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
| Editor plugins | files in a project's `editor/` folder (`games/showcase/editor` has four); `cd editor && jaic build.jai - ../games/showcase editor && ./editor --project ../games/showcase` builds them in, and `--hot-reload` swaps them as you edit; see [Editor extensions](#editor-extensions) |
| Hot reload | `cd editor && jaic main.jai -exe editor && ./editor --project ../games/scripted_demo --hot-reload` |
| Multiplayer | `cd games/arena`, build `main.jai` and `server.jai`, then `./arena-server` and `./arena --join 127.0.0.1:7777` (or just `./arena` to host and play) |
| In the browser | `cd games/web_demo && jacket build --target web main.jai`, then serve `target/out/web/debug` over http; see [In the browser](#in-the-browser) |
| glTF samples | `python3 tools/fetch_samples.py` (CC0 models, pinned by sha256) |

Each program folder (`editor` and every game) has a `jacket.toml` naming its entry, so `jacket build` and `jacket run` inside
it build that program. Format and lint settings come from `examples/jacket.toml`. The language server finds every
program when the folder opens and checks a file under `modules/` inside a program that imports it, so types and hovers
work there.

## Layout

- `modules/Engine`: the game loop, the ECS, assets, input, the renderer, animation, audio, the profiler and the platform.
- `modules/Engine_Math`: vectors, quaternions and matrices.
- `modules/Physics` and `modules/Physics2D`: deterministic rigid-body physics in plain Jai.
- `modules/Navigation`: navmesh baking, path queries and a crowd of agents with local avoidance, in plain Jai.
- `modules/Net`: multiplayer with an authoritative server, prediction and replication.
- `editor`: the editor.
- `modules/Script_Build`: builds a program with a project's scripts.
- `games`: `hello`, `web_demo` (assets, sound and keys in the browser), `net_minimal` (multiplayer in about 50 lines),
  `arena` (a multiplayer sample), `scripted_demo` (a game written as scripts) and `showcase` (a project with a scene for
  each part of the engine).
- `web`: the page that compiles a game in the browser and runs it. `jacket build --target web` makes a page of its own.
- `tools`: `web_smoke.mjs` runs a built web site in headless Chromium.
- `tests`: the test suite.

The engine imports only this repository's stdlib and its Extensions. It uses `WebGPU`, `UI`, `Desktop`, `Gltf`,
`Image`, `Json`, `Toml`, `Audio`, `Protobuf`, `Io`, `Udp`, `Http` (and through it `Tls`), `WebSocket`, `Uuid`, `Time`,
`Ease`, `Noise`, `Linear` (every vector, quaternion and matrix), `Geometry` (boxes, rays and frustums), `Color`
(every colour), `Pack`, `Allocators`, `SIMD` and `System`.

## Tests

`jacket test` in `examples/engine` runs them. No test opens a window: rendering tests draw into textures and read the
pixels back.

The test that plays a game through the system's audio output needs an output device, so it runs only with
`jacket test --needs audio_device`. The tests that draw with a real font run with `--needs test_font`: they read
the font at `JAIC_TEST_FONT_PATH`, else DejaVu Sans where Linux keeps it. CI points it at the pinned DejaVu Sans that
`python3 tools/conformance/font/fetch.py` unpacks and prints. The tests that render (scenes, particles,
editor thumbnails) need a WebGPU adapter, so they run only with `--needs gpu` and fail, not pass, when there is none.
CI passes it on Linux (Mesa's lavapipe) and Windows (WARP).

The pictures here and in the showcase's README are drawn offscreen, with a GPU adapter (lavapipe will do)
and no window. `examples/engine/games/showcase/tools/build_screenshots.jai` builds the program that draws each scene,
and `examples/engine/editor/tools/build_screenshot.jai` the one that draws the editor with a project open. The
showcase's README has the commands.

## Multiplayer

From `examples/engine/games/arena`, build `main.jai` (`-exe arena`) and `server.jai` (`-exe arena-server`). Then:

- `./arena` hosts a game and plays in it. Others join with `./arena --join HOST:7777`.
- `./arena-server` runs a headless dedicated server. With `--ws` it serves WebSocket at `ws://HOST:7777/net`, which is
  what the browser build joins.

`games/net_minimal` is the same idea in about 50 lines. `net_minimal --server` serves, and `net_minimal HOST:7777`
joins.

## In the browser

`jacket build --target web` compiles a game to WebAssembly and writes a site that runs it on a canvas through
WebGPU, with nothing compiled in the browser. It needs a browser with WebGPU and WebAssembly JSPI. The module is
32-bit; `--target web64` builds a Memory64 one instead (Chrome 137 or later).

```bash
cd examples/engine/games/web_demo
jacket build --target web main.jai
npx serve target/out/web/debug
```

A game built with its scripts builds from its build file the same way: `jacket build --target web build.jai` in
`games/showcase` or `games/scripted_demo`. The build file's program gets the web target, and `Script_Build` writes it to
the folder the command gave (`-output_path`, `-intermediate_path`).

Then open `http://localhost:8000`. The platform layer is the same code the desktop uses (`platform.jai`); only the
calls under it differ, and the page answers them:

| Part | Natively | In the page |
| --- | --- | --- |
| Window and GPU | `Window_Creation`, wgpu-native | the canvas, `navigator.gpu` (`webgpu_host.mjs`) |
| Input | window events | keyboard, mouse and wheel events on the canvas (`canvas_input.mjs`) |
| Timing | the OS clock | WASI's clock, which is `performance.now()`; frames come from `requestAnimationFrame` |
| Sound | the system's audio | WebAudio, started at the first click or key (`audio_host.mjs`) |
| Files | the file system | `fetch` from the site's `assets/` folder (`Extensions/Assets`, through `read_game_file`) |
| Multiplayer | UDP | WebSocket (`websocket_host.mjs`) |

The game's `assets/` folder (the project's, else the one beside `main.jai`) is copied into the site, so
`load_texture`, `load_sound`, `load_gltf`, `load_scene_file` and prefabs take the same paths as on the desktop (set
`asset_root = "assets"` as `games/web_demo` does). A file is fetched when the game asks for it, so writing files
(saving a scene) does not work in the page.

The WebGPU bindings are read from `webgpu.h` for wasm32 as well, and the host reads the struct layouts for the
program's pointer width, so every game builds both ways. To check a built site in headless Chromium (it has a
software GPU, so frames are slow; Playwright is needed):

```bash
node examples/engine/tools/web_smoke.mjs --site examples/engine/games/web_demo/target/out/web/debug --press Space --audio --expect "texture loaded"
```

It checks that the page starts, draws, asks for frames, plays sound and passes keys, and `--png` saves a frame.

To run the whole compiler in the page instead, so a game's source is compiled there, stage it with the playground's
engine:

```bash
python3 tools/browser/build_scripting_wasm.py --release --output target/web-bundle
```

```bash
python3 examples/engine/tools/web_stage.py --bundle target/web-bundle --game games/hello/main.jai --out target/engine-web
```

```bash
npx serve target/engine-web
```

What the browser builds cannot do yet:

- Threads, so jobs run on one core.
- UDP, so multiplayer uses WebSocket, and a browser cannot host.
- Native windows, so the editor's detachable panes and the editor itself are native only.
- File watching, so hot reload is native only.

## The frame

`run_game` makes a `Game` and ticks it until it quits. Each tick runs systems by stage:

1. `PRE_UPDATE`: input and network receive.
2. `FIXED_UPDATE`, zero or more times at the fixed rate: gameplay and physics.
3. `UPDATE`, once with the frame's delta time.
4. The scene graph updates world matrices.
5. `POST_UPDATE`: cameras, audio, network send.
6. `RENDER`.

With a window, `open_platform` adds the window or browser canvas, the GPU, the renderer and the audio device. Without
one (`window = false`) the game is headless, which is how the tests and the dedicated server run. The editor drives
the same `tick` and decides whether the simulation stages play, pause or step.

Frames are paced without any setup. With `vsync` (the default) a frame waits for the display. `max_fps` caps the rate,
and `background_fps` (10 by default) takes over while the window is out of focus or minimised. A minimised window
never spins. `set_vsync` changes vsync while the game runs.

## Controllers

A window's game reads the first controller on Linux; a headless one asks with `attach_gamepad`. SDL2 is loaded while
the game runs (`libSDL2-2.0.so.0`), and a warning says so when it is missing. Windows, macOS and the browser have no
controller input yet.

- Buttons are keys (`PAD_A`, `PAD_START`, `PAD_LEFT_SHOULDER`), so `key_pressed` and `bind` work with them.
- `game.input.pad` has the sticks and triggers. Sticks have a dead zone.
- `wasd` includes the left stick.
- A pad can be plugged in or pulled out while the game runs. Its buttons are let go when it goes or the game loses
  focus.
- `rumble(game, low, high, seconds)` returns false when there is nothing to rumble.

## Data

- **Entities** are generational handles. Components live in archetype tables, one array per component (SoA), and
  queries walk whole tables in batches.
- **Component arrays** (`[..]` members) belong to the world. `add` stores copies, so free your own. The world frees
  its copies when the component is removed or replaced and when the entity or world goes. Change one through the
  pointer `get` returns, not through a copy of the component.
- **Per-frame memory** comes from frame arenas that reset each frame. A steady frame makes no heap allocation, and a
  test checks that.
- **Jobs** run culling, animation and physics islands across cores. The browser build has no threads, so they run
  inline.
- **Assets** (meshes, textures, materials, audio, prefabs, skeletons, clips) are pooled behind handles. They load
  from their files and reload when those change. A scene holds them by name; see [Asset types](#asset-types).
- **Scenes** save and load as JSON or TOML text, through type info. The editor's undo keeps deleted entities as scene
  text too, so undoing a delete brings them back whole. A `Color` is saved as sRGB hex (`"#ff8800ff"`); a list of
  linear floats still loads. A member a scene cannot write, such as a pointer, is left out, and the first save warns
  about it.
- **Colours** are `Extensions/Color`'s `Color`: linear floats with straight alpha. Brightness above 1 goes in a separate
  field (`intensity`, `emissive_strength`), not in the colour.

## Asset types

One table lists every kind of asset. Saving, loading, copy and paste, undo, hot reload, the inspector and the asset
browser read it. A game adds its own kind with one call, before it uses a component that holds one:

```jai
Dialogue :: struct {
    text: string;
}

Speaker :: struct {
    dialogue: Handle(Dialogue);
}

release_dialogue :: (dialogue: *Dialogue) {
    free(dialogue.text);
}

load_dialogue :: (bytes: string, dialogue: *Dialogue) -> bool {
    dialogue.text = copy_string(bytes);
    return true;
}

register_asset_type(Dialogue, "dialogue", release_dialogue, extensions = .["dialogue"], load = load_dialogue);
register_components(.[Speaker]);
```

Now `Speaker.dialogue` is saved as `"intro.dialogue"`, and loading a scene reads that file from the asset root. The
browser lists a "dialogues" folder, and the inspector's slot takes a dialogue dropped on it.

- `release` frees what a value owns. Pass `null` if it owns nothing.
- Optional: `label`, `icon`, `badge`, `describe`, `picture`, `waveform`, `preview`, `color`, `copy`, `reload_keeps`,
  and `import_file` for a file that holds several assets. `register_asset_type` documents each.
- A component with a handle to an unregistered type stops the program when the component is first used, naming the
  component, the member and the fix. Note a member `@Transient` to keep it out of scenes.
- A name that cannot be loaded is warned about and kept, so saving again does not lose the reference.
- A script library under hot reload cannot register types. Register them in the program.

### Property clips

A property clip is a `.anim` file, JSON like a material. The editor's timeline writes one with **Save clip**, to
`animations/<entity>.anim`, and gives the entity a `Property_Animator`. Scenes name the clip by that path. A curve on
an integer or enum field may overshoot its keys: the field stops at the ends of its type.

```json
{ "format": "jacket-animation", "version": 1, "duration": 2, "looping": true,
  "tracks": [ { "target": "Light.intensity", "keys": [
    { "time": 0, "value": 1, "in_tangent": 0, "out_tangent": 0, "interpolation": "LINEAR" },
    { "time": 2, "value": 9, "in_tangent": 0, "out_tangent": 0, "interpolation": "LINEAR" } ] } ] }
```

Scrubbing is a preview. Saving a scene or prefab and duplicating use the values from before it.

A game plays it after `enable_animation`. Scenes saved before clips had names still load; their clip slot is empty
and a warning says so.

## Rendering

The renderer is GPU-driven and goes through WebGPU:

- **Geometry:** vertex pulling from one scene buffer, and a material table indexed per instance.
- **Culling:** a compute pass culls instances against the frustum and the previous frame's depth pyramid (Hi-Z), then
  writes indirect draw arguments. Instances of one mesh and material draw as one batch.
- **Lighting:** a depth prepass, then clustered forward+ lighting (depth test Equal) with cascaded shadow maps and PBR
  materials. Skinning is on the GPU.
- **Global illumination:** DDGI probes traced in compute against a BVH, plus SSAO and SSR. Each has quality settings.
- **Post:** FXAA, ACES tone mapping and an overlay for sprites, text and debug lines. Screen-space sprites and text
  count from the view's `ui_origin`; the editor sets it below the viewport's toolbar. Screen-space text wraps between
  words inside the view's `ui_width`, before the edge it grows toward (the left one for right-to-left text), as far
  from that edge as its anchor is from the other; the editor stops it before the orientation widget.
- **Frame graph:** passes declare what they read and write. The graph orders them, drops passes nobody needs, and lets
  transient textures with separate lifetimes share memory.
- **Timing:** where the device has timestamp queries, each pass is timed on the GPU for the profiler.
- **Reuse:** a frame drawn into the same texture as the last one is skipped when nothing it would write has changed
  (`reuse_frames`). Global illumination stops tracing once its probes have converged, and starts again when the objects,
  lights, sky or its settings change, not when the camera moves. A still view costs almost nothing. An app can set `refine` to false to leave the probes as they are while it is being interacted with;
  the editor does this for half a second after each input, so a slow GPU answers input first.
- **Shadow maps:** also kept from the last frame when the cascades' views, the instances and their poses, the materials,
  meshes and textures are unchanged, so a change to the overlay or the exposure does not draw them again. Moving the
  camera moves the cascades and draws them.

## Text

A `Text` component draws a string with a real font, on the screen, at a point in the world, or in the world as a
billboard or along the entity's rotation. It has a font family, weight and slant, size, color and opacity, alignment
in a box, wrapping, line height, letter spacing, an outline and a shadow. A box can clip the text, end it with an
ellipsis or shrink it to fit. With `rich`, `[b]`, `[i]` and `[color=#rrggbb]` style parts of it, and `[[` is a bracket.

- **Glyphs** are signed distance fields from `Extensions/Font` (`shaped_sdf_run`), in one atlas that is uploaded when it
  changes, so text stays sharp at any size and outlines cost nothing extra. Layout needs no GPU (`layout_text`).
- **Shaping.** Each line is shaped with HarfBuzz in the order the bidirectional algorithm shows it, so kerning,
  ligatures, marks, Arabic joining and right-to-left scripts come out as the font means them. A right-to-left
  paragraph wraps from the top right, ends a cut line with "…" on its left, and with `align` `.START` (the default)
  or `.END` sits on its own side; `.LEFT`, `.CENTER` and `.RIGHT` mean the same in any script.
- **Fonts** are found by family name: the project's font files under `assets/` first, then the installed ones. ""
  is the default font. The nearest weight the family has is used.
- **Picking a font.** The inspector's font field lists the project's families, then the installed ones, each in its
  own face, with a face menu for the weight and slant. A font whose license forbids embedding it in a program is marked.
- **Shipping fonts.** A game built with `Script_Build` has the fonts its scenes and prefabs use built into the
  program, so they work on any machine and in the browser, where there are no installed fonts. A font whose license
  (its OS/2 `fsType`) forbids that stops the build with the font's name and why. Nothing is downloaded. A font that
  only a script picks is not seen, so name it in a scene.

Scenes saved with the old `Text_Label` component load as `Text`.

## Simulation

- **Physics:** fixed step with no hash-order dependence, so two runs, and native against wasm, give the same bits.
  - Shapes, plus a broadphase on `Extensions/Spatial`'s dynamic `Bvh`.
  - GJK/EPA and special-case narrowphase, then a sequential-impulse solver with warm starting.
  - Joints with limits and motors, continuous collision, sleeping, queries and character controllers.
  - `save_physics`/`load_physics` capture state, so Net can roll it back.
- **Animation:**
  - Clips are compressed; blend trees, state machines and additive layers mix them.
  - Two-bone and FABRIK IK, and root motion.
  - A property track can animate any component field. The editor's timeline edits these tracks and saves them as
    [property clips](#property-clips).
- **Audio:** a mixer with 3D sources, buses and reverb, feeding `Extensions/Audio_Output`.
- **Net:**
  - Components marked `@Replicated` reach clients without hand-written messages. Their protobuf schema is generated
    from type info.
  - Asset handles travel as the asset's name, as in scenes, so give assets the same names on both ends.
  - The server gives each `Networked` entity an id for as long as it runs. Copies and entities loaded from a scene get
    their own.
  - Clients predict their own player and reconcile with the server. They interpolate everyone else.
  - A client that lost its connection joins again with `net_reconnect`, over the same transport or a new one, and gets
    its entities back within the server's grace period. After a server restart it joins as a new client.
  - Interest management limits what each client receives.
  - Net keeps nothing in temporary storage, so a program with its own loop may reset it after every frame, as `run_game`
    and `run_dedicated_server` do.
  - Transport is UDP natively and WebSocket in the browser. Tests run a server and several clients in one process
    over a loopback transport that adds loss, latency and jitter.

## Navigation

`Navigation` bakes walkable ground from triangles into a navmesh, answers path queries and steers a crowd. It is
deterministic (the same input gives the same bits, natively and on wasm) and the per-frame crowd step allocates
nothing once warm. The engine drives it with components (`modules/Engine/navigation.jai`):

```jai
enable_navigation(game);                       // once; add `Nav_Surface` to meshes that should bake
bake_navmesh(game);                            // static colliders become ground
agent := spawn_with(*game.world, Transform.{}, Nav_Agent.{ speed = 3 });
set_destination(game, agent, .{ 10, 0, 4 });   // it walks there and `status` becomes ARRIVED
```

- **What bakes:** static colliders (no body, or a static non-sensor one) and meshes with a `Nav_Surface`. A
  `Nav_Surface` with `area = 0` makes the thing solid but not walkable (use it for walls). Areas 1 to 5 are ground,
  grass, water, road and jump; set `navigation(game).costs[area]` to make agents prefer or avoid one.
- **Settings:** `navigation_settings(game)` (cell size, agent radius and height, climb, slope, tiles) applies at the
  next bake, `crowd_settings(game)` applies at once. Every member carries a `@Range` note for sliders.
- **Agents:** `Nav_Agent` entities are moved in FIXED_UPDATE. With a `Character_Controller` the crowd only sets its
  `desired` velocity, so physics decides where it goes.
- **Obstacles and links:** `Nav_Obstacle` is steered around, and with `carve` it also cuts the mesh (baked again
  at most every `carve_interval`). `Nav_Link` joins two places that are not connected by ground (a jump or a ladder).
- **Debug:** set `navigation(game).debug_flags` to draw the mesh, paths and agents into the game's debug lines.
  `save_navmesh_data` and `load_navmesh_data` keep a bake with a scene.
- **Limits:** one mesh per agent size (bake another for big agents). Avoidance is local, so a concave obstacle can
  trap an agent unless it is carved. Paths are cut to 256 polygons per corridor. Closed tall colliders are walkable on
  top; mark them `Nav_Surface{ area = 0 }` if they should not be. Baking again changes polygon ids.
- **wasm:** the module has no platform calls; `jaic <file> -os wasm` compiles a program that uses it.

`games/nav_demo` is a procedural level with a crowd that walks to random points; click to send it somewhere.

## Particles

A `Particle_Emitter` component makes fire, smoke, sparks and water. It sets a rate and bursts, a shape to emit from
(point, sphere, hemisphere, cone, box, circle edge), start values picked between a min and a max, gravity, drag and
value-noise turbulence, curves and a gradient over each particle's life, bounce off a ground plane, a sub-emitter that
bursts where particles die, and how to draw them. `particle_preset` has ready-made fire, smoke, sparks and fountain.

- **Simulation:** the `particles` system (UPDATE) keeps one structure-of-arrays pool per emitter. Pools do not share
  anything, so they run as jobs, and `sub_emitter` is applied afterwards in pool order. Each emitter has its own random
  stream started from `seed`, so equal seeds give equal particles whatever the thread count (`particle_hash`). It
  follows `time.scale` and pause, and runs in real time in the editor's scene view.
- **Drawing:** the renderer uploads one storage buffer of particles per frame and draws camera-facing quads (or
  velocity streaks) in the forward pass after the opaque and blended surfaces. They are depth-tested against the
  scene and never write depth. Additive and alpha emitters are drawn far to near, and runs with the same blend share a
  draw. `soft_distance` fades particles where they meet a surface. The pictures are three procedural shapes, no files.
- **Counters:** `PARTICLES_ALIVE`, `PARTICLES_SPAWNED`, `PARTICLES_SIMULATED`, `PARTICLES_DRAWN` and `PARTICLE_DRAWS`.
- **Left out:** collision with colliders other than the plane, and sprite sheets. `games/particles_demo` shows all four
  effects.

## Prefabs

`save_prefab` writes an entity and its descendants as a prefab (a scene file with a root id) and makes them an instance
of it. `instantiate_prefab` makes more. Every entity of an instance has a `Prefab_Instance` with the prefab's name, its
`source_id` in the prefab and the instance root.

- **Overrides:** what an instance changes (a field, a component added or removed, an entity deleted) is found by
  comparing it with its prefab (`record_overrides`) and kept on the instance. Saving a scene or a prefab, copying
  entities as text and Play record every instance first, so changes are saved with the scene.
- **Files:** saving a scene or a prefab replaces its file in one step, so a crash or a full disk leaves the old file.
- **Updates:** when the prefab changes, through hot reload of its `.prefab` file or a new `save_prefab`, the `prefabs`
  system syncs every instance: the prefab's values apply except the overrides. Edits not recorded yet are recorded
  against the old text first. The root's `Transform` and `Parent` are the instance's own.
- **Copies:** a copy made inside an instance becomes an entity of its own when the instance is saved as the prefab.
- **Apply and revert:** `apply_to_prefab` makes an instance the new prefab, `revert_instance` drops its overrides.
- **Nesting:** a prefab may contain instances of another prefab. They stay instances of that prefab and follow it.

## The editor

`examples/engine/editor` is a docked editor built on `Extensions/UI`. Every pane is a tab. Drag a tab onto another
group to join it, onto a group's edge to split it, or out of the window to give it a window of its own. Drag it back
onto the dock to put it back. Drag a divider to resize. The layout is saved to `editor_layout.json`.

- **Viewport.** Q, W, E and R pick the select, move, rotate and scale tools. X switches world and local space. Ctrl
  flips snapping while dragging, and F frames the selection. A right drag looks around, and WASD, Q and E fly while
  it is held. Alt and a left drag orbit, a middle drag pans and the wheel zooms. A right click opens the menu for what
  is under the pointer. Shift and a right click send the selected navigation agents to that point.
- **Hierarchy.** Drag rows onto each other to parent them, or between rows to reorder them. The eye hides a mesh. F2
  or a double click renames, and a right click opens the entity menu.
- **Inspector.** One card per component. Vector fields drag to scrub, and their colour bar marks the axis. A `Color`
  field, a script's included, gets a swatch that opens the colour picker. Add Component searches the registered
  components. Fields take drops, and each drop is one undo step (over several selected entities too). While you hover,
  a field that would refuse the drop is outlined in red:
  - an entity from the hierarchy onto an `Entity` field, or onto a `Component_Handle(T)` field, which takes only an
    entity that has a `T`;
  - an asset from the browser onto a slot of the same [asset type](#asset-types);
  - a swatch onto another `Color` field copies the colour;
  - a string field's label onto another string field copies the text.
- **Assets and console.** Under the viewport. The browser shows a folder tree, tiles with thumbnails, and file
  operations. The console filters by level and folds repeated lines.
- **Settings panes.** Render, Physics, Navigation and Theme show their settings as cards. Edits undo like any other
  edit. Edit > Preferences sets the zoom, VSync, a frame rate limit and the rate in the background. They are saved to
  `editor_preferences.json`.
- **Menus.** File (scenes), Edit (undo and selection), Entity (create), Component (add or remove, by category),
  View (zoom), Window (panes and layout) and Help. F1 shows every shortcut. A new scene, opening one and closing the
  window ask first when the scene has unsaved changes.
- **Zoom.** Cmd (macOS) or Ctrl with `+` or `=` makes the editor bigger, `-` smaller and `0` returns to zoom 1.
  The steps are 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75 and 2.0. The default is 1, where body text is 14.3 points: the editor's theme is the library's scaled by 1.1.
  View > Zoom In, Zoom Out and Actual Size and the command palette do the same. The zoom is kept in the preferences
  and works in every window, including detached panes.

Play runs the game in the viewport, seen through the scene's own camera, and the keyboard and mouse go to the game.
Ctrl+P (Cmd+P on macOS) stops it and Ctrl+Shift+P pauses it. Clicking another pane takes the keyboard from the game;
clicking the picture gives it back. While paused the viewport is the editor's again, so its camera can look around.

Stop puts the scene and the editor's camera back as they were. Undo while playing stops at the edits
made before Play, and saving writes the scene as it was then.

With no arguments the editor opens `games/showcase`, a project with a scene each for rendering, terrain, physics,
navigation, 2D and multiplayer. Its scripts are built in on the first start, and the editor restarts into the
result. `--blank` opens the small procedural scene instead.

## Editor extensions

A project's `editor/` folder extends the editor the way `scripts/` extends the game. Every `.jai` file under it (any
depth, hidden files left out) is compiled with the editor. Notes say what each declaration is, and the editor registers
it: a command, a pane, a viewport tool, an inspector card or a hook. The files see the engine, `Linear` and `Color`
without a name, the editor as `Ed` and `Extensions/UI` as `UI` (`using UI;` inside a procedure to call it unqualified).
`games/showcase/editor` has four small plugins: Scatter selected, a Stats pane, a Paint tool and a Light inspector.

```jai,no_run
// A command: a menu item under Tools and a line in the command palette (Ctrl+Shift+K). `@Shortcut` is optional.
scatter :: (ed: *Ed.Editor) {
    for source: Ed.selected_entities(ed) {
        copy := Ed.clone_entity(ed, source);
        placed, _ := Ed.get_component(ed, copy, Transform);
        placed.position.x += 2;
        Ed.set_component(ed, copy, placed);
    }
} @Command("Scatter") @Shortcut("Ctrl+Alt+S")

// A pane: the struct is its state, kept across reloads; `draw` builds its widgets.
Stats_Pane :: struct @Pane("Stats") { draws: s32; }

draw :: (pane: *Stats_Pane, ed: *Ed.Editor) {
    using UI;
    pane.draws += 1;
    label(ed, (ed: *Ed.Editor) -> string { Ed.watch_scene(ed); return tprint("% entities", entity_count(*ed.game.world)); });
}

// A viewport tool: the left button goes to it while it is active. `hover`, `press`, `drag`, `release` and `draw` are all
// optional; `draw` paints over the view with `Ed.canvas_line`, `canvas_circle` and `canvas_text`.
Brush :: struct @Tool("Brush") { dabs: s32; }

press :: (tool: *Brush, ed: *Ed.Editor, input: Ed.Tool_Input) {
    hit := Ed.raycast_scene(ed, input.ray);
    if hit.hit { Ed.spawn_entity(ed, .SPHERE, hit.point); tool.dabs += 1; }
}

// An inspector: replaces or adds to a component's card. Return true to show the default fields under it.
glow :: (light: Light, ed: *Ed.Editor, entity: Entity) -> bool {
    UI.label("Intensity is a brightness, not a distance");
    return true;
} @Inspector

// A hook: `@OnSelectionChanged`, `@BeforePlay`, `@AfterPlay` take `(ed)`; `@OnSceneOpened` and `@OnSceneSaved`
// also take the scene's path; `@OnEntityCreated` and `@OnEntityDestroyed` also take the entity.
remember :: (ed: *Ed.Editor, path: string) { log("opened %", path); } @OnSceneOpened
```

- **The Editor API.** What plugins call is in `editor/plugin_api.jai`: the selection (`selected_entities`,
  `select_entities`), entities (`spawn_entity`, `destroy_entity`, `clone_entity`, `set_name`, `reparent_entity`),
  components (`get_component`, `set_component`, `set_field`, `remove_component`), scenes and assets (`open_scene`,
  `save_scene_as`, `find_mesh`, `find_material`, `find_texture`), `raycast_scene`, and `log`, which writes to the Console.
  Panes and inspectors draw with `Extensions/UI`. A label that shows a value reads it inside a function that calls
  `Ed.watch_values`, `watch_scene` or `watch_frames`, so it updates without the pane being built again.
- **Undo is automatic.** Everything that changes the scene through the API is recorded. A command, a hook and a tool's
  stroke (press to release) are each one undo step, named after the command or the tool. What a button or slider
  handler changes is one step per frame, and a slider drag is one edit. A plugin has no undo code. Writing through a
  pointer or calling the engine's `add` directly is not recorded.
- **Hooks.** What a hook changes is part of the step that caused it (an entity made, deleted), and a hook does not
  call hooks. `@OnEntityDestroyed` runs while the entity is still alive. `@BeforePlay` runs before the scene is saved
  for play, so its edits are part of the scene play starts from.
- **Shapes are checked.** A procedure with the wrong arguments is reported at its own line when the editor builds, as
  `make is noted @Command, so must be (*Editor), returning nothing`.
- **Loading.** A normal build includes the plugins: `jaic build.jai - <project>` in `examples/engine/editor` builds the
  editor with the project's scripts and plugins, and the editor rebuilds when a file under `editor/` changes. With
  `--hot-reload` (see Hot reload) editing a file builds `editor/` into a library and swaps it in with no restart. A
  command, pane, tool, inspector or hook the new library no longer declares goes away. A pane keeps its place in the
  dock and its fields that kept their name and type; the active tool stays active if it is still there. A build that
  fails leaves the running plugins alone and shows the error in the Scripts pane. A library that builds but is refused
  while it loads puts back the commands, panes, tools and inspectors it replaced and takes away what it added.
- **One copy of the editor per library.** A library carries its own copy of the editor and of `Extensions/UI`, so the
  editor builds the plugin's widgets away for one frame before it replaces the library, and every plugin procedure runs
  in a context of the library's own layout. A library built from other editor sources than the running editor is refused.

The tests are `tests/editor_plugins.jai` (each kind registered without a window, commands run, panes drawn into a
headless UI, a tool driven by synthetic pointer events, undo) and `tests/editor_plugins_hot.jai` (a built library loaded,
reloaded, unloaded and failing, and the showcase's plugins).

## Scripting

Game code is written in Jai, as scripts. A project is a folder with `assets/` and `scripts/` side by side. Every
`.jai` file under `scripts/` (any depth, hidden files left out) is part of the game. Start the editor with
`--project <folder>` to work on one; `assets/main.scene.json` opens if it exists.

A script declares components noted `@Script`, and procedures named `start` and `update` whose first argument points to
one:

```jai,no_run
Spinner :: struct @Script {
    speed: float = 90; @Range(-720,720) // degrees per second
}

start :: (spinner: *Spinner, entity: Entity, game: *Game) {
}

update :: (spinner: *Spinner, entity: Entity, game: *Game, dt: float) {
    t := transform(game, entity);
    t.rotation = quat_axis_angle(.{ 0, 1, 0 }, spinner.speed * dt * PI / 180) * t.rotation;
}
```

- **Components.** Script components are ordinary components. The inspector, the Component menu and scene files see
  them like any other.
- **When they run.** `start` runs once per entity before its first `update` of a play session. `update` runs every
  frame while the game plays or steps. A struct noted `@EditMode` also gets `update` in the editor's scene view.
  Scripts see what the program's main file imports (Basic, Linear, Color, Engine_Math, Engine) and can import
  more, as `follow_camera.jai` imports `Extensions/Ease` for `damp`.
- **Building.** `modules/Script_Build` compiles a program with a project's scripts. It finds the script structs and
  procedures while the program compiles and writes `register_scripts(game)`, which the program calls once its game
  exists. A `start` or `update` of the wrong shape is reported at its own line.
- **In the editor.** The Scripts pane shows the build state, the script components and the errors, which go to the
  console too as `file:line:column: message`. Ctrl+R rebuilds, and so does saving a script while the game is
  stopped. Entity ▸ Add Script… and the pane's New Script… write a script from a template and offer to add the
  component once it is built.
- **Reloading.** A build makes a new editor executable with the scripts compiled in, and the editor restarts into it.
  The scene, the scene file, the selection, the camera, undo and the assets code made come back. Fields keep their values by name, so a
  field that is new gets its default. Undo steps that touch a component whose layout changed are dropped, with the
  steps before them. A game that was playing comes back stopped.

A program can also load scripts as a shared library, without restarting; see Hot reload below.

`games/scripted_demo` is a small game written this way, and `games/showcase` is a larger one: its
[README](games/showcase/README.md) lists what each scene and script shows. Build it with `jaic build.jai` in its folder. To edit it,
build the editor with its scripts (`jaic build.jai - <project> [output]` in `editor/`) and start that with
`--project`, as under [Run it](#run-it). After that the editor rebuilds itself.

## Hot reload

With `--hot-reload` the editor builds the project's `scripts/` (game code) and `editor/` (editor plugins) into shared
libraries and swaps them into the running editor, so the scene, the selection and a game that is playing stay as they
are. Start an editor built without the project's scripts (`jaic main.jai`) with `--project <folder> --hot-reload`; the
program and a library must not both declare the same components.

```bash
cd examples/engine/editor && jaic main.jai -exe editor && ./editor --project ../games/scripted_demo --hot-reload
```

- **Watching.** A file watcher reports a changed `.jai` file under `scripts/` or `editor/`. If the folder's sources differ
  from what its loaded library was built from, `jaic hot_build.jai` builds a new library in the background
  (`modules/Script_Build`'s `build_hot_library`). Errors go to the console and the Scripts pane as `file:line:column:
  message`, and a build that failed is not tried again until the sources change.
- **Swapping.** `reload_library(game, "scripts", path)` (`modules/Engine/hot.jai`) loads the new library beside the old
  one, lets it register itself (`register_scripts`, and a `register_systems(game)` a script file may define), moves the
  game's data to the new layouts, removes what the old library added (its systems, services and scripts) and unloads
  it. The editor calls it between frames and logs `Hot reload: ...`; the Scripts pane shows the last result. Each build
  is written to a new file name.
- **One program, two copies of the engine.** A library carries its own copy of the engine, so it has its own globals and
  type table. It shares the game through a `Hot_Link`: the program's allocator and temporary storage, the `Game`, the log
  and the component registry. A component has the same id on both sides because the library asks the program for it by
  name. Both sides must add the same `#add_context` members, so `#Context` has one layout: the editor builds its scripts
  with `editor/script_root.jai`, which loads the editor's modules, and a library whose `#Context` (or engine types)
  differ from the program's is refused.
- **Layout changes.** A component whose fields changed is migrated in place, table by table, by field name: a field
  with the same name and type keeps its value, a new field takes its default, a removed field is dropped. A component the
  new library no longer declares is removed from every entity. If a field kept its name but changed its type, its data
  cannot carry over: those fields take their defaults, the console says why, and the editor restarts the play session
  from the scene as it was. Undo steps that touch a changed component are dropped, with the steps before them, and so are steps
  that edit a struct inside the library that went.
- **What components hold.** Before a library goes, their strings are interned and slices of its items are copied into
  memory the game keeps until it is destroyed.
- **Limits.** Pointers into the old library that the program kept itself (a procedure stored in a component, a `Type`
  held outside the registry) are not rebound. A library's components must be `@Script` structs, so they are declared
  while it registers. One game per process is reloaded, because the registry is shared.

## Measuring

The profiler records CPU zones, GPU zones (per frame-graph pass) and counters per frame. Counters include entities
updated, draws, instances, culled instances, particles, allocations, frame-arena bytes, physics pairs and contacts, bytes on the
wire, and instructions. The instruction count comes from `Extensions/System`'s `Instruction_Counter`. It needs Linux
on hardware with a PMU; elsewhere the profiler says why it has none. Tests assert on counts, never on time. The editor
graphs all of these.

## What needs a real machine

These were checked headlessly or on a virtual display only:

- The editor's feel with real input, and detaching panes across monitors.
- Real GPUs, including macOS.
- Audio devices on macOS (CoreAudio) and Windows (WASAPI). Linux was checked against a PulseAudio null sink.
- Controllers. They were checked with SDL virtual joysticks only, so no real pad, rumble motor or Steam Input.
- The instruction counter, which needs a PMU.

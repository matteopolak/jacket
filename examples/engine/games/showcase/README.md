# Jacket showcase

A small project that puts the engine's features side by side. The editor opens it when it is started with no
arguments. It is also a game of its own, and a set of examples: each script is short on purpose.

| Scene | Key | What it shows |
| --- | --- | --- |
| `main` (gallery) | 1 | PBR materials (metal and plastic, rough to smooth, glass, emission), a cascaded-shadow sun, a shadow-casting spot light, probe global illumination, screen-space reflections, particles (fire, smoke, sparks), easing, a noise-driven flicker, property animation, a Spin hierarchy, synthesized ambient sound |
| `terrain` | 2 | Hills from fractal noise with a triangle-mesh collider, trees scattered by a second noise, a sun that follows the clock, balls rolling over the land |
| `physics` | 3 | Crate pyramid, dominoes, a rope and a wrecking ball, hanging chains (ball joints), a swing door (hinge), a kinematic lift, a sensor that counts, a character controller, raycasts and debug lines, collision events that ring a xylophone |
| `town` | 4 | A navigation mesh baked from colliders (areas for road, water and solid), twenty agents with local avoidance, a carving obstacle, click-to-send, mesh and path debug drawing |
| `platformer` | 5 | The 2D physics world, sprites painted in code, a kinematic platform, sensors as coins, a ground raycast for jumping |
| `netlab` | 6 | Replication: a server-side bot collects `@Replicated` pickups and clients receive them. Host or join from the editor's toolbar, or run the game with `--host` and `--join` |
| `type` | 7 | Shaped text in Arabic, Hebrew, Devanagari and Thai on boards in the world, and a right-to-left paragraph with English and numbers that wraps on the screen |

The number keys, or a controller's shoulder buttons, switch scene while playing. F1 and F2 draw the 3D and 2D physics worlds as wireframes. Every scene
shows its own keys on screen.

![the editor with the showcase open](screenshots/editor.png)
![gallery](screenshots/main.png)
![physics](screenshots/physics.png)
![town](screenshots/town.png)
![platformer](screenshots/platformer.png)
![terrain](screenshots/terrain.png)
![network lab](screenshots/netlab.png)
![type](screenshots/type.png)

## Scripts

| Script | Feature |
| --- | --- |
| `look.jai` | Gives an entity a shape and a PBR material; the only way a scene file can name a mesh and material that are made in code |
| `orbit_camera.jai`, `follow_2d.jai`, `day_cycle.jai` | Cameras and a moving sun |
| `effect.jai`, `flicker.jai`, `light_show.jai`, `tween.jai` | Particles, noise, property animation, easing |
| `terrain.jai` | Procedural mesh, collider and scattering from noise |
| `joint_to.jai`, `launcher.jai`, `laser.jai`, `mover.jai`, `goal_zone.jai`, `chime.jai`, `walker.jai`, `lifetime.jai` | Physics: joints, raycasts, kinematic motion, sensors, events, characters |
| `wanderer.jai`, `crowd_command.jai` | Navigation |
| `tile.jai`, `hero_2d.jai`, `coin.jai` | 2D sprites and physics |
| `ambience.jai`, `chime.jai` | Audio: looping pads on a bus with reverb and a low-pass, 3D one-shots |
| `net_bot.jai`, `net_pickup.jai` | A replicated component and server-side game rules |
| `hub.jai` | Scene switching and debug toggles |

Parameters of a script are the fields of its component. They show as sliders in the inspector, and a scene file
stores them.

## Run it

From `examples/engine`, with the native libraries built (see the engine README):

| What | How |
| --- | --- |
| In the editor | `cd editor && jaic main.jai -exe editor && ./editor`. The first start builds the scripts in and restarts. |
| As a game | `cd games/showcase && jaic build.jai && ./showcase` |
| Test every scene with no window | `jacket test showcase` |
| Redraw the screenshots (needs a GPU adapter; lavapipe does) | `cd games/showcase/tools && jaic build_screenshots.jai && cd .. && .build/screenshots` |
| Redraw the editor's screenshot | `cd editor/tools && jaic build_screenshot.jai - ../../games/showcase && cd ../../games/showcase && .build/screenshot` |

## Made from nothing

There are no asset files. Meshes are the engine's shapes and its noise terrain, textures are painted in code,
sounds are sines. A scene file cannot name a mesh or material made in code, so entities carry a `Look` script
that makes theirs.

Fonts are the exception. The `type` scene draws with Noto Sans Arabic, Hebrew, Devanagari and Thai, which are in
`assets/fonts` under the SIL Open Font License (`assets/fonts/OFL.txt`), taken from the hinted TTFs of the notofonts releases
NotoSansArabic v2.013, NotoSansHebrew v3.001, NotoSansDevanagari v2.007 and NotoSansThai v2.002. A build packages them into the program, so the scene looks the same on every machine.

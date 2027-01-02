// The engine: a game loop with staged systems, an archetype ECS, assets, input, a WebGPU renderer,
// animation, audio, a profiler and the platform layer (window or browser canvas). Physics and
// networking are the sibling modules Physics, Physics2D and Net. Start with `run_game` (game.jai)
// and the spawn helpers (easy.jai); examples/engine/README.md describes the whole.

#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Geometry";
#import "Extensions/Color";
#import "Atomics";
#if OS != .WASM #import "System";
#import,dir "../Engine_Math";
#import "Extensions/WebGPU";
Instructions :: #import "Extensions/System";

#load "ecs.jai";
#load "component_arrays.jai";
#load "jobs.jai";
#load "memory.jai";
#load "profiler.jai";
#load "components.jai";
#load "text.jai";
#load "assets.jai";
#load "asset_types.jai";
#load "procedural.jai";
#load "input.jai";
#load "gamepad.jai";
#load "hierarchy.jai";
#load "debug_draw.jai";
#load "game.jai";
#load "scripts.jai";
#load "hot.jai";
#load "animation.jai";
#load "asset_files.jai";
#load "loaders.jai";
#load "scene_io.jai";
#load "particles.jai";
#load "prefabs.jai";
#load "audio.jai";

#load "render/gpu.jai";
#load "render/frame_graph.jai";
#load "render/gpu_timing.jai";
#load "render/scene.jai";
#load "render/font.jai";
#load "render/shaders_common.jai";
#load "render/shaders_scene.jai";
#load "render/shaders_post.jai";
#load "render/renderer.jai";
#load "render/passes.jai";
#load "render/overlay.jai";
#load "render/gi_bvh.jai";
#load "render/gi.jai";
#load "render/particles.jai";

#load "easy.jai";
#load "platform.jai";
#load "physics.jai";
#load "physics2d.jai";
#load "navigation.jai";

#scope_module

Ease :: #import "Extensions/Ease";
Reflect :: #import "Extensions/Reflect";
Noise_Module :: #import "Extensions/Noise";
Font_Module :: #import "Extensions/Font";
Utf8 :: #import "Extensions/Text";
Pack :: #import "Extensions/Pack";

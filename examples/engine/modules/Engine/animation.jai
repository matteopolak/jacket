// Animation: skeletons, clips, blend trees, state machines, IK, skinning and property tracks.
//
// A game turns it on with `enable_animation(game)`, which attaches an `Animation_Library` (the
// pools of skeletons, clips, graphs and property clips) and the systems that update every
// `Animator` and `Property_Animator` component each frame.
//
// ```jai,no_run
// game := create_game(.{ window = false, threads = 0 });
// lib := enable_animation(game);
// skeleton := add_skeleton(lib, make_demo_humanoid(), "humanoid");
// clip := add_clip(lib, make_demo_walk_clip(), "walk");
// graph := add_graph(lib, make_single_clip_graph(clip), "walk loop");
// e := spawn_with(*game.world, Transform.{}, Animator.{ skeleton = skeleton, graph = graph });
// tick(game, 1.0 / 60);
// palette := skin_palette(game, e); // one Mat4 per joint, for the renderer
// ```
//
// The files, in the order they build on each other:
//   types      Skeleton, Animation_Clip, poses and joint masks
//   sampling   sampling clips into poses, blending, additive poses
//   compression  quantized clips with key reduction
//   graph      blend trees, state machines, layers: the data a designer authors
//   ik         two-bone and FABRIK solvers
//   skinning   joint matrices, the skin palette, the CPU skinning reference
//   animator   the `Animator` component, its runtime store and the update system
//   property   curves and property tracks for the editor timeline
//   property_file  property clips as `.anim` files
//   demo       procedural skeletons and clips for samples and tests
//   gltf       skins and animations from glTF assets

#load "animation/types.jai";
#load "animation/sampling.jai";
#load "animation/compression.jai";
#load "animation/graph.jai";
#load "animation/ik.jai";
#load "animation/skinning.jai";
#load "animation/animator.jai";
#load "animation/property.jai";
#load "animation/property_file.jai";
#load "animation/demo.jai";
#load "animation/gltf.jai";

// The `Animator` component, the library of animation assets, and the system that updates them.
//
// An `Animator` is plain data: handles to a skeleton and a graph, a speed and some flags. What it
// plays (parameter values, which state each layer is in, the current pose and skin palette) lives
// in an `Animator_Instance` inside the `Animation_Library`, which the component names by index.
// `update_animation` runs in the UPDATE stage: it advances every instance in parallel (instances
// touch only their own arrays, so the result does not depend on the thread count), then applies
// root motion to entity transforms and adds up the counters on one thread.

// Plays a graph on a skeleton. Set parameters with `set_float`, `set_bool` and `fire_trigger`.
//
// ```jai
// a := Animator.{ speed = 2 };
// assert(a.playing && a.instance == -1);
// ```
Animator :: struct {
    skeleton: Skeleton_Handle;
    graph: Graph_Handle;
    speed: float = 1; @range(0,4)
    playing: bool = true;
    root_motion: bool; // move the entity by the root joint's motion instead of animating the joint
    root_rotation: bool; // with root motion, also turn the entity by the root joint's rotation
    instance: s32 = -1; @hidden // the library's runtime state for this animator
}

// Where each layer's state machine is.
Layer_Runtime :: struct {
    state: s32 = -1;
    norm: float; // normalized time in the state; grows past 1 while looping
    norm_before: float;
    previous: s32 = -1; // the state being faded out, or -1
    previous_norm: float;
    previous_norm_before: float;
    fade: float; // 0..1 progress of the crossfade
    fade_duration: float;
    weight: float = 1;
}

// Work counters of animation updates; tests assert on them and the profiler shows them.
Animation_Stats :: struct {
    instances_updated: s64;
    joints_evaluated: s64; // joints posed, summed over instances
    clips_sampled: s64;
    blends: s64; // pose blends (crossfades, blend trees, layers)
    transitions_fired: s64;
    ik_solves: s64;
    fabrik_iterations: s64;
    palette_matrices: s64;
    property_values_written: s64;
}

// The runtime state of one animator.
Animator_Instance :: struct {
    in_use: bool;
    owner: Entity;
    skeleton: Skeleton_Handle;
    graph: Graph_Handle;
    joints: s64;

    // Copied from the component each frame.
    speed: float = 1;
    playing := true;
    root_motion: bool;
    root_rotation: bool;

    params: [..] float;
    layers: [..] Layer_Runtime;
    ik: [..] IK_Constraint;

    pose: [..] Transform; // local pose after layers and IK
    model_transforms: [..] Transform; // skeleton-space transforms (kept for IK and queries)
    model: [..] Mat4; // skeleton-space joint matrices
    palette: [..] Mat4; // model * inverse bind
    scratch: [..] Transform; // SCRATCH_SLOTS poses

    root_position_delta: Vec3; // moved by the root joint in the last update (entity space)
    root_rotation_delta: Quat;

    stats: Animation_Stats; // work done by the last update
}

// Everything animation owns: asset pools and the runtime instances.
Animation_Library :: struct {
    skeletons: Pool(Skeleton);
    clips: Pool(Animation_Clip);
    graphs: Pool(Animation_Graph);
    property_clips: Pool(Property_Clip);

    instances: [..] Animator_Instance;
    free_instances: [..] s32;
    active: [..] s32; // instances updated this frame
    frame_dt: float;
    parallel := true; // update instances across the job threads
    stats: Animation_Stats; // the last frame's total
    model_imports: [..] Gltf_Model_Import; // what `load_gltf` imported, by model path
}

// The library `load_gltf` imports skins and animations into: the last one `enable_animation` made.
active_animation_library: *Animation_Library;

// Attaches animation to a game (once; calling it again returns the same library) and adds the
// systems `animation` and `property animation` to the UPDATE stage.
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// lib := enable_animation(game);
// assert(lib == enable_animation(game));
// assert(animation_library(game) == lib);
// ```
enable_animation :: (game: *Game) -> *Animation_Library {
    existing := find_service(game, "animation");
    if existing return cast(*Animation_Library) existing;

    lib := New(Animation_Library);

    active_animation_library = lib;
    add_service(game, "animation", lib, close_animation);
    add_system(game, "animation", .UPDATE, update_animation, order = 10, edit_mode = true);
    add_system(game, "property animation", .UPDATE, update_property_animation, order = 11, edit_mode = false);

    return lib;
}

// The game's animation library, or null if animation is not enabled.
animation_library :: (game: *Game) -> *Animation_Library {
    return cast(*Animation_Library) find_service(game, "animation");
}

// Adds a skeleton to the library; the library owns it from here on.
add_skeleton :: (lib: *Animation_Library, skeleton: Skeleton, name: string = "") -> Skeleton_Handle {
    return add(*lib.skeletons, skeleton, name);
}

// Adds a clip to the library.
add_clip :: (lib: *Animation_Library, clip: Animation_Clip, name: string = "") -> Clip_Handle {
    return add(*lib.clips, clip, name);
}

// Adds a graph to the library.
add_graph :: (lib: *Animation_Library, graph: Animation_Graph, name: string = "") -> Graph_Handle {
    return add(*lib.graphs, graph, name);
}

// Adds a property clip to the library.
add_property_clip :: (lib: *Animation_Library, clip: Property_Clip, name: string = "") -> Property_Clip_Handle {
    return add(*lib.property_clips, clip, name);
}

// Releases an instance's arrays and returns its slot to the free list.
release_instance :: (lib: *Animation_Library, index: s32) {
    inst := *lib.instances[index];

    array_free(inst.params);
    array_free(inst.layers);
    array_free(inst.ik);
    array_free(inst.pose);
    array_free(inst.model_transforms);
    array_free(inst.model);
    array_free(inst.palette);
    array_free(inst.scratch);
    inst.* = .{};

    array_add(*lib.free_instances, index);
}

// Makes the instance's arrays and layer states for a skeleton and a graph.
setup_instance :: (lib: *Animation_Library, inst: *Animator_Instance, skeleton: *Skeleton, graph: *Animation_Graph) {
    n := skeleton.parents.count;

    inst.joints = n;

    array_resize(*inst.params, graph.params.count);
    reset_params(graph, inst.params);

    array_resize(*inst.layers, max(graph.layers.count, 1));

    for *inst.layers {
        it.* = .{};
        if it_index < graph.layers.count it.weight = graph.layers[it_index].weight;
    }

    array_resize(*inst.pose, n);
    array_resize(*inst.model_transforms, n);
    array_resize(*inst.model, n);
    array_resize(*inst.palette, n);
    array_resize(*inst.scratch, n * SCRATCH_SLOTS);

    bind_pose(skeleton, inst.pose);

    for 0..n - 1 {
        inst.model[it] = Mat4.IDENTITY;
        inst.palette[it] = Mat4.IDENTITY;
    }
}

// The instance of an animator entity, made on first use. Null if the entity has no valid animator.
instance_of :: (game: *Game, entity: Entity) -> *Animator_Instance {
    lib := animation_library(game);
    if !lib return null;

    animator := get(*game.world, entity, Animator);
    if !animator return null;

    ensure_instance(lib, entity, animator);
    if animator.instance < 0 return null;

    return *lib.instances[animator.instance];
}

// Makes the instance an animator needs, or rebuilds it if the skeleton or graph changed. Leaves
// `animator.instance` at -1 if the handles name nothing.
ensure_instance :: (lib: *Animation_Library, entity: Entity, animator: *Animator) {
    skeleton := get(*lib.skeletons, animator.skeleton);
    graph := get(*lib.graphs, animator.graph);

    if animator.instance >= 0 {
        inst := *lib.instances[animator.instance];
        same := inst.owner == entity && inst.skeleton == animator.skeleton && inst.graph == animator.graph;

        if inst.in_use && same return;

        release_instance(lib, animator.instance);
        animator.instance = -1;
    }

    if !skeleton || !graph return;

    index: s32;

    if lib.free_instances.count {
        index = pop(*lib.free_instances);
    } else {
        array_add(*lib.instances, .{});
        index = cast(s32) (lib.instances.count - 1);
    }

    inst := *lib.instances[index];
    inst.in_use = true;
    inst.owner = entity;
    inst.skeleton = animator.skeleton;
    inst.graph = animator.graph;
    setup_instance(lib, inst, skeleton, graph);
    animator.instance = index;
}

// Advances every animator by the frame's time: the `animation` system.
update_animation :: (game: *Game) {
    lib := animation_library(game);
    if !lib return;

    lib.frame_dt = game.time.dt;
    lib.stats = .{};
    lib.active.count = 0;

    // Instances whose entity is gone give their arrays back.
    for *lib.instances if it.in_use && !alive(*game.world, it.owner) release_instance(lib, cast(s32) it_index);

    // Serial: create instances, copy component settings in, list what to update.
    for view: query(*game.world, .[Animator]) {
        animators := column(view, Animator);
        list := entities(view);

        for *animator: animators {
            ensure_instance(lib, list[it_index], animator);
            if animator.instance < 0 continue;

            inst := *lib.instances[animator.instance];
            inst.speed = animator.speed;
            inst.playing = animator.playing;
            inst.root_motion = animator.root_motion;
            inst.root_rotation = animator.root_rotation;
            array_add(*lib.active, animator.instance);
        }
    }

    if !lib.active.count return;

    if lib.parallel {
        parallel_for(*game.jobs, lib.active.count, 4, lib, (data: *void, first: s64, count: s64) {
            lib := cast(*Animation_Library) data;
            for first..first + count - 1 update_instance(lib, *lib.instances[lib.active[it]], lib.frame_dt);
        });
    } else {
        for lib.active update_instance(lib, *lib.instances[it], lib.frame_dt);
    }

    // Serial again: root motion into transforms, and the counters.
    for lib.active {
        inst := *lib.instances[it];

        if inst.root_motion {
            transform := get(*game.world, inst.owner, Transform);
            if transform apply_root_motion(transform, inst);
        }

        add_stats(*lib.stats, inst.stats);
    }

    count(.ANIMATION_BONES, lib.stats.joints_evaluated);
    count(.ENTITIES_UPDATED, lib.stats.instances_updated);
}

// Moves an entity by the root motion an instance extracted in its last update.
apply_root_motion :: (transform: *Transform, inst: *Animator_Instance) {
    transform.position += transform.rotation * (inst.root_position_delta * transform.scale);
    if inst.root_rotation transform.rotation = normalize_or(transform.rotation * inst.root_rotation_delta, Quat.IDENTITY);
}

add_stats :: (total: *Animation_Stats, s: Animation_Stats) {
    total.instances_updated += s.instances_updated;
    total.joints_evaluated += s.joints_evaluated;
    total.clips_sampled += s.clips_sampled;
    total.blends += s.blends;
    total.transitions_fired += s.transitions_fired;
    total.ik_solves += s.ik_solves;
    total.fabrik_iterations += s.fabrik_iterations;
    total.palette_matrices += s.palette_matrices;
    total.property_values_written += s.property_values_written;
}

close_animation :: (game: *Game, data: *void) {
    lib := cast(*Animation_Library) data;
    if active_animation_library == lib active_animation_library = null;

    for *lib.model_imports release_import(*it.imported);

    array_free(lib.model_imports);

    for *lib.instances if it.in_use release_instance(lib, cast(s32) it_index);

    array_free(lib.instances);
    array_free(lib.free_instances);
    array_free(lib.active);

    release_pool(*lib.skeletons);
    release_pool(*lib.clips);
    release_pool(*lib.graphs);
    release_pool(*lib.property_clips);

    Basic.free(lib);
}

// ---- Parameters and playback control -------------------------------------------------------

// Sets a float parameter of an animator by name. Returns false if the entity has no animator or
// the graph has no such parameter.
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// lib := enable_animation(game);
// graph: Animation_Graph;
// add_param(*graph, "speed", .FLOAT);
// add_state(*graph, "idle", add_clip_motion(*graph, .{}));
// skeleton := add_skeleton(lib, make_demo_arm());
// e := spawn_with(*game.world, Animator.{ skeleton = skeleton, graph = add_graph(lib, graph) });
// assert(set_float(game, e, "speed", 2.5));
// assert(get_float(game, e, "speed") == 2.5);
// assert(!set_float(game, e, "nope", 1));
// ```
set_float :: (game: *Game, entity: Entity, name: string, value: float) -> bool {
    return set_param(game, entity, name, value);
}

// Sets a bool parameter.
set_bool :: (game: *Game, entity: Entity, name: string, value: bool) -> bool {
    return set_param(game, entity, name, ifx value then 1.0 else 0.0);
}

// Sets a trigger: transitions with a trigger condition on it can fire, and the first one that
// does resets it.
fire_trigger :: (game: *Game, entity: Entity, name: string) -> bool {
    return set_param(game, entity, name, 1);
}

// A float parameter's current value (0 if there is none).
get_float :: (game: *Game, entity: Entity, name: string) -> float {
    inst := instance_of(game, entity);
    if !inst return 0;

    graph := get(*animation_library(game).graphs, inst.graph);
    index := find_param(graph, name);

    return ifx index >= 0 then inst.params[index] else 0.0;
}

// A bool or trigger parameter's current value.
get_bool :: (game: *Game, entity: Entity, name: string) -> bool {
    return get_float(game, entity, name) != 0;
}

// Sets the weight of a layer of an animator (the layer's default comes from the graph).
set_layer_weight :: (game: *Game, entity: Entity, layer: s32, weight: float) -> bool {
    inst := instance_of(game, entity);
    if !inst || layer < 0 || layer >= inst.layers.count return false;

    inst.layers[layer].weight = clamp(weight, 0, 1);
    return true;
}

// The name of the state a layer is in (the one being faded to during a crossfade).
current_state :: (game: *Game, entity: Entity, layer: s32 = 0) -> string {
    inst := instance_of(game, entity);
    if !inst || layer < 0 || layer >= inst.layers.count return "";

    state := inst.layers[layer].state;
    if state < 0 return "";

    return get(*animation_library(game).graphs, inst.graph).states[state].name;
}

// Whether a layer is crossfading between states.
is_transitioning :: (game: *Game, entity: Entity, layer: s32 = 0) -> bool {
    inst := instance_of(game, entity);
    if !inst || layer < 0 || layer >= inst.layers.count return false;

    return inst.layers[layer].previous >= 0;
}

// The progress (0..1) of a layer's crossfade; 1 when it is not fading.
transition_progress :: (game: *Game, entity: Entity, layer: s32 = 0) -> float {
    inst := instance_of(game, entity);
    if !inst || layer < 0 || layer >= inst.layers.count return 1;

    runtime := inst.layers[layer];
    return ifx runtime.previous >= 0 then runtime.fade else 1.0;
}

// Switches a layer to the named state, crossfading over `fade` seconds, whatever the transitions
// say. Returns false if there is no such state.
play_state :: (game: *Game, entity: Entity, state_name: string, fade: float = 0.2, layer: s32 = 0) -> bool {
    inst := instance_of(game, entity);
    if !inst return false;

    graph := get(*animation_library(game).graphs, inst.graph);
    state := find_state(graph, state_name, layer);

    if state < 0 || layer >= inst.layers.count return false;

    begin_transition(*inst.layers[layer], state, fade);

    return true;
}

// The pose an animator ended its last update with (local transforms in skeleton order).
current_pose :: (game: *Game, entity: Entity) -> [] Transform {
    inst := instance_of(game, entity);
    if !inst return .[];
    return inst.pose;
}

#scope_file

Basic :: #import "Basic";

set_param :: (game: *Game, entity: Entity, name: string, value: float) -> bool {
    inst := instance_of(game, entity);
    if !inst return false;

    graph := get(*animation_library(game).graphs, inst.graph);
    index := find_param(graph, name);

    if index < 0 return false;

    inst.params[index] = value;

    return true;
}

// ---- Evaluation ----------------------------------------------------------------------------

// What one instance's update works with.
Eval_Context :: struct {
    lib: *Animation_Library;
    graph: *Animation_Graph;
    skeleton: *Skeleton;
    inst: *Animator_Instance;
    joints: s64;
    next_slot: s64;
    root_joint: s32;
    extract_root: bool;
    root_position: Vec3;
    root_rotation := Quat.{};
}

// A free pose buffer from the instance's scratch; give it back with `release_slots`.
acquire_slot :: (ctx: *Eval_Context) -> [] Transform {
    assert(ctx.next_slot < SCRATCH_SLOTS, "animation graph is nested too deeply");

    slot: [] Transform;
    slot.data = *ctx.inst.scratch[ctx.next_slot * ctx.joints];
    slot.count = ctx.joints;
    ctx.next_slot += 1;

    return slot;
}

release_slots :: (ctx: *Eval_Context, n: s64) {
    ctx.next_slot -= n;
}

// Advances one instance by `dt` and rebuilds its pose, joint matrices and palette.
update_instance :: (lib: *Animation_Library, inst: *Animator_Instance, dt: float) {
    inst.stats = .{};
    inst.root_position_delta = .{};
    inst.root_rotation_delta = .{};

    skeleton := get(*lib.skeletons, inst.skeleton);
    graph := get(*lib.graphs, inst.graph);

    if !skeleton || !graph return;

    ctx := Eval_Context.{ lib = lib, graph = graph, skeleton = skeleton, inst = inst, joints = inst.joints };
    step := ifx inst.playing then dt * inst.speed else 0.0;

    for *runtime: inst.layers {
        layer_index := cast(s32) it_index;
        if layer_index >= graph.layers.count && layer_index > 0 continue;

        ctx.extract_root = inst.root_motion && layer_index == 0;
        if graph.states.count == 0 continue;

        advance_layer(*ctx, layer_index, runtime, step);

        if layer_index == 0 {
            eval_layer(*ctx, runtime, inst.pose);
            continue;
        }

        if runtime.weight <= 0 || runtime.state < 0 continue;

        layer := graph.layers[layer_index];
        mask: *Joint_Mask;

        if layer.mask >= 0 mask = *graph.masks[layer.mask];

        slot := acquire_slot(*ctx);

        eval_layer(*ctx, runtime, slot);
        inst.stats.blends += 1;

        if layer.mode == .OVERRIDE {
            blend_poses_masked(inst.pose, inst.pose, slot, runtime.weight, mask);
        } else {
            reference := acquire_slot(*ctx);

            bind_pose(skeleton, reference);

            clip := get(*lib.clips, layer.reference);
            if clip {
                sample_clip(clip, 0, reference);
                inst.stats.clips_sampled += 1;
            }

            make_additive(slot, slot, reference);
            apply_additive(inst.pose, slot, runtime.weight, mask);
            release_slots(*ctx, 1);
        }

        release_slots(*ctx, 1);
    }

    if inst.root_motion && ctx.root_joint < inst.joints {
        // The motion left the pose: the root joint stays where it was bound.
        root := *inst.pose[ctx.root_joint];
        root.position = skeleton.bind[ctx.root_joint].position;
        if inst.root_rotation root.rotation = skeleton.bind[ctx.root_joint].rotation;

        inst.root_position_delta = ctx.root_position;
        inst.root_rotation_delta = ctx.root_rotation;
    }

    finish_pose(inst, skeleton);

    inst.stats.instances_updated = 1;
    inst.stats.joints_evaluated = inst.joints;
}

// Moves a layer into `state` with a crossfade (instantly if `fade` is 0).
begin_transition :: (runtime: *Layer_Runtime, state: s32, fade: float) {
    if runtime.state == state return;

    if fade > 0 && runtime.state >= 0 {
        runtime.previous = runtime.state;
        runtime.previous_norm = runtime.norm;
        runtime.previous_norm_before = runtime.norm_before;
        runtime.fade = 0;
        runtime.fade_duration = fade;
    } else {
        runtime.previous = -1;
        runtime.fade = 1;
    }

    runtime.state = state;
    runtime.norm = 0;
    runtime.norm_before = 0;
}

// The length in seconds of a motion with the parameters as they are now (blend trees average
// their children by weight). Never below a millisecond.
motion_duration :: (ctx: *Eval_Context, motion_index: s32) -> float {
    motion := *ctx.graph.motions[motion_index];

    if motion.kind == {
        case .CLIP;
            clip := get(*ctx.lib.clips, motion.clip);

            return ifx clip then max(clip.duration, 0.001) else 1.0;

        case .BLEND_1D;
            if motion.child_count == 0 return 1;

            lo, hi, w := blend_weights_1d(motion, ctx.inst.params[motion.param_x]);
            a := motion_duration(ctx, motion.children[lo].motion);

            if lo == hi return a;

            return mix(a, motion_duration(ctx, motion.children[hi].motion), w);

        case .BLEND_2D;
            if motion.child_count == 0 return 1;

            indices: [4] s32;
            weights: [4] float;
            point := Vec2.{ ctx.inst.params[motion.param_x], ctx.inst.params[motion.param_y] };
            n := blend_weights_2d(motion, point, indices, weights);

            total := 0.0;

            for 0..n - 1 total += weights[it] * motion_duration(ctx, motion.children[indices[it]].motion);

            return total;
    }

    return 1;
}

// Moves a layer's time and crossfade forward by `dt` and fires its first ready transition.
advance_layer :: (ctx: *Eval_Context, layer_index: s32, runtime: *Layer_Runtime, dt: float) {
    graph := ctx.graph;
    inst := ctx.inst;

    if runtime.state < 0 {
        entry := ifx layer_index < graph.layers.count then graph.layers[layer_index].entry_state else -1;
        if entry < 0 return;

        runtime.state = entry;
        runtime.norm = 0;
        runtime.norm_before = 0;
    }

    state := *graph.states[runtime.state];

    runtime.norm_before = runtime.norm;
    runtime.norm += dt * state.speed / motion_duration(ctx, state.motion);
    if !state.looping runtime.norm = min(runtime.norm, 1);

    if runtime.previous >= 0 {
        previous := *graph.states[runtime.previous];

        runtime.previous_norm_before = runtime.previous_norm;
        runtime.previous_norm += dt * previous.speed / motion_duration(ctx, previous.motion);
        if !previous.looping runtime.previous_norm = min(runtime.previous_norm, 1);

        runtime.fade += dt / max(runtime.fade_duration, 0.0001);
        if runtime.fade >= 1 {
            runtime.previous = -1;
            runtime.fade = 1;
        }
    }

    // A crossfade in progress is not interrupted.
    if runtime.previous >= 0 return;

    for *transition: graph.transitions {
        if transition.layer != layer_index continue;
        if transition.from >= 0 && transition.from != runtime.state continue;
        if transition.to == runtime.state continue;
        if transition.exit_time < 0 && transition.condition_count == 0 continue;
        if transition.exit_time >= 0 && runtime.norm < transition.exit_time continue;

        ready := true;

        for c: 0..transition.condition_count - 1 {
            if !condition_met(transition.conditions[c], inst.params) {
                ready = false;
                break;
            }
        }

        if !ready continue;

        for c: 0..transition.condition_count - 1 {
            condition := transition.conditions[c];
            if condition.op == .TRIGGER inst.params[condition.param] = 0;
        }

        begin_transition(runtime, transition.to, transition.duration);
        inst.stats.transitions_fired += 1;
        break;
    }
}

// Evaluates a layer's state machine (with its crossfade) into `dst`.
eval_layer :: (ctx: *Eval_Context, runtime: *Layer_Runtime, dst: [] Transform) {
    graph := ctx.graph;

    if runtime.state < 0 {
        bind_pose(ctx.skeleton, dst);
        return;
    }

    state := *graph.states[runtime.state];

    if runtime.previous < 0 {
        eval_motion(ctx, state.motion, runtime.norm, runtime.norm_before, state.looping, 1, dst);
        return;
    }

    previous := *graph.states[runtime.previous];
    f := clamp(runtime.fade, 0, 1);

    from := acquire_slot(ctx);
    to := acquire_slot(ctx);

    eval_motion(ctx, previous.motion, runtime.previous_norm, runtime.previous_norm_before,
                previous.looping, 1 - f, from);
    eval_motion(ctx, state.motion, runtime.norm, runtime.norm_before, state.looping, f, to);
    blend_poses(dst, from, to, f);
    ctx.inst.stats.blends += 1;
    release_slots(ctx, 2);
}

// Samples a motion into `dst`. `norm` is the state's normalized time, `before` where it was last
// update (for root motion), `weight` how much of the final pose this motion is.
eval_motion :: (ctx: *Eval_Context, motion_index: s32, norm: float, before: float, looping: bool, weight: float, dst: [] Transform) {
    motion := *ctx.graph.motions[motion_index];

    if motion.kind == {
        case .CLIP;
            clip := get(*ctx.lib.clips, motion.clip);
            if !clip {
                bind_pose(ctx.skeleton, dst);
                return;
            }

            wrapped := ifx looping then norm - floor(norm) else min(norm, 1.0);

            bind_pose(ctx.skeleton, dst);
            sample_clip_at(clip, wrapped * clip.duration, dst);
            ctx.inst.stats.clips_sampled += 1;

            if ctx.extract_root && weight > 0 {
                accumulate_root_motion(ctx, clip, before * clip.duration, norm * clip.duration, looping, weight);
            }

        case .BLEND_1D;
            if motion.child_count == 0 {
                bind_pose(ctx.skeleton, dst);
                return;
            }

            lo, hi, w := blend_weights_1d(motion, ctx.inst.params[motion.param_x]);

            blend_children(ctx, motion, lo, hi, w, norm, before, looping, weight, dst);

        case .BLEND_2D;
            if motion.child_count == 0 {
                bind_pose(ctx.skeleton, dst);
                return;
            }

            indices: [4] s32;
            weights: [4] float;
            point := Vec2.{ ctx.inst.params[motion.param_x], ctx.inst.params[motion.param_y] };
            n := blend_weights_2d(motion, point, indices, weights);

            // Accumulate: blend each child in turn with its share of the weight so far.
            eval_motion(ctx, motion.children[indices[0]].motion, norm, before, looping, weight * weights[0], dst);
            accumulated := weights[0];
            tmp := acquire_slot(ctx);

            for 1..n - 1 {
                eval_motion(ctx, motion.children[indices[it]].motion, norm, before, looping, weight * weights[it], tmp);
                accumulated += weights[it];
                blend_poses(dst, dst, tmp, weights[it] / accumulated);
                ctx.inst.stats.blends += 1;
            }

            release_slots(ctx, 1);
    }
}

blend_children :: (ctx: *Eval_Context, motion: *Motion, lo: s32, hi: s32, w: float, norm: float, before: float, looping: bool, weight: float, dst: [] Transform) {
    if lo == hi || w <= 0 {
        eval_motion(ctx, motion.children[lo].motion, norm, before, looping, weight, dst);
        return;
    }

    if w >= 1 {
        eval_motion(ctx, motion.children[hi].motion, norm, before, looping, weight, dst);
        return;
    }

    a := acquire_slot(ctx);
    b := acquire_slot(ctx);

    eval_motion(ctx, motion.children[lo].motion, norm, before, looping, weight * (1 - w), a);
    eval_motion(ctx, motion.children[hi].motion, norm, before, looping, weight * w, b);
    blend_poses(dst, a, b, w);
    ctx.inst.stats.blends += 1;
    release_slots(ctx, 2);
}

// The root joint's motion between two (unwrapped) times of a clip, added to the context scaled by
// `weight`. A looping clip that wrapped counts the motion up to its end plus the motion from its
// start.
accumulate_root_motion :: (ctx: *Eval_Context, clip: *Animation_Clip, t0: float, t1: float, looping: bool, weight: float) {
    if clip.duration <= 0 || t1 == t0 return;

    bind := ctx.skeleton.bind[ctx.root_joint];
    delta: Vec3;
    rotation := Quat.{};

    if looping {
        cycles0 := floor(t0 / clip.duration);
        cycles1 := floor(t1 / clip.duration);
        f0 := t0 - cycles0 * clip.duration;
        f1 := t1 - cycles1 * clip.duration;

        a := sample_joint(clip, ctx.root_joint, f0, bind);
        b := sample_joint(clip, ctx.root_joint, f1, bind);

        delta = b.position - a.position;
        rotation = normalize_or(b.rotation * conjugate(a.rotation), Quat.IDENTITY);

        wraps := cast(s64) (cycles1 - cycles0);
        if wraps > 0 {
            start := sample_joint(clip, ctx.root_joint, 0, bind);
            end := sample_joint(clip, ctx.root_joint, clip.duration, bind);

            delta += (end.position - start.position) * cast(float) wraps;

            through_end := normalize_or(end.rotation * conjugate(a.rotation), Quat.IDENTITY);
            from_start := normalize_or(b.rotation * conjugate(start.rotation), Quat.IDENTITY);

            rotation = normalize_or(from_start * through_end, Quat.IDENTITY);
        }
    } else {
        a := sample_joint(clip, ctx.root_joint, clamp(t0, 0, clip.duration), bind);
        b := sample_joint(clip, ctx.root_joint, clamp(t1, 0, clip.duration), bind);
        delta = b.position - a.position;
        rotation = normalize_or(b.rotation * conjugate(a.rotation), Quat.IDENTITY);
    }

    ctx.root_position += delta * weight;
    ctx.root_rotation = normalize_or(nlerp(Quat.IDENTITY, rotation, weight) * ctx.root_rotation, Quat.IDENTITY);
}

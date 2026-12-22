// Inverse kinematics: two-bone (arms, legs) and FABRIK (chains such as spines, tails, tentacles).
//
// Solvers run after the pose is built and before skinning. They work on a pose of local
// transforms and change only joint rotations: positions of joints follow from the rotations of
// their parents. Targets are in skeleton space (the entity's local space).

// Which solver a constraint uses.
IK_Kind :: enum u8 {
    TWO_BONE;
    FABRIK;
}

// An IK constraint on an animator.
IK_Constraint :: struct {
    kind: IK_Kind;
    enabled := true;
    root: s32; // two-bone: the upper joint (shoulder, hip)
    mid: s32; // two-bone: the joint that bends (elbow, knee); its parent is `root`
    tip: s32; // the joint that should reach the target: two-bone's hand or foot, FABRIK's chain end
    chain_length: s32 = 3; // FABRIK: joints in the chain, counting the tip
    target: Vec3;
    pole: Vec3; // two-bone: the bend points towards this position
    use_pole: bool;
    weight: float = 1; // 0 leaves the pose alone, 1 solves fully
    iterations: s32 = 16; // FABRIK
    tolerance: float = 0.001; // FABRIK stops when the tip is this close to the target
    reached: bool; // out: the tip ended within the tolerance of the target
}

// Computes skeleton-space transforms of every joint from a local pose.
update_model_transforms :: (skeleton: *Skeleton, local: [] Transform, model: [] Transform) {
    refresh_model(skeleton, local, model, 0);
}

// Recomputes the skeleton-space transforms of joints `from` and after (children follow parents).
refresh_model :: (skeleton: *Skeleton, local: [] Transform, model: [] Transform, from: s64) {
    for from..skeleton.parents.count - 1 {
        parent := skeleton.parents[it];
        model[it] = ifx parent >= 0 then compose(model[parent], local[it]) else local[it];
    }
}

// Turns a joint's skeleton-space rotation `world` into the local rotation under its parent.
local_rotation_for :: (skeleton: *Skeleton, model: [] Transform, joint: s32, world: Quat) -> Quat {
    parent := skeleton.parents[joint];
    if parent < 0 return world;
    return normalize_or(conjugate(model[parent].rotation) * world, Quat.IDENTITY);
}

// Rotates a joint by `delta` expressed in skeleton space, and updates the transforms below it.
rotate_joint :: (skeleton: *Skeleton, local: [] Transform, model: [] Transform, joint: s32, delta: Quat) {
    world := normalize_or(delta * model[joint].rotation, Quat.IDENTITY);
    local[joint].rotation = local_rotation_for(skeleton, model, joint, world);
    refresh_model(skeleton, local, model, joint);
}

// Bends `root`-`mid`-`tip` so the tip reaches `target` (a skeleton-space point) if it can. A target
// out of reach straightens the limb towards it. With a pole the bend plane turns towards it.
// `model` must hold current skeleton-space transforms (`update_model_transforms`); it is kept
// current. Rotations are blended by the constraint's weight. Returns whether the tip ended within
// the constraint's tolerance of the target.
//
// ```jai
// skeleton := make_demo_arm();
// defer release_asset(*skeleton);
// pose := NewArray(3, Transform);
// model := NewArray(3, Transform);
// defer {
//     array_free(pose);
//     array_free(model);
// }
// bind_pose(*skeleton, pose);
// update_model_transforms(*skeleton, pose, model);
// c := IK_Constraint.{ root = 0, mid = 1, tip = 2, target = Vec3.{ 0.5, 1, 0.5 } };
// assert(solve_two_bone(*skeleton, pose, model, *c));
// assert(length(model[2].position - c.target) < 0.001);
// ```
solve_two_bone :: (skeleton: *Skeleton, local: [] Transform, model: [] Transform, c: *IK_Constraint) -> bool {
    original_root := local[c.root].rotation;
    original_mid := local[c.mid].rotation;

    a := model[c.root].position;
    b := model[c.mid].position;
    tip := model[c.tip].position;

    upper := length(b - a);
    lower := length(tip - b);
    to_target := c.target - a;
    distance := length(to_target);

    if upper < 0.00001 || lower < 0.00001 || distance < 0.00001 {
        c.reached = false;
        return false;
    }

    reach := clamp(distance, abs(upper - lower) + 0.0001, upper + lower - 0.0001);

    // Bend the middle joint to the angle that makes the limb exactly `reach` long.
    cos_wanted := clamp((upper * upper + lower * lower - reach * reach) / (2 * upper * lower), -1, 1);
    wanted := dacos(cos_wanted);

    to_a := normalize_or_zero(a - b);
    to_tip := normalize_or_zero(tip - b);
    current := dacos(clamp(dot(to_a, to_tip), -1, 1));

    axis := cross(to_a, to_tip);

    if length_squared(axis) < 0.000001 {
        // A straight limb has no bend plane yet: bend towards the pole, else any way that works.
        limb := normalize_or_zero(tip - a);
        hint := ifx c.use_pole then c.pole - a else Vec3.{ 0, 0, 1 };

        axis = cross(limb, hint);
        if length_squared(axis) < 0.000001 axis = cross(limb, Vec3.{ 1, 0, 0 });
        if length_squared(axis) < 0.000001 axis = cross(limb, Vec3.{ 0, 0, 1 });
    }

    axis = normalize_or_zero(axis);
    rotate_joint(skeleton, local, model, c.mid, quat_axis_angle(axis, wanted - current));

    // Swing the whole limb so the tip points at the target.
    tip = model[c.tip].position;
    aim_from := normalize_or_zero(tip - a);
    aim_to := normalize_or_zero(to_target);

    rotate_joint(skeleton, local, model, c.root, from_rotation_arc(Quat, aim_from, aim_to));

    if c.use_pole {
        // Spin about the root-to-tip line until the elbow is on the pole's side.
        spin_axis := normalize_or_zero(model[c.tip].position - a);
        elbow := model[c.mid].position - a;
        wanted_side := c.pole - a;

        elbow -= spin_axis * dot(elbow, spin_axis);
        wanted_side -= spin_axis * dot(wanted_side, spin_axis);

        if length_squared(elbow) > 0.000001 && length_squared(wanted_side) > 0.000001 {
            angle := datan2(dot(spin_axis, cross(elbow, wanted_side)), dot(elbow, wanted_side));
            rotate_joint(skeleton, local, model, c.root, quat_axis_angle(spin_axis, angle));
        }
    }

    if c.weight < 1 {
        local[c.root].rotation = nlerp(original_root, local[c.root].rotation, max(c.weight, 0));
        local[c.mid].rotation = nlerp(original_mid, local[c.mid].rotation, max(c.weight, 0));
        refresh_model(skeleton, local, model, c.root);
    }

    c.reached = length(model[c.tip].position - c.target) <= max(c.tolerance, 0.0001);

    return c.reached;
}

// Moves the chain of `chain_length` joints ending at `tip` so the tip reaches `target`, with the
// FABRIK algorithm: sweeps from the tip to the root and back, keeping the bone lengths, until the
// tip is within `tolerance` or `iterations` sweeps are done. A target out of reach straightens
// the chain towards it. Returns the number of sweeps made.
//
// ```jai
// skeleton := make_demo_arm();
// defer release_asset(*skeleton);
// pose := NewArray(3, Transform);
// model := NewArray(3, Transform);
// defer {
//     array_free(pose);
//     array_free(model);
// }
// bind_pose(*skeleton, pose);
// update_model_transforms(*skeleton, pose, model);
// c := IK_Constraint.{ kind = .FABRIK, tip = 2, chain_length = 3, target = Vec3.{ 0.5, 1, 0.5 } };
// sweeps := solve_fabrik(*skeleton, pose, model, *c);
// assert(c.reached && sweeps > 0);
// ```
solve_fabrik :: (skeleton: *Skeleton, local: [] Transform, model: [] Transform, c: *IK_Constraint) -> s64 {
    MAX_CHAIN :: 32;
    n := min(cast(s64) c.chain_length, MAX_CHAIN);
    chain: [MAX_CHAIN] s32;
    positions: [MAX_CHAIN] Vec3;
    lengths: [MAX_CHAIN] float;
    original: [MAX_CHAIN] Quat;

    // Walk up from the tip, filling the chain from its end.
    wanted := n;
    found: s64;
    joint := c.tip;

    while joint >= 0 && found < wanted {
        chain[wanted - 1 - found] = joint;
        found += 1;
        joint = skeleton.parents[joint];
    }

    // A chain that ran out of ancestors is shorter: move it to the front.
    n = found;
    shift := wanted - found;
    if shift > 0 for 0..n - 1 chain[it] = chain[it + shift];

    if n < 2 {
        c.reached = false;
        return 0;
    }

    total := 0.0;

    for 0..n - 1 {
        positions[it] = model[chain[it]].position;
        original[it] = local[chain[it]].rotation;
    }

    for 0..n - 2 {
        lengths[it] = length(positions[it + 1] - positions[it]);
        total += lengths[it];
    }

    base := positions[0];
    sweeps: s64;

    if length(c.target - base) >= total {
        // Out of reach: lay the chain straight towards the target.
        direction := normalize_or_zero(c.target - base);
        for 0..n - 2 positions[it + 1] = positions[it] + direction * lengths[it];
    } else {
        while sweeps < c.iterations && length(positions[n - 1] - c.target) > c.tolerance {
            positions[n - 1] = c.target;

            for < 0..n - 2 {
                positions[it] = positions[it + 1] + normalize_or_zero(positions[it] - positions[it + 1]) * lengths[it];
            }

            positions[0] = base;
            for 0..n - 2 positions[it + 1] = positions[it] + normalize_or_zero(positions[it + 1] - positions[it]) * lengths[it];

            sweeps += 1;
        }
    }

    // Turn each bone, root first, so it points where the solved positions say.
    for 0..n - 2 {
        current := normalize_or_zero(model[chain[it + 1]].position - model[chain[it]].position);
        desired := normalize_or_zero(positions[it + 1] - positions[it]);
        rotate_joint(skeleton, local, model, chain[it], from_rotation_arc(Quat, current, desired));
    }

    if c.weight < 1 {
        for 0..n - 2 local[chain[it]].rotation = nlerp(original[it], local[chain[it]].rotation, max(c.weight, 0));
        refresh_model(skeleton, local, model, chain[0]);
    }

    c.reached = length(model[c.tip].position - c.target) <= max(c.tolerance, 0.0001);

    return sweeps;
}

// Solves every enabled constraint of an instance in order, on its local pose.
apply_ik :: (inst: *Animator_Instance, skeleton: *Skeleton) {
    any := false;
    for inst.ik if it.enabled && it.weight > 0 any = true;
    if !any return;

    update_model_transforms(skeleton, inst.pose, inst.model_transforms);

    for *c: inst.ik {
        if !c.enabled || c.weight <= 0 continue;

        if c.kind == .TWO_BONE {
            solve_two_bone(skeleton, inst.pose, inst.model_transforms, c);
        } else {
            inst.stats.fabrik_iterations += solve_fabrik(skeleton, inst.pose, inst.model_transforms, c);
        }

        inst.stats.ik_solves += 1;
    }
}

// Adds a two-bone constraint by joint names. Returns its index for `set_ik_target`, or -1 if a
// name is wrong or the animator has no instance.
add_two_bone_ik :: (game: *Game, entity: Entity, root: string, mid: string, tip: string) -> s32 {
    inst := instance_of(game, entity);
    if !inst return -1;

    skeleton := get(*animation_library(game).assets.skeletons, inst.skeleton);
    c := IK_Constraint.{ kind = .TWO_BONE };
    c.root = find_joint(skeleton, root);
    c.mid = find_joint(skeleton, mid);
    c.tip = find_joint(skeleton, tip);
    if c.root < 0 || c.mid < 0 || c.tip < 0 return -1;

    array_add(*inst.ik, c);

    return cast(s32) (inst.ik.count - 1);
}

// Adds a FABRIK constraint on the chain of `chain_length` joints that ends at `tip`.
add_fabrik_ik :: (game: *Game, entity: Entity, tip: string, chain_length: s32, iterations: s32 = 16, tolerance: float = 0.001) -> s32 {
    inst := instance_of(game, entity);
    if !inst return -1;

    skeleton := get(*animation_library(game).assets.skeletons, inst.skeleton);
    c := IK_Constraint.{ kind = .FABRIK, chain_length = chain_length, iterations = iterations, tolerance = tolerance };
    c.tip = find_joint(skeleton, tip);
    if c.tip < 0 return -1;

    array_add(*inst.ik, c);

    return cast(s32) (inst.ik.count - 1);
}

// Sets where a constraint reaches (skeleton space) and how strongly. Use `ik_local_point` to turn
// a world position into skeleton space.
set_ik_target :: (game: *Game, entity: Entity, index: s32, target: Vec3, weight: float = 1) -> bool {
    inst := instance_of(game, entity);
    if !inst || index < 0 || index >= inst.ik.count return false;

    inst.ik[index].target = target;
    inst.ik[index].weight = weight;
    inst.ik[index].enabled = true;

    return true;
}

// Sets a two-bone constraint's pole (skeleton space); the bend points towards it.
set_ik_pole :: (game: *Game, entity: Entity, index: s32, pole: Vec3) -> bool {
    inst := instance_of(game, entity);
    if !inst || index < 0 || index >= inst.ik.count return false;

    inst.ik[index].pole = pole;
    inst.ik[index].use_pole = true;

    return true;
}

// Whether the constraint's tip was within tolerance of its target after the last update.
ik_reached :: (game: *Game, entity: Entity, index: s32) -> bool {
    inst := instance_of(game, entity);
    if !inst || index < 0 || index >= inst.ik.count return false;
    return inst.ik[index].reached;
}

// A world-space point in the entity's skeleton space (as of the last scene graph update).
ik_local_point :: (game: *Game, entity: Entity, world_point: Vec3) -> Vec3 {
    w := get(*game.world, entity, World_Matrix);
    if !w return world_point;
    return transform_point(inverse(w.transform), world_point);
}

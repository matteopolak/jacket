// A C interface to the runtime of ozz-animation, whose own interface is C++ templates and SIMD types. It covers
// loading skeletons and animations, sampling, blending and local-to-model matrices.
#pragma once

#include <stdbool.h>
#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct ozz_skeleton ozz_skeleton;
typedef struct ozz_animation ozz_animation;
// The keys an animation is being played from. One for each animation that plays at the same time.
typedef struct ozz_context ozz_context;
// A local-space transform for each joint of a skeleton: what sampling and blending write.
typedef struct ozz_pose ozz_pose;

typedef struct ozz_transform {
    float translation[3];
    float rotation[4];  // A quaternion: x, y, z, w.
    float scale[3];
} ozz_transform;

typedef struct ozz_layer {
    const ozz_pose* pose;
    float weight;
} ozz_layer;

// Reads a `.ozz` file held in memory, as ozz's tools write it. Returns null when it holds something else.
// A damaged file is not checked further: load only files you made.
ozz_skeleton* ozz_skeleton_load(const void* data, size_t size);
void ozz_skeleton_destroy(ozz_skeleton* skeleton);
int ozz_skeleton_num_joints(const ozz_skeleton* skeleton);
// The joint's name, which lives as long as the skeleton.
const char* ozz_skeleton_joint_name(const ozz_skeleton* skeleton, int joint);
// The joint's parent, which comes before it, or -1 for a root.
int ozz_skeleton_joint_parent(const ozz_skeleton* skeleton, int joint);

ozz_animation* ozz_animation_load(const void* data, size_t size);
void ozz_animation_destroy(ozz_animation* animation);
float ozz_animation_duration(const ozz_animation* animation);  // In seconds.
int ozz_animation_num_tracks(const ozz_animation* animation);  // One for each joint it moves.

ozz_context* ozz_context_create(int max_tracks);
void ozz_context_destroy(ozz_context* context);

// A pose starts as the skeleton's rest pose.
ozz_pose* ozz_pose_create(const ozz_skeleton* skeleton);
void ozz_pose_destroy(ozz_pose* pose);
ozz_transform ozz_pose_joint(const ozz_pose* pose, int joint);
void ozz_pose_set_joint(ozz_pose* pose, int joint, const ozz_transform* transform);

// Writes the animation at `ratio`, from 0 at its start to 1 at its end. The context must hold at least as many
// tracks as the animation has.
bool ozz_sample(const ozz_animation* animation, ozz_context* context, float ratio, ozz_pose* pose);

// Blends the layers by weight into `result`, then adds the additive layers on top. Where the weights add up to less
// than `threshold`, which is above 0, the skeleton's rest pose makes up the rest.
bool ozz_blend(const ozz_skeleton* skeleton, const ozz_layer* layers, int num_layers, const ozz_layer* additive,
               int num_additive, float threshold, ozz_pose* result);

// Writes a model-space matrix for each joint: 16 floats each, by columns.
bool ozz_local_to_model(const ozz_skeleton* skeleton, const ozz_pose* pose, float* matrices);

#ifdef __cplusplus
}
#endif

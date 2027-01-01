// The functions of ozz_c.h over ozz's jobs.
#include "ozz_c.h"

#include <cstring>

#include "ozz/animation/runtime/animation.h"
#include "ozz/animation/runtime/blending_job.h"
#include "ozz/animation/runtime/local_to_model_job.h"
#include "ozz/animation/runtime/sampling_job.h"
#include "ozz/animation/runtime/skeleton.h"
#include "ozz/base/containers/vector.h"
#include "ozz/base/io/archive.h"
#include "ozz/base/io/stream.h"
#include "ozz/base/maths/simd_math.h"
#include "ozz/base/maths/soa_transform.h"
#include "ozz/base/memory/allocator.h"
#include "ozz/base/span.h"

struct ozz_skeleton {
    ozz::animation::Skeleton value;
};
struct ozz_animation {
    ozz::animation::Animation value;
};
struct ozz_context {
    ozz::animation::SamplingJob::Context value;
};
struct ozz_pose {
    ozz::vector<ozz::math::SoaTransform> joints;
};

namespace {

template <typename Wrapper, typename Value>
Wrapper* load(const void* data, size_t size) {
    ozz::io::MemoryStream stream;

    if (size == 0 || stream.Write(data, size) != size) {
        return nullptr;
    }
    stream.Seek(0, ozz::io::Stream::kSet);
    ozz::io::IArchive archive(&stream);

    if (!archive.TestTag<Value>()) {
        return nullptr;
    }
    Wrapper* wrapper = ozz::New<Wrapper>();

    archive >> wrapper->value;
    return wrapper;
}

// The four floats of one SIMD register, each the value of one of four joints.
float lane(ozz::math::SimdFloat4 values, int joint) {
    float out[4];

    ozz::math::StorePtrU(values, out);
    return out[joint % 4];
}

void set_lane(ozz::math::SimdFloat4& values, int joint, float value) {
    float out[4];

    ozz::math::StorePtrU(values, out);
    out[joint % 4] = value;
    values = ozz::math::simd_float4::LoadPtrU(out);
}

}  // namespace

extern "C" {

ozz_skeleton* ozz_skeleton_load(const void* data, size_t size) {
    return load<ozz_skeleton, ozz::animation::Skeleton>(data, size);
}

void ozz_skeleton_destroy(ozz_skeleton* skeleton) { ozz::Delete(skeleton); }

int ozz_skeleton_num_joints(const ozz_skeleton* skeleton) { return skeleton->value.num_joints(); }

const char* ozz_skeleton_joint_name(const ozz_skeleton* skeleton, int joint) {
    return skeleton->value.joint_names()[joint];
}

int ozz_skeleton_joint_parent(const ozz_skeleton* skeleton, int joint) { return skeleton->value.joint_parents()[joint]; }

ozz_animation* ozz_animation_load(const void* data, size_t size) {
    return load<ozz_animation, ozz::animation::Animation>(data, size);
}

void ozz_animation_destroy(ozz_animation* animation) { ozz::Delete(animation); }

float ozz_animation_duration(const ozz_animation* animation) { return animation->value.duration(); }

int ozz_animation_num_tracks(const ozz_animation* animation) { return animation->value.num_tracks(); }

ozz_context* ozz_context_create(int max_tracks) {
    ozz_context* context = ozz::New<ozz_context>();

    context->value.Resize(max_tracks);
    return context;
}

void ozz_context_destroy(ozz_context* context) { ozz::Delete(context); }

ozz_pose* ozz_pose_create(const ozz_skeleton* skeleton) {
    ozz_pose* pose = ozz::New<ozz_pose>();
    const auto rest = skeleton->value.joint_rest_poses();

    pose->joints.assign(rest.begin(), rest.end());
    return pose;
}

void ozz_pose_destroy(ozz_pose* pose) { ozz::Delete(pose); }

ozz_transform ozz_pose_joint(const ozz_pose* pose, int joint) {
    const ozz::math::SoaTransform& soa = pose->joints[joint / 4];

    return {{lane(soa.translation.x, joint), lane(soa.translation.y, joint), lane(soa.translation.z, joint)},
            {lane(soa.rotation.x, joint), lane(soa.rotation.y, joint), lane(soa.rotation.z, joint),
             lane(soa.rotation.w, joint)},
            {lane(soa.scale.x, joint), lane(soa.scale.y, joint), lane(soa.scale.z, joint)}};
}

void ozz_pose_set_joint(ozz_pose* pose, int joint, const ozz_transform* transform) {
    ozz::math::SoaTransform& soa = pose->joints[joint / 4];

    set_lane(soa.translation.x, joint, transform->translation[0]);
    set_lane(soa.translation.y, joint, transform->translation[1]);
    set_lane(soa.translation.z, joint, transform->translation[2]);
    set_lane(soa.rotation.x, joint, transform->rotation[0]);
    set_lane(soa.rotation.y, joint, transform->rotation[1]);
    set_lane(soa.rotation.z, joint, transform->rotation[2]);
    set_lane(soa.rotation.w, joint, transform->rotation[3]);
    set_lane(soa.scale.x, joint, transform->scale[0]);
    set_lane(soa.scale.y, joint, transform->scale[1]);
    set_lane(soa.scale.z, joint, transform->scale[2]);
}

bool ozz_sample(const ozz_animation* animation, ozz_context* context, float ratio, ozz_pose* pose) {
    if (context->value.max_tracks() < animation->value.num_tracks()) {
        return false;
    }
    ozz::animation::SamplingJob job;

    job.animation = &animation->value;
    job.context = &context->value;
    job.ratio = ratio;
    job.output = ozz::make_span(pose->joints);
    return job.Run();
}

bool ozz_blend(const ozz_skeleton* skeleton, const ozz_layer* layers, int num_layers, const ozz_layer* additive,
               int num_additive, float threshold, ozz_pose* result) {
    ozz::vector<ozz::animation::BlendingJob::Layer> jobs[2];
    const ozz_layer* from[2] = {layers, additive};
    const int counts[2] = {num_layers, num_additive};

    for (int kind = 0; kind < 2; ++kind) {
        jobs[kind].resize(counts[kind]);
        for (int i = 0; i < counts[kind]; ++i) {
            jobs[kind][i].weight = from[kind][i].weight;
            jobs[kind][i].transform = ozz::make_span(from[kind][i].pose->joints);
        }
    }
    ozz::animation::BlendingJob job;

    job.layers = ozz::make_span(jobs[0]);
    job.additive_layers = ozz::make_span(jobs[1]);
    job.rest_pose = skeleton->value.joint_rest_poses();
    job.threshold = threshold;
    job.output = ozz::make_span(result->joints);
    return job.Run();
}

bool ozz_local_to_model(const ozz_skeleton* skeleton, const ozz_pose* pose, float* matrices) {
    ozz::vector<ozz::math::Float4x4> models(skeleton->value.num_joints());
    ozz::animation::LocalToModelJob job;

    job.skeleton = &skeleton->value;
    job.input = ozz::make_span(pose->joints);
    job.output = ozz::make_span(models);
    if (!job.Run()) {
        return false;
    }
    for (size_t joint = 0; joint < models.size(); ++joint) {
        for (int column = 0; column < 4; ++column) {
            ozz::math::StorePtrU(models[joint].cols[column], matrices + joint * 16 + column * 4);
        }
    }
    return true;
}

}  // extern "C"

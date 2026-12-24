// Run by tools/bindings/recipe_tests.py for each tested version of the `ozz` recipe, beside the files of `ozz.files`:
// a skeleton and an animation of ozz's samples.

#import "Basic";
#import "Extensions/Bindings/Ozz";

animation_api :: ozz.animation;
io :: ozz.io;
Float4x4 :: ozz.math.Float4x4;
SoaTransform :: ozz.math.SoaTransform;

// What `archive >> object` does: an object is its tag, then its version, then what `Load` reads.
load :: (path: *u8, tag: string, object: *$T) {
    file: io.File;

    io.File.Constructor(*file, path, "rb");

    defer io.File.virtual_Destructor(*file);
    assert(io.File.virtual_opened(*file), "% is not beside the program", to_string(path));

    archive: io.IArchive;

    io.IArchive.Constructor(*archive, *file.stream);

    found: [32] u8;

    assert(io.IArchive.LoadBinary(*archive, found.data, xx (tag.count + 1)) == xx (tag.count + 1));
    assert(to_string(found.data) == tag, "% holds '%'", to_string(path), to_string(found.data));

    version: u32;

    io.IArchive.LoadBinary(*archive, *version, size_of(u32));
    T.Load(object, *archive, version);
}

span :: (items: [] $T) -> ozz.span(T) {
    return .{ data_ = items.data, size_ = xx items.count };
}

main :: () {
    skeleton: animation_api.Skeleton;

    defer animation_api.Skeleton.Destructor(*skeleton);
    load("seymour_skeleton.ozz", "ozz-skeleton", *skeleton);

    animation: animation_api.Animation;

    defer animation_api.Animation.Destructor(*animation);
    load("seymour_animation.ozz", "ozz-animation", *animation);

    joints := animation_api.Skeleton.num_joints(*skeleton);
    soa_joints := animation_api.Skeleton.num_soa_joints(*skeleton);
    duration := animation_api.Animation.duration(*animation);

    assert(joints > 10 && soa_joints == (joints + 3) / 4, "% joints", joints);
    assert(animation_api.Animation.num_tracks(*animation) == joints);
    assert(duration > 0 && duration < 60, "% seconds", duration);

    names := animation_api.Skeleton.joint_names(*skeleton);
    parents := animation_api.Skeleton.joint_parents(*skeleton);

    assert(names.size_ == xx joints && parents.size_ == xx joints);
    assert(to_string(names.data_[0]) == "root", "the first joint is '%'", to_string(names.data_[0]));
    assert(parents.data_[0] == xx animation_api.Skeleton.Constants.kNoParent);

    context_: animation_api.SamplingJob.Context;

    animation_api.SamplingJob.Context.Constructor(*context_, joints);

    defer animation_api.SamplingJob.Context.Destructor(*context_);

    locals: [64] SoaTransform;
    models: [256] Float4x4;

    assert(soa_joints <= locals.count && joints <= models.count);

    // The pose at `ratio` of the animation, as a matrix from each joint to the model.
    pose :: (ratio: float) #expand {
        sampling: animation_api.SamplingJob;
        sampling.ratio = ratio;
        sampling.animation = *animation;
        sampling._context = *context_;
        sampling.output = span(array_view(locals, 0, soa_joints));
        assert(animation_api.SamplingJob.Run(*sampling), "the animation is sampled");

        to_model: animation_api.LocalToModelJob;
        to_model.skeleton = *skeleton;
        to_model.input = sampling.output;
        to_model.output = span(array_view(models, 0, joints));
        assert(animation_api.LocalToModelJob.Run(*to_model), "the joints are placed in the model");
    }

    // A joint's place is the last column of its matrix.
    place :: (model: Float4x4) -> Vector3 {
        column := model.cols[3];
        return .{ column[0], column[1], column[2] };
    }

    pose(0);
    start: [256] Vector3;
    for 0..joints - 1 start[it] = place(models[it]);

    pose(0.5);
    moved := 0.0;
    highest := -1000.0;
    lowest := 1000.0;

    for 0..joints - 1 {
        now := place(models[it]);
        moved += length(now - start[it]);
        highest = max(highest, now.y);
        lowest = min(lowest, now.y);
    }

    // Seymour stands a tenth of a unit high, head up and toes down, with joints elsewhere half way through the clip.
    assert(highest - lowest > 0.08 && highest - lowest < 0.12, "the pose is % high", highest - lowest);
    assert(moved > 0.02, "the joints moved %", moved);
    print("% joints, % seconds\nok\n", joints, duration);
}

#import "Math";

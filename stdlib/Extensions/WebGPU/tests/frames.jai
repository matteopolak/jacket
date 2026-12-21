// The frame queue and the surface step: a program stops queueing frames when the GPU is behind, and
// configures a surface only when no frame is waiting on it. No device is needed.
#import "Extensions/Testing";
#import "Extensions/WebGPU";

frames_stop_at_the_limit :: () {
    frames: Frame_Queue;

    expect(webgpu_frames_have_room(*frames), "an empty queue has room");

    frames.in_flight = frames.limit - 1;
    expect(webgpu_frames_have_room(*frames), "one below the limit has room");

    frames.in_flight = frames.limit;
    expect(!webgpu_frames_have_room(*frames), "a full queue has none");

    frames.in_flight = 40;
    expect(!webgpu_frames_have_room(*frames), "a backlog has none");
} @test

a_new_size_waits_for_the_queued_frames :: () {
    expect(webgpu_surface_step(800, 600, 640, 480, 3) == .WAIT, "configuring now would block on 3 frames");
    expect(webgpu_surface_step(800, 600, 640, 480, 0) == .CONFIGURE, "no frame is queued");
    expect(webgpu_surface_step(800, 600, 0, 0, 0) == .CONFIGURE, "a surface never configured");
} @test

an_unchanged_or_missing_size_needs_nothing :: () {
    expect(webgpu_surface_step(640, 480, 640, 480, 7) == .NONE, "the surface already has the size");
    expect(webgpu_surface_step(0, 0, 640, 480, 0) == .NONE, "a minimised window has no size to configure");
    expect(webgpu_surface_step(0, 0, 0, 0, 0) == .NONE, "nor does one that never had a size");
    expect(webgpu_surface_step(640, 480, 640, 480, 0) == .NONE, "restored to the size the surface kept");
} @test

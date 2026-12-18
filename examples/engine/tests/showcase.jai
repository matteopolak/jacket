// The showcase project (games/showcase): every scene loads and plays with no window and no GPU.
// The test builds the project's `tools/headless.jai` with the project's scripts, runs it, and the
// program checks each scene (the pyramid is hit, the crowd walks, a coin is collected, a
// replicated pickup reaches a client). Frames are counted, never timed.

#import "Basic";
#import "String";
#import "Extensions/Testing";

Showcase_Fs :: #import "Extensions/File";
Showcase_Sys :: #import "Extensions/System";

SHOWCASE_DIR :: #run Showcase_Fs.normalize(tprint("%/../games/showcase", #filepath));

showcase_scenes_play_headless :: (t: *Test) {
    dir, failure := Showcase_Fs.make_temp_dir("jacket-showcase-");

    assert(!Showcase_Fs.failed(failure));
    defer Showcase_Fs.remove_temp_dir(*dir);

    program := Showcase_Fs.join(dir.path, "headless");
    jaic := Showcase_Sys.environment_variable("JAIC");

    assert(jaic.count > 0, "JAIC names the compiler this test builds with: run the test with `jacket test`, which sets it");

    build := Showcase_Sys.run(jaic, Showcase_Fs.join(SHOWCASE_DIR, "tools/build_headless.jai"), "-no_color", "-", program);

    defer Showcase_Sys.free_run(*build);
    if !Showcase_Sys.succeeded(build) print("%\n%\n", build.out, build.err);

    assert(Showcase_Sys.succeeded(build));

    result := Showcase_Sys.run(program);

    defer Showcase_Sys.free_run(*result);
    expect(Showcase_Sys.succeeded(result), tprint("%\n%", result.out, result.err));
    expect(contains(result.out, "showcase: 6 scenes"), result.out);
} @test

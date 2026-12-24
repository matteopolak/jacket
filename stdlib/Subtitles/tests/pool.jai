// Ours: a script loaded with a pool is freed whole by releasing the pool, under the test's leak check.
#import "Extensions/Testing";
P :: #import "Pool";
F :: #import "Extensions/File";
S :: #import "Subtitles";

releasing_the_pool_frees_a_script :: () {
    folder := F.make_temp_dir("subtitles-pool-");

    defer F.remove_temp_dir(*folder);
    path := F.join(folder.path, "script.txt");

    require(!F.failed(F.write_text(path, "[1]\n: intro\n= ALICE 1.25\nHello\n++ gently\n+ flash bright\n: outro\n= BOB\nBye\n")));

    pool: P.Pool;

    P.set_allocators(*pool);
    defer P.release(*pool);

    ok, subtitles := S.load_subtitles_from_file(path,, allocator = .{ P.pool_allocator_proc, *pool });

    require(ok);
    expect_equal(subtitles.all_sections.count, 2);
} @test

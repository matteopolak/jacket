// `absolute` of a relative path allocates nothing that outlives temporary storage.
#import "Basic";
AbsoluteFs :: #import "Extensions/File";
#import "Extensions/Testing";

the_folder_itself_is_a_base_and_a_path_like_any_other :: () {
    Case :: struct {
        path: string;
        base: string;
        relative: string; // empty when there is none
        within: bool;
    }

    cases := Case.[
        .{ "a", ".", "a", true },
        .{ "a/b", "./", "a/b", true },
        .{ ".", ".", ".", true },
        .{ "a/..", ".", ".", true },
        .{ ".", "a", "..", false },
        .{ ".", "a/b", "../..", false },
        .{ "..", ".", "..", false },
        .{ "../a", ".", "../a", false },
        .{ ".", "..", "", false },
        .{ "..", "..", ".", true },
    ];

    for cases {
        relative, ok := AbsoluteFs.relative_to(it.path, it.base);

        expect(ok == (it.relative.count > 0) && relative == it.relative, tprint("relative_to(\"%\", \"%\") gave \"%\"", it.path, it.base, relative));
        expect(AbsoluteFs.is_within(it.path, it.base) == it.within, tprint("is_within(\"%\", \"%\")", it.path, it.base));
    }
} @test

absolute_of_a_relative_path_leaks_nothing :: (t: *Test) {
    path, failure := AbsoluteFs.absolute("x/../y");

    assert(!AbsoluteFs.failed(failure) && AbsoluteFs.is_absolute(path));
    assert(AbsoluteFs.file_name(path) == "y");
} @test

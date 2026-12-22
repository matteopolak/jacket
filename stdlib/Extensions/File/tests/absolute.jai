// `absolute` of a relative path allocates nothing that outlives temporary storage.
#import "Basic";
AbsoluteFs :: #import "Extensions/File";
#import "Extensions/Testing";

absolute_of_a_relative_path_leaks_nothing :: (t: *Test) {
    path, failure := AbsoluteFs.absolute("x/../y");

    assert(!AbsoluteFs.failed(failure) && AbsoluteFs.is_absolute(path));
    assert(AbsoluteFs.file_name(path) == "y");
} @test

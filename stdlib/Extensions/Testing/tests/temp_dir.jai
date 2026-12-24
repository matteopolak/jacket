// Ours: the directory `temp_dir` gives stays the same text after the test allocates in temporary storage.
#import "Basic";
#import "Extensions/Testing";

temp_dir_stays :: (t: *Test) {
    path := temp_dir(t);
    before := copy_string(path);

    defer free(before);
    for 1..100 _ := tprint("overwrite % overwrite % overwrite", it, it);

    expect_equal(temp_dir(t), before);
    expect_equal(path, before);
} @test

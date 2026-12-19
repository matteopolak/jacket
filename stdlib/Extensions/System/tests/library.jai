#import "Basic";
#import "String";
#import "Extensions/System";
#import "Extensions/File";
#import "Extensions/Testing";

// Shared libraries are not available on wasm (Extensions/System does not load them there).
#if OS != .WASM {
    LIBRARY_SOURCE :: #string END
#import "Basic";

#program_export "jacket_test_add"
jacket_test_add :: (a: s32, b: s32) -> s32 #c_call {
    return a + b;
}
END

    #if OS == .WINDOWS LIBRARY_SUFFIX :: "dll";

    else #if OS == .MACOS LIBRARY_SUFFIX :: "dylib";
    else LIBRARY_SUFFIX :: "so";

    // Builds a one-procedure library with the compiler this test runs under (`JAIC`, which `jacket test` sets) and returns
    // where it is. Fails the test when the build does.
    build_test_library :: (folder: string) -> string {
        source := join(folder, "library.jai");
        output := join(folder, tprint("library.%", LIBRARY_SUFFIX));

        expect(!failed(write_text(source, LIBRARY_SOURCE)));

        jaic := environment_variable("JAIC");

        assert(jaic.count > 0, "JAIC names the compiler this test builds with: run the test with `jacket test`, which sets it");

        // The library is built for the target the test runs on, which `jacket test` names when it is not the host.
        command: [..] string;
        command.allocator = temp;

        array_add(*command, jaic, "-no_color");

        for split(environment_variable("JACKET_TEST_TARGET_ARGS"), "\n",, temp) if it.count array_add(*command, it);

        array_add(*command, "-shared", source, "-exe", output);

        result := run(..command);

        defer free_run(*result);

        expect(succeeded(result), result.out);

        return output;
    }

    // A library built here opens, gives a procedure that runs, and closes.
    opens_finds_calls_and_closes :: (t: *Test) {
        folder, failure := make_temp_dir("jacket-library-");

        expect(!failed(failure));
        defer remove_temp_dir(*folder);

        path := build_test_library(folder.path);

        library, error := open_library(path);

        expect_equal(error.kind, Library_Error_Kind.NONE);
        expect_equal(library.path, path);

        address, found := find_symbol(library, "jacket_test_add");

        expect_equal(found.kind, Library_Error_Kind.NONE);

        add := cast((s32, s32) -> s32 #c_call) address;

        expect_equal(add(40, 2), 42);

        // A symbol it does not have says so, with the system's own text.
        missing, absent := find_symbol(library, "jacket_no_such_symbol");

        expect(!missing);
        expect_equal(absent.kind, Library_Error_Kind.SYMBOL);
        expect(absent.message.count > 0);

        close_library(*library);
        expect(!library.handle);
        expect_equal(library.path.count, 0);

        // Closed, it has no symbols; closing again changes nothing.
        gone, closed := find_symbol(library, "jacket_test_add");

        expect(!gone);
        expect_equal(closed.kind, Library_Error_Kind.CLOSED);
        close_library(*library);
    } @test

    // A file that is not there, and one that is no library, are both `NOT_FOUND` and carry the system's message.
    unopenable_files_are_not_found :: (t: *Test) {
        folder, failure := make_temp_dir("jacket-library-");

        expect(!failed(failure));
        defer remove_temp_dir(*folder);

        library, error := open_library(join(folder.path, "missing"));

        expect_equal(error.kind, Library_Error_Kind.NOT_FOUND);
        expect(error.message.count > 0);
        expect(!library.handle);

        not_a_library := join(folder.path, "plain.txt");

        expect(!failed(write_text(not_a_library, "not a library")));

        other, refused := open_library(not_a_library);

        expect_equal(refused.kind, Library_Error_Kind.NOT_FOUND);
        expect(refused.message.count > 0);
        expect(!other.handle);
    } @test

    // The zero value is a closed library: closing it is harmless, and it finds nothing.
    zero_value_is_closed :: (t: *Test) {
        library: Shared_Library;

        close_library(*library);
        close_library(*library);

        address, error := find_symbol(library, "anything");

        expect(!address);
        expect_equal(error.kind, Library_Error_Kind.CLOSED);
    } @test
}

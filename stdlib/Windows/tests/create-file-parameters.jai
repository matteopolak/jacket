// test: only(.WINDOWS)
// CreateFileW is called by the names public code gives its parameters, and a call may leave out the arguments that have defaults.
#import "Basic";
W :: #import "Windows";

main :: () {
    path: [W.MAX_PATH + 32] u16;
    length := W.GetTempPathW(W.MAX_PATH, path.data);

    assert(length > 0 && length < W.MAX_PATH, "the temporary folder is known");

    name := "jacket-create-file-parameters.tmp";
    for 0..name.count - 1 path[length + it] = name[it];

    path[length + name.count] = 0;

    // No security attributes, no template file.
    created := W.CreateFileW(path.data, W.GENERIC_WRITE, share_mode = 0, creation = W.CREATE_ALWAYS, flags_and_attributes = W.FILE_ATTRIBUTE_NORMAL);

    assert(created != W.INVALID_HANDLE_VALUE, "a file is created");

    written: u32;

    assert(W.WriteFile(created, "abc".data, 3, *written, null) != 0 && written == 3, "the file takes its bytes");
    W.CloseHandle(created);

    // The creation disposition is OPEN_EXISTING and the attributes are 0 when a call leaves them out.
    opened := W.CreateFileW(path.data, W.GENERIC_READ, W.FILE_SHARE_READ);

    assert(opened != W.INVALID_HANDLE_VALUE, "an existing file is opened");

    size: W.LARGE_INTEGER;

    assert(W.GetFileSizeEx(opened, *size) != 0 && size.QuadPart == 3, "it is the file that was written");
    W.CloseHandle(opened);

    missing := W.CreateFileW(path.data, W.GENERIC_READ, W.FILE_SHARE_READ, creation = W.OPEN_EXISTING);

    assert(missing != W.INVALID_HANDLE_VALUE, "naming the default gives the same result");
    W.CloseHandle(missing);

    W.DeleteFileW(path.data);

    gone := W.CreateFileW(path.data, W.GENERIC_READ, W.FILE_SHARE_READ);

    assert(gone == W.INVALID_HANDLE_VALUE, "OPEN_EXISTING does not create a file");
}

// Ours: Windows binding generated from the headers and metadata
//= exit 0

// test: only(.WINDOWS)
// A parameter the Windows metadata gives a choice of named values takes those names, and BOOL is an enum of FALSE and TRUE.
#import "Basic";
W :: #import "Windows";

main :: () {
    // The handle names work as plain constants and as members of STD_HANDLE.
    output := W.GetStdHandle(W.STD_OUTPUT_HANDLE);
    same := W.GetStdHandle(.STD_OUTPUT_HANDLE);

    assert(output == same, "both spellings name the same handle");

    // A BOOL result reads as a condition, compares with 0 and with its members.
    path: [W.MAX_PATH] u16;
    length := W.GetTempPathW(W.MAX_PATH, path.data);
    directory := W.CreateFileW(path.data, 0, W.FILE_SHARE_READ | W.FILE_SHARE_WRITE, null, W.OPEN_EXISTING, W.FILE_FLAG_BACKUP_SEMANTICS);

    assert(length > 0 && directory != W.INVALID_HANDLE_VALUE, "the temporary folder opens");

    info: W.BY_HANDLE_FILE_INFORMATION;
    ok := W.GetFileInformationByHandle(directory, *info);

    assert(ok == .TRUE && ok != 0 && !!ok, "the folder has file information");
    W.CloseHandle(directory);

    // A BOOL parameter takes a member, a literal or a BOOL variable.
    rect := W.RECT.{ 0, 0, 100, 100 };
    menu: W.BOOL = 0;

    assert(W.AdjustWindowRect(*rect, W.WS_OVERLAPPEDWINDOW, .FALSE) != .FALSE, "the rectangle grows by the frame");
    assert(W.AdjustWindowRect(*rect, W.WS_OVERLAPPEDWINDOW, menu) != 0, "a BOOL variable is an argument");
}

// Ours: Windows binding generated from the headers and metadata
//= exit 0

// Ours: Windows roots beyond a drive letter: extended-length and device paths, and UNC paths, are one root.
#import "Basic";
WinPaths :: #import "Extensions/File";
#import "Extensions/Testing";

#if OS == .WINDOWS {
    extended_length_and_unc_roots_survive_normalize :: (t: *Test) {
        expect_equal(WinPaths.normalize("\\\\?\\C:\\Users\\..\\Users\\x"), "//?/C:/Users/x");
        expect_equal(WinPaths.normalize("//?/C:/a/./b"), "//?/C:/a/b");
        expect_equal(WinPaths.normalize("\\\\?\\C:\\"), "//?/C:/");
        expect_equal(WinPaths.normalize("\\\\?\\UNC\\host\\share\\a\\..\\b"), "//?/UNC/host/share/b");
        expect_equal(WinPaths.normalize("\\\\host\\share\\a\\.\\b"), "//host/share/a/b");
        expect_equal(WinPaths.normalize("\\\\host\\share"), "//host/share");
        expect_equal(WinPaths.normalize("\\\\host\\share\\..\\.."), "//host/share/");
        expect_equal(WinPaths.normalize("\\\\.\\COM1"), "//./COM1");
        expect_equal(WinPaths.normalize("C:\\a\\..\\b"), "C:/b");
        expect_equal(WinPaths.normalize("\\a\\b"), "/a/b");
    } @test

    those_roots_are_absolute_and_hold_no_names :: (t: *Test) {
        for path: string.["\\\\?\\C:\\Users", "\\\\?\\UNC\\host\\share\\x", "\\\\host\\share", "\\\\host\\share\\x", "\\\\.\\COM1"] {
            expect(WinPaths.is_absolute(path), path);
        }

        expect_equal(WinPaths.components("\\\\?\\C:\\Users\\x").count, 2);
        expect_equal(WinPaths.components("\\\\host\\share\\x\\y").count, 2);
        expect_equal(WinPaths.join("\\\\?\\C:\\Users", "x"), "\\\\?\\C:\\Users/x");
        expect_equal(WinPaths.join("a", "\\\\host\\share\\x"), "\\\\host\\share\\x");
        expect_equal(WinPaths.parent("\\\\host\\share\\x"), "\\\\host\\share\\");
        expect_equal(WinPaths.parent("\\\\host\\share"), "\\\\host\\share");
    } @test
}

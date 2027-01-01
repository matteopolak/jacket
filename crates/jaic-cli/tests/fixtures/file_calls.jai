// Ours: what the C library's file calls answer in the sandbox (`-os wasm`) and on Linux, which `file_calls.rs` compares.
// Every call is declared here, so the program runs in both worlds from the same source.
libc :: #system_library "libc";

open :: (path: *u8, flags: s32, mode: u32) -> s32 #foreign libc;
close :: (fd: s32) -> s32 #foreign libc;
stat :: (path: *u8, record: *u8) -> s32 #foreign libc;
mkdir :: (path: *u8, mode: u32) -> s32 #foreign libc;
rmdir :: (path: *u8) -> s32 #foreign libc;
unlink :: (path: *u8) -> s32 #foreign libc;
__errno_location :: () -> *s32 #foreign libc;

#import "Basic";

O_RDONLY :: 0;
O_WRONLY :: 1;
O_RDWR :: 2;
O_CREAT :: 0x40;

record: [144] u8;

say :: (what: string, result: s64) {
    if result < 0 print("% -> % errno %\n", what, result, __errno_location().*);
    else print("% -> %\n", what, result);
}

// A descriptor's number differs between the two, so only whether it opened is said.
opened :: (what: string, fd: s32) {
    say(what, ifx fd < 0 then cast(s64) fd else 0);
    if fd >= 0 close(fd);
}

path_lookup :: () {
    close(open("jaic-probe/f", O_WRONLY | O_CREAT, 420));

    say("stat-empty", stat("", record.data));
    opened("open-empty", open("", O_RDONLY, 0));
    say("stat-under-file", stat("jaic-probe/f/x", record.data));
    say("stat-trailing-slash", stat("jaic-probe/f/", record.data));
    say("stat-dotdot-missing", stat("jaic-probe/missing/../f", record.data));
    say("stat-dotdot-file", stat("jaic-probe/f/../f", record.data));
    say("stat-dot-file", stat("jaic-probe/f/.", record.data));
    say("stat-dotdot", stat("jaic-probe/../jaic-probe/./f", record.data));
    say("stat-folder-slash", stat("jaic-probe/", record.data));
    opened("open-trailing-slash", open("jaic-probe/f/", O_RDONLY, 0));
    opened("create-trailing-slash", open("jaic-probe/new/", O_WRONLY | O_CREAT, 420));
    say("mkdir-trailing-slash", mkdir("jaic-probe/d/", 448));
    say("mkdir-under-missing", mkdir("jaic-probe/no/d", 448));
    say("rmdir-trailing-slash", rmdir("jaic-probe/d/"));

    unlink("jaic-probe/f");
}

main :: () {
    mkdir("jaic-probe", 448);
    path_lookup();
    rmdir("jaic-probe");
}

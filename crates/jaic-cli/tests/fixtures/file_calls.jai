// Ours: what the C library's file calls answer in the sandbox (`-os wasm`) and on Linux, which `file_calls.rs` compares.
// Every call is declared here, so the program runs in both worlds from the same source.
libc :: #system_library "libc";

open :: (path: *u8, flags: s32, mode: u32) -> s32 #foreign libc;
close :: (fd: s32) -> s32 #foreign libc;
stat :: (path: *u8, record: *u8) -> s32 #foreign libc;
mkdir :: (path: *u8, mode: u32) -> s32 #foreign libc;
rmdir :: (path: *u8) -> s32 #foreign libc;
unlink :: (path: *u8) -> s32 #foreign libc;
symlink :: (target: *u8, path: *u8) -> s32 #foreign libc;
mkdtemp :: (template: *u8) -> *u8 #foreign libc;
read :: (fd: s32, buffer: *u8, count: u64) -> s64 #foreign libc;
lseek :: (fd: s32, offset: s64, whence: s32) -> s64 #foreign libc;
fstat :: (fd: s32, record: *u8) -> s32 #foreign libc;
link :: (from: *u8, to: *u8) -> s32 #foreign libc;
getcwd :: (buffer: *u8, size: u64) -> *u8 #foreign libc;
fopen :: (path: *u8, mode: *u8) -> *void #foreign libc;
fread :: (buffer: *u8, size: u64, count: u64, stream: *void) -> u64 #foreign libc;
fwrite :: (buffer: *u8, size: u64, count: u64, stream: *void) -> u64 #foreign libc;
ferror :: (stream: *void) -> s32 #foreign libc;
rewind :: (stream: *void) #foreign libc;
fclose :: (stream: *void) -> s32 #foreign libc;
lstat :: (path: *u8, record: *u8) -> s32 #foreign libc;
opendir :: (path: *u8) -> *void #foreign libc;
readdir :: (folder: *void) -> *u8 #foreign libc;
closedir :: (folder: *void) -> s32 #foreign libc;
__errno_location :: () -> *s32 #foreign libc;

#import "Basic";

O_RDONLY :: 0;
O_WRONLY :: 1;
O_RDWR :: 2;
O_CREAT :: 0x40;
O_EXCL :: 0x80;
O_DIRECTORY :: 0x10000;
O_NOFOLLOW :: 0x20000;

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

open_flags :: () {
    close(open("jaic-probe/f", O_WRONLY | O_CREAT, 420));
    mkdir("jaic-probe/d", 493);
    symlink("f", "jaic-probe/l");
    symlink("missing", "jaic-probe/dangling");

    opened("file-as-directory", open("jaic-probe/f", O_DIRECTORY, 0));
    opened("missing-as-directory", open("jaic-probe/none", O_DIRECTORY, 0));
    opened("folder-as-directory", open("jaic-probe/d", O_DIRECTORY, 0));
    opened("link-no-follow", open("jaic-probe/l", O_NOFOLLOW, 0));
    opened("link-followed", open("jaic-probe/l", O_RDONLY, 0));
    opened("create-exclusive-link", open("jaic-probe/dangling", O_WRONLY | O_CREAT | O_EXCL, 420));
    opened("create-exclusive-folder", open("jaic-probe/d", O_CREAT | O_EXCL, 420));
    opened("create-over-folder", open("jaic-probe/d", O_CREAT, 420));
    opened("create-through-link", open("jaic-probe/dangling", O_WRONLY | O_CREAT, 420));
    say("made-through-link", stat("jaic-probe/missing", record.data));

    unlink("jaic-probe/missing");
    unlink("jaic-probe/dangling");
    unlink("jaic-probe/l");
    unlink("jaic-probe/f");
    rmdir("jaic-probe/d");
}

// Owner-only modes, which no usual umask changes.
permissions :: () {
    mode :: (what: string, path: *u8) {
        stat(path, record.data);
        bits := (cast(*u32) (record.data + 24)).*;
        print("%: %\n", what, bits & 4095);
    }

    close(open("jaic-probe/f", O_WRONLY | O_CREAT, 384));
    mkdir("jaic-probe/d", 448);
    mode("private-file", "jaic-probe/f");
    mode("private-folder", "jaic-probe/d");
    close(open("jaic-probe/f", O_WRONLY | O_CREAT, 256));
    mode("mode-of-an-old-file", "jaic-probe/f");

    template: [24] u8;
    text := "jaic-probe/t-XXXXXX\0";

    memcpy(template.data, text.data, text.count);
    made := mkdtemp(template.data);
    if made {
        mode("temporary-folder", made);
        rmdir(made);
    }

    unlink("jaic-probe/f");
    rmdir("jaic-probe/d");
}

folder_names :: () {
    mkdir("jaic-probe/d", 448);
    say("unlink-folder", unlink("jaic-probe/d"));
    say("link-folder", link("jaic-probe/d", "jaic-probe/e"));
    rmdir("jaic-probe/d");
}

working_directory :: () {
    buffer: [4096] u8;
    real := getcwd(buffer.data, 4096);
    made := getcwd(null, 0);

    print("allocated: %\n", made != null && to_string(made) == to_string(real));
    say("size-too-small", cast(s64) getcwd(null, 1));
    say("buffer-of-no-size", cast(s64) getcwd(buffer.data, 0));
}

stream_modes :: () {
    opens :: (what: string, mode: *u8) {
        stream := fopen("jaic-probe/f", mode);
        say(what, ifx stream then cast(s64) 0 else -1);
        if stream fclose(stream);
    }

    opens("mode-unknown", "z");
    opens("mode-new", "w");
    opens("write-exclusive", "wx");
    opens("append-exclusive", "ax");

    buffer: [4] u8;
    stream := fopen("jaic-probe/f", "w");

    print("read-a-writer: % %\n", fread(buffer.data, 1, 4, stream), ferror(stream) != 0);
    rewind(stream);
    print("after-rewind: %\n", ferror(stream) != 0);
    fclose(stream);

    stream = fopen("jaic-probe/f", "r");
    print("write-a-reader: % %\n", fwrite(buffer.data, 1, 4, stream), ferror(stream) != 0);
    fclose(stream);
    unlink("jaic-probe/f");
}

// What `readdir` says of each name, which `lstat` must agree with.
listing :: () {
    mkdir("jaic-probe/d", 448);
    close(open("jaic-probe/f", O_WRONLY | O_CREAT, 384));
    symlink("f", "jaic-probe/l");

    names := string.["f", "d", "l"];
    for name: names {
        folder := opendir("jaic-probe");

        defer closedir(folder);

        while true {
            entry := readdir(folder);
            if !entry break;
            if to_string(entry + 19) != name continue;

            lstat(tprint("jaic-probe/%\0", name).data, record.data);
            inode := (cast(*u64) entry).*;

            print("%: type % same-inode %\n", name, entry[18], inode == (cast(*u64) (record.data + 8)).*);
        }
    }

    unlink("jaic-probe/l");
    unlink("jaic-probe/f");
    rmdir("jaic-probe/d");
}

// Last, because it closes standard input.
descriptors :: () {
    buffer: [4] u8;
    folder := open("jaic-probe", O_RDONLY, 0);

    say("read-a-folder", read(folder, buffer.data, 4));
    close(folder);
    say("seek-closed", lseek(999, 0, 0));
    say("seek-before-start", lseek(folder, -1, 0));

    say("stat-of-input", fstat(0, record.data));
    say("close-input", close(0));
    say("close-input-again", close(0));
    say("stat-of-closed-input", fstat(0, record.data));
    say("read-closed-input", read(0, buffer.data, 4));
}

main :: () {
    mkdir("jaic-probe", 448);
    path_lookup();
    open_flags();
    permissions();
    folder_names();
    listing();
    stream_modes();
    working_directory();
    descriptors();
    rmdir("jaic-probe");
}

// Preserve the Linux public record/constants. ARM64 uses a complete
// private kernel record and syscall definitions, then explicitly marshals it.
#if OS == .ANDROID {
    // The value [mmap] returns on failure. The Android header spells it with a function-like macro, which the
    // generator does not expand.
    // Sources: [@lucidvisionsnet/wayland-xkb-bindings-jai, example.jai:61]
    MAP_FAILED :: cast,trunc(*void) -1;
}

#if OS == .LINUX {
    // Fills `buf` with the status of the file at `path`, following symbolic links.
    //
    // Returns 0 on success and a nonzero value on failure, with the cause in `errno`. Defined on Linux;
    // other platforms declare the C library's own `stat`.
    // Sources: [@gmoshkin/dotfiles, jai/aliases.jai:95]
    stat :: (path: *u8, buf: *stat_t) -> s64 {
        #if CPU == .ARM64 {
            if !buf return Kernel.read_path(path, null, false);

            native: Kernel.Kernel_Stat;
            result := Kernel.read_path(path, *native, false);

            if result == 0 binding_copy_kernel_stat(buf, native);

            return result;
        } else #if ARCHITECTURE == .X86 || ARCHITECTURE == .ARM {
            return cast(s64) time64_stat(path, buf);
        } else #if ARCHITECTURE == .S390X || ARCHITECTURE == .POWERPC64 {
            return cast(s64) c_stat(path, buf);
        } else {
            return syscall(SYS_stat, path, buf);
        }
    }

    // Fills `buf` with the status of the file at `path`; when `path` is a symbolic link, describes the link
    // itself.
    //
    // Returns 0 on success and a nonzero value on failure, with the cause in `errno`.
    // Sources: [@yasinkaraaslan/focus, src/file_filters.jai:446]
    lstat :: (path: *u8, buf: *stat_t) -> s64 {
        #if CPU == .ARM64 {
            if !buf return Kernel.read_path(path, null, true);

            native: Kernel.Kernel_Stat;
            result := Kernel.read_path(path, *native, true);

            if result == 0 binding_copy_kernel_stat(buf, native);

            return result;
        } else #if ARCHITECTURE == .X86 || ARCHITECTURE == .ARM {
            return cast(s64) time64_lstat(path, buf);
        } else #if ARCHITECTURE == .S390X || ARCHITECTURE == .POWERPC64 {
            return cast(s64) c_lstat(path, buf);
        } else {
            return syscall(SYS_lstat, path, buf);
        }
    }

    // Fills `buf` with the status of the open file `fd`.
    //
    // Returns 0 on success and a nonzero value on failure, with the cause in `errno`.
    // Sources: [@goldhorizon/focal, modules/File_Async/thread_pool.jai:494]
    fstat :: (fd: s32, buf: *stat_t) -> s64 {
        #if CPU == .ARM64 {
            if !buf return Kernel.read_fd(fd, null);

            native: Kernel.Kernel_Stat;
            result := Kernel.read_fd(fd, *native);

            if result == 0 binding_copy_kernel_stat(buf, native);

            return result;
        } else #if ARCHITECTURE == .X86 || ARCHITECTURE == .ARM {
            return cast(s64) time64_fstat(fd, buf);
        } else #if ARCHITECTURE == .S390X || ARCHITECTURE == .POWERPC64 {
            return cast(s64) c_fstat(fd, buf);
        } else {
            return syscall(SYS_fstat, fd, buf);
        }
    }
}

#scope_file
// 32-bit Linux has no `stat` system call with a 64-bit `time_t`: the C library's own entry points
// (what `<sys/stat.h>` links to there) fill the record.
#if OS == .LINUX && (ARCHITECTURE == .X86 || ARCHITECTURE == .ARM) {
    c_library :: #library,system "c";

    time64_stat :: (path: *u8, buf: *stat_t) -> s32 #foreign c_library "__stat64_time64";
    time64_lstat :: (path: *u8, buf: *stat_t) -> s32 #foreign c_library "__lstat64_time64";
    time64_fstat :: (fd: s32, buf: *stat_t) -> s32 #foreign c_library "__fstat64_time64";
}

// s390x and powerpc64 call the C library's `stat`, which fills the declared record on every
// host, including the interpreter's emulated library.
#if OS == .LINUX && (ARCHITECTURE == .S390X || ARCHITECTURE == .POWERPC64) {
    c_library :: #library,system "c";

    c_stat :: (path: *u8, buf: *stat_t) -> s32 #foreign c_library "stat";
    c_lstat :: (path: *u8, buf: *stat_t) -> s32 #foreign c_library "lstat";
    c_fstat :: (fd: s32, buf: *stat_t) -> s32 #foreign c_library "fstat";
}

#if OS == .LINUX && CPU == .ARM64 {
    Kernel :: #import "internal/bindings/linux-arm64-kernel";

    binding_copy_kernel_stat :: (destination: *stat_t, native: Kernel.Kernel_Stat) {
        converted: stat_t;
        converted.st_dev = native.st_dev;
        converted.st_ino = native.st_ino;
        converted.st_nlink = native.st_nlink;
        converted.st_mode = native.st_mode;
        converted.st_uid = native.st_uid;
        converted.st_gid = native.st_gid;
        converted.st_rdev = native.st_rdev;
        converted.st_size = native.st_size;
        converted.st_blksize = native.st_blksize;
        converted.st_blocks = native.st_blocks;
        converted.st_atim.tv_sec = native.st_atime;
        converted.st_atim.tv_nsec = cast(s64) native.st_atime_nsec;
        converted.st_mtim.tv_sec = native.st_mtime;
        converted.st_mtim.tv_nsec = cast(s64) native.st_mtime_nsec;
        converted.st_ctim.tv_sec = native.st_ctime;
        converted.st_ctim.tv_nsec = cast(s64) native.st_ctime_nsec;
        <<destination = converted;
    }
}

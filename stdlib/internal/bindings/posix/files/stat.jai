// Written by hand beside the generated declarations: `stat`, `lstat` and `fstat` on Linux, which the 64-bit ARM kernel
// fills in its own record. The other CPUs call the C library's, which the generated part declares as `c_stat`,
// `c_lstat` and `c_fstat` under the names the headers link them to (`__stat64_time64` on a 32-bit CPU).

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
        } else {
            return cast(s64) c_stat(path, buf);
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
        } else {
            return cast(s64) c_lstat(path, buf);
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
        } else {
            return cast(s64) c_fstat(fd, buf);
        }
    }
}

#scope_file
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
        destination.* = converted;
    }
}

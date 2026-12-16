// Private address-space operations shared by bulk allocators.
#if OS == .WINDOWS {
    page_size :: () -> s64 {
        info: Windows_Api.SYSTEM_INFO;
        Windows_Api.GetSystemInfo(*info);
        return cast(s64) info.dwPageSize;
    }

    reserve :: (bytes: u64) -> *u8 {
        return cast(*u8) Windows_Api.VirtualAlloc(null, bytes, Windows_Api.MEM_RESERVE, Windows_Api.PAGE_NOACCESS);
    }

    commit :: (start: *u8, bytes: u64) -> bool {
        return Windows_Api.VirtualAlloc(start, bytes, Windows_Api.MEM_COMMIT, Windows_Api.PAGE_READWRITE) == start;
    }

    read_only :: (start: *u8, bytes: u64) -> bool {
        previous: u32;
        return Windows_Api.VirtualProtect(start, bytes, Windows_Api.PAGE_READONLY, *previous) != 0;
    }

    release :: (start: *u8, bytes: u64) -> bool {
        return Windows_Api.VirtualFree(start, 0, Windows_Api.MEM_RELEASE) != 0;
    }
} else #if OS == .MACOS || OS == .LINUX || OS == .ANDROID {
    page_size :: () -> s64 {
        return Posix_Api.sysconf(Posix_Api._SC_PAGESIZE);
    }

    reserve :: (bytes: u64) -> *u8 {
        memory := Posix_Api.mmap(null, cast(Posix_Api.size_t) bytes, Posix_Api.PROT_NONE, Posix_Api.MAP_PRIVATE | Posix_Api.MAP_ANONYMOUS, -1, 0);
        if memory == Posix_Api.MAP_FAILED return null;
        return cast(*u8) memory;
    }

    commit :: (start: *u8, bytes: u64) -> bool {
        return Posix_Api.mprotect(start, cast(Posix_Api.size_t) bytes, Posix_Api.PROT_READ | Posix_Api.PROT_WRITE) == 0;
    }

    read_only :: (start: *u8, bytes: u64) -> bool {
        return Posix_Api.mprotect(start, cast(Posix_Api.size_t) bytes, Posix_Api.PROT_READ) == 0;
    }

    release :: (start: *u8, bytes: u64) -> bool {
        return Posix_Api.munmap(start, cast(Posix_Api.size_t) bytes) == 0;
    }
}

#scope_file
#if OS == .WINDOWS Windows_Api :: #import "internal/bindings/windows-api";
#if OS == .MACOS || OS == .LINUX || OS == .ANDROID Posix_Api :: #import "internal/bindings/posix-core";

//! The sandbox's private anonymous mappings (`mmap`, `mprotect` and `munmap`) and Windows
//! reservations (`VirtualAlloc`, `VirtualProtect` and `VirtualFree`). Each reserves real host
//! address space (`interp::host_pages`).
use super::*;
use crate::interp::errno::Errno;

/// A 32-bit Linux program's `mmap` links to `mmap64` (64-bit file offsets); the sandbox answers both.
#[test]
fn mmap64_maps_like_mmap() {
    let mut h = host();

    h.darwin_files = cfg!(target_os = "macos");
    let flags = if h.darwin_files {
        2 | 0x1000
    } else {
        2 | 0x20
    };
    let page = virtual_memory::page_size();
    let at = call(&mut h, "mmap64", &[0, page, 3, flags, u64::MAX, 0]);

    assert_ne!(at, u64::MAX);
    assert_eq!(call(&mut h, "munmap", &[at, page]), 0);
}

/// Unmapping the middle of a mapping keeps both ends and their bytes; the hole is no longer
/// the program's.
#[test]
fn unmapping_part_of_a_mapping_keeps_the_rest() {
    let mut h = host();

    h.darwin_files = cfg!(target_os = "macos");
    let flags = if h.darwin_files {
        2 | 0x1000
    } else {
        2 | 0x20
    };
    let page = virtual_memory::page_size();
    let at = call(&mut h, "mmap", &[0, 3 * page, 3, flags, u64::MAX, 0]);

    assert_ne!(at, u64::MAX);
    // The three pages were just mapped readable and writable.
    let memory = crate::program_memory::ProgramMemory::for_tests();
    let byte = |addr: u64| memory.load(crate::ir::Ty::I8, crate::program_memory::HostAddr(addr));

    assert_eq!(byte(at + page), 0);
    memory.store(crate::ir::Ty::I8, crate::program_memory::HostAddr(at), 7);
    memory.store(
        crate::ir::Ty::I8,
        crate::program_memory::HostAddr(at + 2 * page),
        9,
    );
    assert_eq!(call(&mut h, "munmap", &[at + page, page]), 0);
    // The first and last pages are still mapped.
    assert_eq!(byte(at), 7);
    assert_eq!(byte(at + 2 * page), 9);
    assert_eq!(call(&mut h, "mprotect", &[at + page, page, 1]), u64::MAX);
    assert_eq!(errno(&h), Errno::INVAL.0);
    assert_eq!(call(&mut h, "mprotect", &[at + 2 * page, page, 1]), 0);
    assert_eq!(call(&mut h, "munmap", &[at, page]), 0);
    assert_eq!(call(&mut h, "munmap", &[at + 2 * page, page]), 0);
}

#[test]
fn anonymous_mappings_share_one_total_cap_per_host() {
    const ENOMEM: u32 = 12;
    let mut h = host();

    h.darwin_files = cfg!(target_os = "macos");
    let flags = if h.darwin_files {
        2 | 0x1000
    } else {
        2 | 0x20
    };
    let map = |h: &mut SandboxHost, len: u64| call(h, "mmap", &[0, len, 3, flags, u64::MAX, 0]);
    let page = virtual_memory::page_size();

    // Without a lower limit the cap is `MAX_MAPPED_BYTES`; a refused request maps nothing.
    assert_eq!(
        map(&mut h, virtual_memory::MAX_MAPPED_BYTES + page),
        u64::MAX
    );
    assert_eq!(errno(&h), ENOMEM);
    // A cap of a few pages: Windows commits what is mapped, and a test should not commit the
    // real 1 GiB cap.
    let half = 2 * page;

    h.map_limit = Some(2 * half);

    // One request over the cap is refused outright.
    assert_eq!(map(&mut h, 2 * half + page), u64::MAX);
    assert_eq!(errno(&h), ENOMEM);

    let first = map(&mut h, half);
    let second = map(&mut h, half);

    assert_ne!(first, u64::MAX);
    assert_ne!(second, u64::MAX);
    // The total, not each request, is capped.
    assert_eq!(map(&mut h, page), u64::MAX);
    assert_eq!(errno(&h), ENOMEM);

    // Unmapping gives the bytes back, whole or in part.
    assert_eq!(call(&mut h, "munmap", &[first, half]), 0);
    let again = map(&mut h, page);

    assert_ne!(again, u64::MAX);
    assert_eq!(call(&mut h, "munmap", &[second, page]), 0);
    assert_eq!(call(&mut h, "munmap", &[again, page]), 0);
}

#[test]
#[allow(
    clippy::disallowed_methods,
    reason = "the sandbox's records are read back from host memory"
)]
fn windows_virtual_memory_reserves_commits_protects_and_frees() {
    use super::guest::write_u32;
    let mut h = host();
    let mut info = [0u8; 48];

    call(&mut h, "GetSystemInfo", &[info.as_mut_ptr() as u64]);
    let page = u64::from(u32::from_le_bytes(info[4..8].try_into().unwrap()));

    assert_eq!(page, crate::interp::host_pages::page_size() as u64);
    assert_eq!(u32::from_le_bytes(info[32..36].try_into().unwrap()), 1);

    let (reserve, commit, release) = (0x2000, 0x1000, 0x8000);
    let (no_access, read_only, read_write) = (1, 2, 4);
    let base = call(&mut h, "VirtualAlloc", &[0, 16 * page, reserve, no_access]);

    assert_ne!(base, 0);
    let mut old = 0u32;
    let old_at = &raw mut old as u64;

    // Reserved pages have no protection to change until they are committed.
    assert_eq!(
        call(&mut h, "VirtualProtect", &[base, page, read_only, old_at]),
        0
    );
    assert_eq!(call(&mut h, "GetLastError", &[]), 487);

    let second = base + page;

    assert_eq!(
        call(&mut h, "VirtualAlloc", &[second, 8, commit, read_write]),
        second
    );
    assert_eq!(read_u32(second + 4), 0);
    write_u32(second + 4, 7);
    assert_eq!(
        call(&mut h, "VirtualProtect", &[second, page, read_only, old_at]),
        1
    );
    assert_eq!(u64::from(old), read_write);
    assert_eq!(read_u32(second + 4), 7);

    // Past the reservation, a range inside it, and executable pages are refused.
    assert_eq!(
        call(
            &mut h,
            "VirtualAlloc",
            &[base + 16 * page, page, commit, read_write]
        ),
        0
    );
    assert_eq!(call(&mut h, "GetLastError", &[]), 487);
    assert_eq!(call(&mut h, "VirtualFree", &[second, 0, release]), 0);
    assert_eq!(
        call(&mut h, "VirtualAlloc", &[0, page, reserve | commit, 0x40]),
        0
    );
    assert_eq!(call(&mut h, "GetLastError", &[]), 87);

    assert_eq!(call(&mut h, "VirtualFree", &[base, 0, release]), 1);
    assert_eq!(call(&mut h, "VirtualFree", &[base, 0, release]), 0);
}

#[test]
fn windows_reservations_share_one_total_cap() {
    let mut h = host();
    let half = crate::interp::windows_memory::MAX_RESERVED_BYTES / 2;
    let first = call(&mut h, "VirtualAlloc", &[0, half, 0x2000, 1]);
    let second = call(&mut h, "VirtualAlloc", &[0, half, 0x2000, 1]);

    assert_ne!(first, 0);
    assert_ne!(second, 0);
    assert_eq!(call(&mut h, "VirtualAlloc", &[0, 1, 0x2000, 1]), 0);
    assert_eq!(call(&mut h, "GetLastError", &[]), 8);
    assert_eq!(call(&mut h, "VirtualFree", &[first, 0, 0x8000]), 1);
    assert_ne!(call(&mut h, "VirtualAlloc", &[0, 1, 0x2000, 1]), 0);
}

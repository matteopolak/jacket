//! The server process's resident memory, for the `jai/programs` status.
#![allow(unsafe_code)]

/// Bytes of physical memory the process holds right now, or `None` where the system does not
/// say (or this platform has no reader).
///
/// ```ignore
/// let mib = resident_bytes().map(|b| b >> 20);
/// ```
pub(crate) fn resident_bytes() -> Option<u64> {
    imp::resident_bytes()
}

#[cfg(target_os = "linux")]
mod imp {
    /// `/proc/self/statm`'s second field is the resident pages.
    pub(super) fn resident_bytes() -> Option<u64> {
        let text = std::fs::read_to_string("/proc/self/statm").ok()?;
        let pages: u64 = text.split_whitespace().nth(1)?.parse().ok()?;

        Some(pages * rustix::param::page_size() as u64)
    }
}

#[cfg(target_vendor = "apple")]
mod imp {
    /// `MACH_TASK_BASIC_INFO`'s record, in the order the kernel fills it.
    #[repr(C)]
    #[derive(Default)]
    struct TaskBasicInfo {
        virtual_size: u64,
        resident_size: u64,
        resident_size_max: u64,
        user_time: [i32; 2],
        system_time: [i32; 2],
        policy: i32,
        suspend_count: i32,
    }

    const MACH_TASK_BASIC_INFO: u32 = 20;

    unsafe extern "C" {
        static mach_task_self_: u32;
        fn task_info(task: u32, flavor: u32, info: *mut TaskBasicInfo, count: *mut u32) -> i32;
    }

    pub(super) fn resident_bytes() -> Option<u64> {
        let mut info = TaskBasicInfo::default();
        let mut count = (size_of::<TaskBasicInfo>() / size_of::<u32>()) as u32;

        // SAFETY: `info` is a writable record of `count` 32-bit words, as `task_info` needs for
        // this flavour; `mach_task_self_` is the process's own task port.
        let status = unsafe {
            task_info(
                mach_task_self_,
                MACH_TASK_BASIC_INFO,
                &raw mut info,
                &raw mut count,
            )
        };

        (status == 0).then_some(info.resident_size)
    }
}

#[cfg(not(any(target_os = "linux", target_vendor = "apple")))]
mod imp {
    pub(super) fn resident_bytes() -> Option<u64> {
        None
    }
}

#[cfg(test)]
mod tests {
    #[cfg(any(target_os = "linux", target_vendor = "apple"))]
    #[test]
    fn a_running_process_holds_some_memory() {
        let bytes = super::resident_bytes().expect("this platform reports it");

        assert!(bytes > 1 << 20, "{bytes}");
    }
}

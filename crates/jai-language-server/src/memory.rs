//! The server process's memory, for the `jai/programs` status: what it holds and what is in RAM.
#![allow(unsafe_code)]

/// The process's memory in bytes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Memory {
    /// What the process holds: live private memory, whether it sits in RAM, is compressed by the
    /// system or is swapped out. This is the number a memory limit compares with.
    pub(crate) footprint: u64,
    /// What is in RAM right now. Idle pages the system compresses or swaps leave it, so it can
    /// be far below the footprint.
    pub(crate) resident: u64,
}

/// The process's footprint and resident bytes, or `None` where the system does not say (or this
/// platform has no reader).
///
/// ```ignore
/// let held_mib = read().map(|m| m.footprint >> 20);
/// ```
pub(crate) fn read() -> Option<Memory> {
    Some(Memory {
        footprint: imp::footprint_bytes()?,
        resident: imp::resident_bytes()?,
    })
}

#[cfg(target_os = "linux")]
mod imp {
    /// `/proc/self/statm`'s second field is the resident pages.
    pub(super) fn resident_bytes() -> Option<u64> {
        let text = std::fs::read_to_string("/proc/self/statm").ok()?;
        let pages: u64 = text.split_whitespace().nth(1)?.parse().ok()?;

        Some(pages * rustix::param::page_size() as u64)
    }

    /// Anonymous resident memory plus what is swapped out (`RssAnon` and `VmSwap` of
    /// `/proc/self/status`, in kB): the private memory the process holds, without the mapped
    /// files it merely has paged in.
    pub(super) fn footprint_bytes() -> Option<u64> {
        let text = std::fs::read_to_string("/proc/self/status").ok()?;

        Some(status_field(&text, "RssAnon:")? + status_field(&text, "VmSwap:").unwrap_or(0))
    }

    /// The bytes of a `Name:   123 kB` line.
    pub(super) fn status_field(text: &str, name: &str) -> Option<u64> {
        let line = text.lines().find_map(|l| l.strip_prefix(name))?;

        Some(line.split_whitespace().next()?.parse::<u64>().ok()? * 1024)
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
        fn task_info(task: u32, flavor: u32, info: *mut core::ffi::c_void, count: *mut u32) -> i32;
    }

    /// `TASK_VM_INFO`'s record as 64-bit words, which is how the kernel lays it out up to
    /// `phys_footprint`; later fields only grow the record, so the buffer has room to spare.
    const TASK_VM_INFO: u32 = 22;
    const PHYS_FOOTPRINT_WORD: usize = 18;

    /// `phys_footprint`: the pages the process owns, resident or compressed, which is what
    /// Activity Monitor's Memory column and `footprint` report.
    pub(super) fn footprint_bytes() -> Option<u64> {
        let mut words = [0u64; 64];
        let mut count = (words.len() * 2) as u32;

        // SAFETY: `words` is a writable buffer of `count` 32-bit words, at least as large as the
        // `TASK_VM_INFO` record, which the kernel fills up to the size it knows.
        let status = unsafe {
            task_info(
                mach_task_self_,
                TASK_VM_INFO,
                words.as_mut_ptr().cast(),
                &raw mut count,
            )
        };

        (status == 0 && count as usize > PHYS_FOOTPRINT_WORD * 2)
            .then_some(words[PHYS_FOOTPRINT_WORD])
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
                (&raw mut info).cast(),
                &raw mut count,
            )
        };

        (status == 0).then_some(info.resident_size)
    }
}

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    /// `PrivateUsage`: the committed private memory, whether it is in the working set or paged out.
    pub(super) fn footprint_bytes() -> Option<u64> {
        // SAFETY: the record is plain integers, for which zero is a value.
        let mut counters: PROCESS_MEMORY_COUNTERS_EX = unsafe { core::mem::zeroed() };

        counters.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;

        // SAFETY: `PROCESS_MEMORY_COUNTERS_EX` starts with a `PROCESS_MEMORY_COUNTERS`, which
        // the call accepts with `cb` naming the larger size; `GetCurrentProcess` is a
        // pseudo-handle that needs no closing.
        let done = unsafe {
            GetProcessMemoryInfo(
                GetCurrentProcess(),
                (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>(),
                counters.cb,
            )
        };

        (done != 0).then_some(counters.PrivateUsage as u64)
    }

    pub(super) fn resident_bytes() -> Option<u64> {
        let mut counters = PROCESS_MEMORY_COUNTERS {
            cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            PageFaultCount: 0,
            PeakWorkingSetSize: 0,
            WorkingSetSize: 0,
            QuotaPeakPagedPoolUsage: 0,
            QuotaPagedPoolUsage: 0,
            QuotaPeakNonPagedPoolUsage: 0,
            QuotaNonPagedPoolUsage: 0,
            PagefileUsage: 0,
            PeakPagefileUsage: 0,
        };

        // SAFETY: `counters` is a writable record whose `cb` is its size, as the call needs;
        // `GetCurrentProcess` is a pseudo-handle that needs no closing.
        let done =
            unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &raw mut counters, counters.cb) };

        (done != 0).then_some(counters.WorkingSetSize as u64)
    }
}

#[cfg(not(any(target_os = "linux", target_vendor = "apple", windows)))]
mod imp {
    pub(super) fn footprint_bytes() -> Option<u64> {
        None
    }

    pub(super) fn resident_bytes() -> Option<u64> {
        None
    }
}

#[cfg(test)]
mod tests {
    #[cfg(any(target_os = "linux", target_vendor = "apple", windows))]
    #[test]
    fn a_running_process_holds_some_memory() {
        let memory = super::read().expect("this platform reports it");

        assert!(memory.resident > 1 << 20, "{memory:?}");
        // A test process can hold less than a MiB of private memory; the growth test checks size.
        assert!(memory.footprint > 0, "{memory:?}");
    }

    #[cfg(any(target_os = "linux", target_vendor = "apple", windows))]
    #[test]
    fn both_numbers_grow_with_memory_the_process_touches() {
        let before = super::read().expect("this platform reports it");
        let block = vec![1u8; 64 << 20];

        std::hint::black_box(&block);

        let during = super::read().expect("this platform reports it");

        assert!(
            during.footprint >= before.footprint + (48 << 20),
            "{before:?} -> {during:?}"
        );
        assert!(
            during.resident >= before.resident + (48 << 20),
            "{before:?} -> {during:?}"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn reads_a_status_line_in_kilobytes() {
        let text = "Name:\tjailsp\nRssAnon:\t   12 kB\nVmSwap:\t 3 kB\n";

        assert_eq!(super::imp::status_field(text, "RssAnon:"), Some(12 * 1024));
        assert_eq!(super::imp::status_field(text, "VmSwap:"), Some(3 * 1024));
        assert_eq!(super::imp::status_field(text, "VmRSS:"), None);
    }
}

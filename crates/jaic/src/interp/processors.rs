//! What compile-time code built for another OS is told about this machine's processors, through
//! the calls of its own system: the logical processors, which are counted as cores too, since
//! the count of physical ones is not portable.
use super::errno::Errno;
use super::sandbox::guest::{read_uint, write_uint};

/// The logical processors this process may run on.
pub(super) fn count() -> u64 {
    std::thread::available_parallelism().map_or(1, |count| count.get() as u64)
}

/// Darwin's `sysctlbyname(name, old, old_length, new, new_length)` for the processor counts.
/// `None` for another name or a write, which are not answered; `Err` holds Linux's `errno`.
pub(super) fn sysctl(args: &[u64]) -> Option<Result<(), Errno>> {
    let arg = |i: usize| args.get(i).copied().unwrap_or(0);
    let (name, old, length, new) = (arg(0), arg(1), arg(2), arg(3));

    if name == 0 || new != 0 {
        return None;
    }

    let name: Vec<u8> = (0..128)
        .map(|i| read_uint(name + i, 1) as u8)
        .take_while(|&byte| byte != 0)
        .collect();

    match name.as_slice() {
        b"hw.ncpu" | b"hw.activecpu" | b"hw.logicalcpu" | b"hw.physicalcpu" => {}
        // The machine says nothing of performance levels, as a Mac with one kind of core.
        level if level.starts_with(b"hw.perflevel") => return Some(Err(Errno::NOENT)),
        _ => return None,
    }

    if length == 0 {
        return Some(Ok(()));
    }

    let room = read_uint(length, 8);

    write_uint(length, 8, 4);

    if old != 0 {
        if room < 4 {
            return Some(Err(Errno::NOMEM));
        }

        write_uint(old, 4, count());
    }

    Some(Ok(()))
}

/// The bytes of one `SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX` of a core with one processor.
#[cfg(unix)]
const CORE_RECORD: u64 = 48;

/// The records `GetLogicalProcessorInformationEx` gives for `RelationProcessorCore`: one for
/// each logical processor, all of one efficiency class. `false` when the `*length` bytes at
/// `buffer` are too few; `*length` is then the bytes needed.
#[cfg(unix)]
pub(super) fn core_records(buffer: u64, length: u64) -> bool {
    use super::sandbox::guest::fill;

    let processors = count();
    let needed = processors * CORE_RECORD;
    let room = read_uint(length, 4);

    write_uint(length, 4, needed);

    if buffer == 0 || room < needed {
        return false;
    }

    for processor in 0..processors {
        let record = buffer + processor * CORE_RECORD;

        // `Relationship` 0 and `Size`, then one group mask at the end.
        fill(record, 0, CORE_RECORD as usize);
        write_uint(record + 4, 4, CORE_RECORD);
        write_uint(record + 30, 2, 1);
        write_uint(record + 32, 8, 1 << (processor % 64));
        write_uint(record + 40, 2, processor / 64);
    }

    true
}

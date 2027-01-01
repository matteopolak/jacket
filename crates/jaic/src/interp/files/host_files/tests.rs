//! The calls, made as a program makes them, on this machine's own files.
use std::path::Path;

use super::super::calls::{self, FileCall};
use super::*;
use crate::interp::errno::Errno;
use crate::interp::posix::records::{S_IFDIR, S_IFREG};
use crate::interp::sandbox::guest::read_uint;
/// Linux's 'result too large'.
use crate::interp::sandbox::guest::use_host_memory_laid_out;
use crate::layout::DataLayout;
use crate::target::{TargetCpu, TargetOs};

/// A folder of one test's own, removed when it ends. `test-support`'s cannot be used in a test
/// inside this crate (see its documentation).
struct Folder(std::path::PathBuf);

impl Folder {
    fn new(label: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("jaic-{label}-{}", std::process::id()));

        std::fs::create_dir_all(&path).expect("make a scratch folder");
        Folder(path)
    }

    fn join(&self, name: &str) -> std::path::PathBuf {
        self.0.join(name)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A program's side of the calls: its strings, buffers and the machine's answers.
struct Program {
    files: HostLibrary,
    abi: PosixAbi,
    /// NUL-terminated strings the program holds the addresses of. A `Vec`, not a `CString`: moving
    /// the latter into this list would end the life of an address already taken (Miri).
    strings: Vec<Vec<u8>>,
}

impl Program {
    fn new(os: TargetOs) -> Program {
        // The program is the x86-64 one `abi` names, whose records a 32-bit or big-endian
        // host lays out differently for itself.
        use_host_memory_laid_out(DataLayout::lp64_little());
        Program {
            files: HostLibrary::default(),
            abi: PosixAbi::of(os, TargetCpu::X64).expect("a POSIX target"),
            strings: Vec::new(),
        }
    }

    fn string(&mut self, text: &str) -> u64 {
        let text = std::ffi::CString::new(text).expect("no zero byte");
        let text = text.into_bytes_with_nul();
        let address = text.as_ptr() as u64;

        self.strings.push(text);
        address
    }

    /// The path the program would hold for the machine's `path`.
    fn path(&mut self, path: &Path) -> u64 {
        let text = path.to_str().expect("a path in Unicode").replace('\\', "/");

        self.string(&text)
    }

    /// `None` when the call has no answer here.
    fn answer(&mut self, call: FileCall, args: &[u64]) -> Option<Result<u64, Errno>> {
        let mut world = HostWorld::new(&mut self.files, self.abi, None);
        let answer = calls::answer(&mut world, call, args)?;

        Some(answer.map_err(|failed| failed.errno))
    }

    fn call(&mut self, call: FileCall, args: &[u64]) -> Result<u64, Errno> {
        self.answer(call, args).expect("an answered call")
    }

    fn open(&mut self, path: &Path, mode: &str) -> Result<u64, Errno> {
        let (path, mode) = (self.path(path), self.string(mode));

        self.call(FileCall::StreamOpen, &[path, mode])
    }

    fn write(&mut self, stream: u64, bytes: &[u8]) {
        let args = [bytes.as_ptr() as u64, 1, bytes.len() as u64, stream];

        assert_eq!(
            self.call(FileCall::StreamWrite, &args),
            Ok(bytes.len() as u64)
        );
    }

    fn read(&mut self, stream: u64, most: usize) -> Vec<u8> {
        let mut bytes = vec![0u8; most];
        let args = [bytes.as_mut_ptr() as u64, 1, most as u64, stream];
        let got = self.call(FileCall::StreamRead, &args).expect("a read");

        bytes.truncate(got as usize);
        bytes
    }
}

/// Releases a block the calls gave the program, as its `free` does.
#[allow(unsafe_code, reason = "calls the C library's allocator")]
fn free(address: u64) {
    unsafe extern "C" {
        fn free(block: *mut std::ffi::c_void);
    }

    // SAFETY: `address` is a block `c_allocate` made, released once.
    unsafe { free(address as *mut std::ffi::c_void) }
}

#[allow(unsafe_code, reason = "reads a string the calls wrote")]
fn text_at(address: u64) -> String {
    // SAFETY: a zero-terminated string the program was given.
    let text = unsafe { std::ffi::CStr::from_ptr(address as *const std::ffi::c_char) };

    text.to_str().expect("text").to_string()
}

#[test]
fn a_stream_keeps_every_byte_and_moves_as_the_program_asks() {
    for os in [TargetOs::Linux, TargetOs::MacOS] {
        let dir = Folder::new(&format!("host-files-stream-{os:?}"));
        let file = dir.join("data.txt");
        let mut program = Program::new(os);

        assert_eq!(program.open(&file, "rb"), Err(Errno::NOENT));

        let stream = program.open(&file, "wb").expect("create");

        program.write(stream, b"one\ntwo\r\n");
        assert_eq!(program.call(FileCall::StreamClose, &[stream]), Ok(0));
        // No line end is translated, whatever the machine.
        assert_eq!(std::fs::read(&file).unwrap(), b"one\ntwo\r\n");

        let stream = program.open(&file, "r+b").expect("reopen");

        assert_eq!(program.call(FileCall::StreamSeek, &[stream, 0, 2]), Ok(0));
        assert_eq!(program.call(FileCall::StreamTell, &[stream]), Ok(9));
        assert_eq!(program.call(FileCall::StreamSeek, &[stream, 4, 0]), Ok(0));
        assert_eq!(program.read(stream, 3), b"two");
        assert_eq!(program.call(FileCall::StreamAtEnd, &[stream]), Ok(0));
        assert_eq!(program.read(stream, 100), b"\r\n");
        assert_eq!(program.call(FileCall::StreamAtEnd, &[stream]), Ok(1));
        assert_eq!(program.call(FileCall::StreamFailed, &[stream]), Ok(0));
        assert_eq!(program.call(FileCall::StreamClose, &[stream]), Ok(0));
        assert_eq!(
            program.call(FileCall::StreamClose, &[stream]),
            Err(Errno::BADF)
        );
    }
}

#[test]
fn folders_are_made_listed_renamed_and_removed() {
    for os in [TargetOs::Linux, TargetOs::MacOS] {
        let dir = Folder::new(&format!("host-files-folders-{os:?}"));
        let mut program = Program::new(os);
        let folder = program.path(&dir.join("sub"));
        let inside = dir.join("sub/a.txt");

        assert_eq!(
            program.call(FileCall::MakeDirectory, &[folder, 0o777]),
            Ok(0)
        );
        assert_eq!(
            program.call(FileCall::MakeDirectory, &[folder, 0o777]),
            Err(Errno::EXIST)
        );

        let stream = program.open(&inside, "wb").expect("create");

        program.call(FileCall::StreamClose, &[stream]).unwrap();
        assert_eq!(
            program.call(FileCall::RemoveDirectory, &[folder]),
            Err(Errno::NOTEMPTY)
        );

        let handle = program.call(FileCall::OpenDirectory, &[folder]).unwrap();
        let mut names = Vec::new();

        loop {
            let entry = program.call(FileCall::ReadDirectory, &[handle]).unwrap();

            if entry == 0 {
                break;
            }

            // `d_name` is at 21 on macOS and 19 on Linux.
            names.push(text_at(
                entry
                    + if os == TargetOs::MacOS {
                        21
                    } else {
                        19
                    },
            ));
        }

        names.sort();
        assert_eq!(names, [".", "..", "a.txt"]);
        assert_eq!(program.call(FileCall::CloseDirectory, &[handle]), Ok(0));

        let (old, new) = (program.path(&inside), program.path(&dir.join("sub/b.txt")));

        assert_eq!(program.call(FileCall::Rename, &[old, new]), Ok(0));
        assert_eq!(program.call(FileCall::Unlink, &[old]), Err(Errno::NOENT));
        assert_eq!(program.call(FileCall::Unlink, &[new]), Ok(0));
        assert_eq!(program.call(FileCall::RemoveDirectory, &[folder]), Ok(0));
    }
}

#[test]
fn stat_tells_a_folder_from_a_file_with_the_programs_record() {
    for (os, mode_at, mode_bytes, size_at) in
        [(TargetOs::Linux, 24, 4, 48), (TargetOs::MacOS, 4, 2, 96)]
    {
        let dir = Folder::new(&format!("host-files-stat-{os:?}"));
        let file = dir.join("five");

        std::fs::write(&file, "12345").unwrap();
        let mut program = Program::new(os);
        let mut record = [0u64; 32];
        let out = record.as_mut_ptr() as u64;
        let (file, folder) = (program.path(&file), program.path(&dir.0));

        assert_eq!(program.call(FileCall::Stat, &[file, out]), Ok(0));
        assert_eq!(
            read_uint(out + mode_at, mode_bytes) as u32 & 0o170_000,
            S_IFREG
        );
        assert_eq!(read_uint(out + size_at, 8), 5);
        assert_eq!(program.call(FileCall::LinkStat, &[folder, out]), Ok(0));
        assert_eq!(
            read_uint(out + mode_at, mode_bytes) as u32 & 0o170_000,
            S_IFDIR
        );
    }
}

#[test]
fn paths_the_program_reads_are_absolute_with_forward_slashes() {
    let dir = Folder::new("host-files-paths");
    let file = dir.join("here");

    std::fs::write(&file, "").unwrap();
    let mut program = Program::new(TargetOs::Linux);
    let path = program.path(&file);
    let full = program.call(FileCall::RealPath, &[path, 0]).unwrap();
    let resolved = text_at(full);

    assert!(
        resolved.starts_with('/') && !resolved.contains('\\'),
        "{resolved}"
    );
    assert!(resolved.ends_with("/here"), "{resolved}");
    // What it reads names the same file.
    assert_eq!(
        program.call(FileCall::Stat, &[full, [0u64; 32].as_mut_ptr() as u64]),
        Ok(0)
    );

    let mut small = [0u8; 2];
    let args = [small.as_mut_ptr() as u64, 2];

    assert_eq!(
        program.call(FileCall::WorkingDirectory, &args),
        Err(Errno::RANGE)
    );

    let cwd = program.call(FileCall::WorkingDirectory, &[0, 0]).unwrap();

    assert!(text_at(cwd).starts_with('/'));
    free(cwd);
    free(full);
}

#[test]
fn descriptors_read_write_seek_and_truncate() {
    let dir = Folder::new("host-files-descriptors");
    let mut program = Program::new(TargetOs::Linux);
    let path = program.path(&dir.join("d"));
    // `O_RDWR | O_CREAT | O_EXCL`.
    let number = program.call(FileCall::Open, &[path, 0o302, 0o644]).unwrap();

    assert_eq!(
        program.call(FileCall::Open, &[path, 0o302, 0o644]),
        Err(Errno::EXIST)
    );
    let args = [number, b"abcdef".as_ptr() as u64, 6];

    assert_eq!(program.call(FileCall::Write, &args), Ok(6));
    assert_eq!(program.call(FileCall::Truncate, &[number, 3]), Ok(0));
    assert_eq!(program.call(FileCall::Seek, &[number, 1, 0]), Ok(1));

    let mut bytes = [0u8; 8];
    let args = [number, bytes.as_mut_ptr() as u64, 8];

    assert_eq!(program.call(FileCall::Read, &args), Ok(2));
    assert_eq!(&bytes[..2], b"bc");
    assert_eq!(program.call(FileCall::Lock, &[number, 2 | 4]), Ok(0));
    assert_eq!(program.call(FileCall::Lock, &[number, 8]), Ok(0));
    assert_eq!(program.call(FileCall::Sync, &[number]), Ok(0));
    assert_eq!(program.call(FileCall::Close, &[number]), Ok(0));
    assert_eq!(program.call(FileCall::Close, &[number]), Err(Errno::BADF));
}

#[cfg(windows)]
#[test]
fn the_machine_reads_a_drive_path_the_program_wrote() {
    for written in ["/C:/work/out", "C:/work/out"] {
        assert_eq!(crate::interp::host_path(written), Path::new("C:/work/out"));
    }

    assert_eq!(crate::interp::host_path(""), Path::new(""));
}

// Windows has one permission a program can set.
#[cfg(windows)]
#[test]
fn a_call_that_cannot_be_answered_faithfully_has_no_answer() {
    let dir = Folder::new("host-files-refused");
    let file = dir.join("mode");

    std::fs::write(&file, "").unwrap();

    let mut program = Program::new(TargetOs::Linux);
    let path = program.path(&file);
    let answer = program.answer(FileCall::ChangeMode, &[path, 0o700]);

    assert_eq!(answer, None);
    assert_eq!(program.call(FileCall::ChangeMode, &[path, 0o644]), Ok(0));
}

#[test]
fn a_name_under_a_file_is_not_a_directory() {
    let dir = Folder::new("host-files-under");
    let file = dir.join("file");

    std::fs::write(&file, "").unwrap();

    let mut program = Program::new(TargetOs::Linux);
    let under = program.path(&file.join("below"));
    let args = [under, [0u64; 32].as_mut_ptr() as u64];

    assert_eq!(program.call(FileCall::Stat, &args), Err(Errno::NOTDIR));
}

#[cfg(windows)]
#[test]
fn a_linux_name_matches_only_in_its_own_case() {
    let dir = Folder::new("host-files-case");

    std::fs::write(dir.join("Readme"), "").unwrap();

    for (os, found) in [
        (TargetOs::Linux, Err(Errno::NOENT)),
        (TargetOs::MacOS, Ok(0)),
    ] {
        let mut program = Program::new(os);
        let path = program.path(&dir.join("README"));
        let args = [path, [0u64; 32].as_mut_ptr() as u64];

        assert_eq!(program.call(FileCall::Stat, &args), found, "{os:?}");
    }
}

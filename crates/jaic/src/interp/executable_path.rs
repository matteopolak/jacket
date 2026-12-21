//! `jaic -interp`'s answer to "where is my executable": the program asks the OS
//! (`_NSGetExecutablePath`, `readlink("/proc/self/exe")`, `GetModuleFileNameW(null)`), which
//! would name `jaic` itself. With `Interp::run_executable` set, these calls instead report the
//! executable `jaic` would write, so a program that finds its data next to itself
//! (`join(path_strip_filename(get_path_of_running_executable()), "../assets")`) runs the same
//! either way. Compile-time code gets the compiler's own path, as with any compiler, answered
//! here rather than by the OS so it is the same when the target's C library is not the host's
//! (a Linux target's `readlink` on a macOS host).
//!
//! The same goes for the command line on Windows: `Runtime_Support` reads the arguments again
//! from `GetCommandLineW` (the C runtime's `argv` is in the ANSI code page), which would give
//! `jaic file.jai -interp -- ...`. While `run_executable` is set it gets `Interp::run_arguments`
//! quoted so that `CommandLineToArgvW` splits them back unchanged.
use super::{Interp, Res};
use crate::interp::word_or_zero;
use crate::ir::Ty;

/// Is `symbol` one of the queries `executable_path_foreign` can answer?
pub(super) fn handles(symbol: &str) -> bool {
    matches!(
        symbol,
        "_NSGetExecutablePath" | "readlink" | "GetModuleFileNameW" | "GetCommandLineW"
    )
}

impl Interp {
    /// The executable-path queries `run_executable` answers. `None`: not one of them (or no
    /// substitution), so the call goes to the OS.
    pub(super) fn executable_path_foreign(
        &mut self,
        symbol: &str,
        args: &[u64],
    ) -> Option<Res<Vec<u64>>> {
        if !handles(symbol) {
            return None;
        }

        let path = if self.compile_time {
            // Compile-time code is not handed a substituted command line.
            if symbol == "GetCommandLineW" {
                return None;
            }

            std::env::current_exe().ok()?.to_string_lossy().into_owned()
        } else {
            self.run_executable.clone()?
        };
        let arg = |i: usize| word_or_zero(args, i);
        let result = match symbol {
            // int _NSGetExecutablePath(char *buf, uint32_t *size): -1 and the size needed
            // when the buffer is too small.
            "_NSGetExecutablePath" => (|| {
                let needed = path.len() as u64 + 1;
                let size = self.load(Ty::I32, arg(1))?;

                if arg(0) == 0 || size < needed {
                    self.store(Ty::I32, arg(1), needed)?;
                    return Ok(u32::MAX as u64);
                }

                self.write_bytes(arg(0), path.as_bytes())?;
                self.store(Ty::I8, arg(0) + path.len() as u64, 0)?;
                Ok(0)
            })(),
            // ssize_t readlink(const char *path, char *buf, size_t cap): no terminator, cut
            // to `cap`.
            "readlink" if self.c_string(arg(0)).ok()? == "/proc/self/exe" => (|| {
                let bytes = &path.as_bytes()[..path.len().min(arg(2) as usize)];

                self.write_bytes(arg(1), bytes)?;
                Ok(bytes.len() as u64)
            })(),
            // DWORD GetModuleFileNameW(HMODULE module, WCHAR *buf, DWORD cap) for the
            // executable (module null): when cut, `cap` characters and the result `cap`.
            "GetModuleFileNameW" if arg(0) == 0 => (|| {
                let wide: Vec<u16> = path.encode_utf16().collect();
                let cap = arg(2) as usize;

                if cap == 0 {
                    return Ok(0);
                }

                let fits = wide.len() < cap;
                let count = if fits {
                    wide.len()
                } else {
                    cap - 1
                };

                for (i, unit) in wide[..count].iter().enumerate() {
                    self.store(Ty::I16, arg(1) + 2 * i as u64, *unit as u64)?;
                }

                self.store(Ty::I16, arg(1) + 2 * count as u64, 0)?;
                Ok(if fits {
                    wide.len() as u64
                } else {
                    cap as u64
                })
            })(),
            // LPWSTR GetCommandLineW(void): the program's arguments, not jaic's.
            "GetCommandLineW" => Ok(self.run_command_line()),
            _ => return None,
        };

        Some(result.map(|value| vec![value]))
    }

    /// The program's command line as UTF-16 text in program memory, made once: null when
    /// memory is out.
    fn run_command_line(&mut self) -> u64 {
        if let Some(address) = self.run_command_line {
            return address;
        }

        // An omitted argv vector means no caller-supplied arguments. Windows
        // still has an executable name; an empty command line would make
        // Shell32 return the compiler's real path instead of the program's.
        // Supplied argv (including explicit empty strings) stays unchanged.
        let arguments = if self.run_arguments.is_empty() {
            self.run_executable.as_slice()
        } else {
            &self.run_arguments
        };
        let mut wide: Vec<u16> = windows_command_line(arguments).encode_utf16().collect();

        wide.push(0);
        let mut bytes = vec![0u8; wide.len() * 2];

        for (unit, slot) in wide.iter().zip(bytes.chunks_mut(2)) {
            self.layout.write_uint(slot, u64::from(*unit));
        }

        let address = self.keep(&bytes, 2).unwrap_or(0);

        self.run_command_line = Some(address);
        address
    }

    fn write_bytes(&self, address: u64, bytes: &[u8]) -> Res<()> {
        for (i, byte) in bytes.iter().enumerate() {
            self.store(Ty::I8, address + i as u64, *byte as u64)?;
        }

        Ok(())
    }

    /// The UTF-16 text at `address` up to its terminator.
    pub(super) fn wide_string(&self, address: u64) -> Res<String> {
        let mut units = Vec::new();

        loop {
            let unit = self.load(Ty::I16, address + 2 * units.len() as u64)? as u16;

            if unit == 0 {
                break;
            }

            units.push(unit);
        }

        Ok(String::from_utf16_lossy(&units))
    }

    pub(super) fn c_string(&self, address: u64) -> Res<String> {
        let mut bytes = Vec::new();

        loop {
            let byte = self.load(Ty::I8, address + bytes.len() as u64)? as u8;

            if byte == 0 {
                break;
            }

            bytes.push(byte);
        }

        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}

/// `args` as one Windows command line that `CommandLineToArgvW` splits back into `args`. The
/// first argument (the program) is read up to the next quote with no escapes; the others treat
/// backslashes before a quote as escapes.
pub(super) fn windows_command_line(args: &[String]) -> String {
    let mut line = String::new();

    for (index, arg) in args.iter().enumerate() {
        if index > 0 {
            line.push(' ');
        }

        let plain = !arg.is_empty() && !arg.contains([' ', '\t', '\n', '\x0b', '"']);

        if plain {
            line.push_str(arg);
        } else if index == 0 {
            line.push('"');
            line.push_str(arg);
            line.push('"');
        } else {
            line.push('"');
            let mut backslashes = 0;

            for c in arg.chars() {
                match c {
                    '\\' => backslashes += 1,
                    '"' => {
                        line.extend(std::iter::repeat_n('\\', 2 * backslashes + 1));
                        line.push('"');
                        backslashes = 0;
                    }
                    _ => {
                        line.extend(std::iter::repeat_n('\\', backslashes));
                        line.push(c);
                        backslashes = 0;
                    }
                }
            }

            line.extend(std::iter::repeat_n('\\', 2 * backslashes));
            line.push('"');
        }
    }

    line
}

#[cfg(test)]
mod tests {
    use super::windows_command_line;
    use crate::interp::Interp;
    use crate::ir::Ty;

    fn wide_text(interp: &Interp, address: u64) -> String {
        let mut units = Vec::new();

        loop {
            let unit = interp
                .load(Ty::I16, address + 2 * units.len() as u64)
                .unwrap() as u16;

            if unit == 0 {
                break;
            }

            units.push(unit);
        }

        String::from_utf16(&units).unwrap()
    }

    #[test]
    fn omitted_interpreter_arguments_still_name_the_windows_executable() {
        let mut interp = Interp::native(crate::layout::DataLayout::host());

        interp.compile_time = false;
        interp.run_executable = Some(r"C:\program files\雪\probe.exe".into());
        let address = interp
            .executable_path_foreign("GetCommandLineW", &[])
            .unwrap()
            .unwrap()[0];

        assert_eq!(
            wide_text(&interp, address),
            r#""C:\program files\雪\probe.exe""#
        );
    }

    /// A program with 4-byte pointers gets its command line in its own memory: an address in
    /// its window, not the host's.
    #[test]
    fn the_command_line_of_a_32_bit_program_is_in_its_memory() {
        use crate::target::{Target, TargetCpu, TargetOs};
        let layout = Target::new(TargetOs::Windows, TargetCpu::X86).data_layout();
        let mut interp = Interp::native(layout);

        interp.compile_time = false;
        interp.run_executable = Some(r"C:\probe.exe".into());
        let address = interp
            .executable_path_foreign("GetCommandLineW", &[])
            .unwrap()
            .unwrap()[0];

        assert!(address != 0 && address < 1 << 32, "{address:#x}");
        assert_eq!(wide_text(&interp, address), r"C:\probe.exe");
    }

    #[test]
    fn command_line_parser_keeps_native_success_and_error_semantics() {
        let mut interp = Interp::native(crate::layout::DataLayout::host());

        interp.compile_time = false;
        interp.run_executable = Some(r"C:\probe.exe".into());
        let address = interp
            .executable_path_foreign("GetCommandLineW", &[])
            .unwrap()
            .unwrap()[0];
        let mut count: i32 = -1;

        // Argument parsing must reach Shell32. A virtual executable is not an
        // allocation failure, and the runtime must never need to accept NULL.
        assert!(
            interp
                .executable_path_foreign("CommandLineToArgvW", &[address, (&raw mut count) as u64])
                .is_none()
        );
        assert_eq!(count, -1);
    }

    #[test]
    fn explicit_program_arguments_are_not_replaced_by_the_executable_path() {
        for args in [
            vec!["provided.jai", "雪😀", "", "quote\" slash\\"],
            vec!["", "explicit empty argv zero"],
        ] {
            let mut interp = Interp::native(crate::layout::DataLayout::host());

            interp.compile_time = false;
            interp.run_executable = Some(r"C:\probe.exe".into());
            interp.run_arguments = args.into_iter().map(String::from).collect();
            let expected = windows_command_line(&interp.run_arguments);
            let address = interp
                .executable_path_foreign("GetCommandLineW", &[])
                .unwrap()
                .unwrap()[0];

            assert_eq!(wide_text(&interp, address), expected);
        }
    }

    fn line(args: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(std::string::ToString::to_string).collect();
        windows_command_line(&args)
    }

    #[test]
    fn quotes_only_what_command_line_to_argv_would_split() {
        assert_eq!(line(&[r"C:\a\prog.jai", "x", "y"]), r"C:\a\prog.jai x y");
        assert_eq!(line(&[r"C:\my dir\p.jai", ""]), r#""C:\my dir\p.jai" """#);
        assert_eq!(line(&["p", "two words", r"dir\"]), r#"p "two words" dir\"#);
        assert_eq!(line(&["p", r"my dir\"]), r#"p "my dir\\""#);
        assert_eq!(
            line(&["p", r#"say "hi""#, r#"a\"b"#]),
            r#"p "say \"hi\"" "a\\\"b""#
        );
        assert_eq!(line(&["p", r"c:\path\file"]), r"p c:\path\file");
    }
}

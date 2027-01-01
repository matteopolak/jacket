//! The Win32 calls on files and folders, their handles and searches, and file views: paths,
//! rights and error numbers translated to and from [`Files`](super::Files).
use super::{
    FILE_APPEND_DATA, FILE_HANDLES, FILE_READ_DATA, FILE_WRITE_DATA, Fd, FileDetails, Files,
    GENERIC_ALL, GENERIC_READ, GENERIC_WRITE, Handle, INVALID_FILE_ATTRIBUTES, OBJECT_HANDLES,
    Open, STATUS_END_OF_FILE, Whence, WinError, WinRequest, WindowsBackend, WindowsCalls,
    ZeroedBlock, contents, copy_file, counted, cut_at_position, cwd, details, exists_file,
    final_path, is_dir, join, list, put_wide_path, seek_overlapped, wide_string, windows_error,
    write_bytes, write_u32, write_u64, write_units,
};

impl WindowsCalls {
    /// Directories and file names.
    pub(super) fn windows_paths(
        &mut self,
        backend: &mut impl WindowsBackend,
        request: &WinRequest,
    ) -> Option<u64> {
        use WinRequest as R;


        Some(match *request {
            R::GetCurrentDirectoryW {
                capacity,
                buffer_at,
            } => put_wide_path(&cwd(backend.files()), buffer_at.0, u64::from(capacity)),
            R::SetCurrentDirectoryW {
                path_at,
            } => {
                let path = self.wide_path(backend, path_at.0);

                if !is_dir(backend.files(), &path) {
                    return Some(self.fail(WinError::PATH_NOT_FOUND));
                }

                let result = backend.files().set_working_directory(path.as_bytes());
                self.win_result(result)
            }
            R::GetFullPathNameW {
                path_at,
                capacity,
                buffer_at,
                file_part_at,
            } => {
                let path = self.wide_path(backend, path_at.0);

                if file_part_at.0 != 0 {
                    write_u64(file_part_at.0, 0);
                }

                put_wide_path(&path, buffer_at.0, u64::from(capacity))
            }
            // No path here has a short name, so an existing one is its own long one.
            R::GetLongPathNameW {
                path_at,
                buffer_at,
                capacity,
            } => {
                let path = self.wide_path(backend, path_at.0);

                if details(backend.files(), &path).is_none() {
                    return Some(self.fail(WinError::FILE_NOT_FOUND));
                }

                put_wide_path(&wide_string(path_at.0), buffer_at.0, u64::from(capacity))
            }
            R::GetFileAttributesW {
                path_at,
            } => {
                let path = self.wide_path(backend, path_at.0);

                if let Some(details) = details(backend.files(), &path) {
                    details.attributes as u64
                } else {
                    self.last_error = WinError::FILE_NOT_FOUND;
                    INVALID_FILE_ATTRIBUTES
                }
            }
            R::GetFileAttributesExW {
                path_at,
                level,
                record_at,
            } => {
                let path = self.wide_path(backend, path_at.0);
                let Some(details) = details(backend.files(), &path) else {
                    return Some(self.fail(WinError::FILE_NOT_FOUND));
                };

                if level != 0 || record_at.0 == 0 {
                    return Some(self.fail(WinError::INVALID_PARAMETER));
                }

                let out = record_at.0;

                write_u32(out, details.attributes);
                write_u64(out + 4, details.created);
                write_u64(out + 12, details.accessed);
                write_u64(out + 20, details.written);
                write_u32(out + 28, (details.size >> 32) as u32);
                write_u32(out + 32, details.size as u32);
                1
            }
            R::CopyFileW {
                from_at,
                to_at,
                keep_existing,
            } => {
                let first = self.wide_path(backend, from_at.0);
                let second = self.wide_path(backend, to_at.0);

                if keep_existing != 0 && exists_file(backend.files(), &second) {
                    return Some(self.fail(WinError::FILE_EXISTS));
                }

                let result = copy_file(backend.files(), &first, &second);
                self.win_result(result)
            }
            R::CreateHardLinkW {
                link_at,
                existing_at,
                security: _,
            } => {
                let link = self.wide_path(backend, link_at.0);
                let existing = self.wide_path(backend, existing_at.0);
                let result = backend
                    .files()
                    .hard_link(existing.as_bytes(), link.as_bytes());

                self.win_result(result)
            }
            R::CreateDirectoryW {
                path_at,
                security: _,
            } => {
                let path = self.wide_path(backend, path_at.0);

                if is_dir(backend.files(), &path) || exists_file(backend.files(), &path) {
                    return Some(self.fail(WinError::ALREADY_EXISTS));
                }

                let result = backend.files().make_directory(path.as_bytes(), 0o777);
                self.win_result(result)
            }

            R::RemoveDirectoryW {
                path_at,
            } => {
                let path = self.wide_path(backend, path_at.0);
                let result = backend.files().remove_directory(path.as_bytes());

                self.win_result(result)
            }
            R::DeleteFileW {
                path_at,
            } => {
                let path = self.wide_path(backend, path_at.0);
                let result = backend.files().unlink(path.as_bytes());

                self.win_result(result)
            }

            R::MoveFileExW {
                from_at,
                to_at,
                flags,
            } => {
                // Without MOVEFILE_REPLACE_EXISTING an existing target stays.
                let replace = flags & 1 != 0;

                self.move_file(backend, from_at.0, to_at.0, replace)
            }
            R::MoveFileW {
                from_at,
                to_at,
            } => self.move_file(backend, from_at.0, to_at.0, false),
            _ => return None,
        })
    }

    /// File handles, the standard handles, directory searches, and what the sandbox refuses.
    pub(super) fn windows_handles(
        &mut self,
        backend: &mut impl WindowsBackend,
        request: &WinRequest,
    ) -> Option<u64> {
        use WinRequest as R;


        Some(match *request {
            R::FlushFileBuffers {
                file,
            } => {
                let Some(fd) = self.handle_fd(backend, file) else {
                    return Some(self.fail(WinError::INVALID_HANDLE));
                };
                let result = backend.files().sync(fd);

                self.win_result(result)
            }
            // Cuts or extends the file at the handle's current position.
            R::SetEndOfFile {
                file,
            } => {
                let Some(fd) = self.handle_fd(backend, file) else {
                    return Some(self.fail(WinError::INVALID_HANDLE));
                };
                let result = cut_at_position(backend.files(), fd);

                self.win_result(result)
            }
            R::GetFinalPathNameByHandleW {
                file,
                buffer_at,
                capacity,
                flags: _,
            } => {
                let Some(path) = self
                    .handle_fd(backend, file)
                    .and_then(|fd| final_path(backend.files(), fd))
                else {
                    return Some(self.fail(WinError::INVALID_HANDLE));
                };
                put_wide_path(&path, buffer_at.0, u64::from(capacity))
            }
            R::GetFileInformationByHandleEx {
                file,
                class,
                record_at,
                capacity,
            } => {
                if class != 18 || capacity < 24 {
                    return Some(self.fail(WinError::INVALID_PARAMETER));
                }

                let Some(details) = self
                    .handle_fd(backend, file)
                    .and_then(|fd| backend.files().descriptor_stat(fd).ok())
                    .map(|file| FileDetails::from(&file))
                else {
                    return Some(self.fail(WinError::INVALID_HANDLE));
                };

                write_units(record_at.0, &details.identity);
                1
            }
            R::CreateFileW {
                path_at,
                access,
                share: _,
                security: _,
                disposition,
                attributes: _,
                template: _,
            } => {
                let path = self.wide_path(backend, path_at.0);
                let access = u64::from(access);
                let write = access & (GENERIC_WRITE | GENERIC_ALL | FILE_WRITE_DATA) != 0;
                // The right to append alone writes at the end, wherever the position is.
                let append = !write && access & FILE_APPEND_DATA != 0;
                let read = access & (GENERIC_READ | GENERIC_ALL | FILE_READ_DATA) != 0;
                let (create, exclusive, truncate) = match disposition {
                    1 => (true, true, false),   // CREATE_NEW
                    2 => (true, false, true),   // CREATE_ALWAYS
                    4 => (true, false, false),  // OPEN_ALWAYS
                    5 => (false, false, true),  // TRUNCATE_EXISTING
                    _ => (false, false, false), // OPEN_EXISTING
                };

                // Windows cuts an existing file only for a handle that may write to it.
                if truncate && !create && !write {
                    self.last_error = WinError::INVALID_PARAMETER;
                    return Some(Handle::INVALID.0);
                }

                let open = Open {
                    // A handle with neither right asks about the file.
                    read: read || !(write || append),
                    write: write || append,
                    create,
                    exclusive,
                    truncate,
                    append,
                    ..Open::default()
                };

                match backend.files().open(path.as_bytes(), open, 0o666) {
                    Ok(fd) => fd.0 as u64 + FILE_HANDLES,
                    Err(failure) => {
                        self.last_error = windows_error(failure);
                        Handle::INVALID.0
                    }
                }
            }
            R::GetStdHandle {
                which,
            } => match which {
                0xFFFF_FFF6 => FILE_HANDLES,     // STD_INPUT_HANDLE
                0xFFFF_FFF5 => FILE_HANDLES + 1, // STD_OUTPUT_HANDLE
                0xFFFF_FFF4 => FILE_HANDLES + 2, // STD_ERROR_HANDLE
                _ => Handle::INVALID.0,
            },
            R::CloseHandle {
                object,
            } => {
                if self.mappings.remove(&object).is_some() {
                    return Some(1);
                }

                if self.finds.remove(&object).is_some() {
                    return Some(1);
                }

                match self.handle_fd(backend, object) {
                    Some(fd) if fd.0 > 2 => {
                        let result = backend.files().close(fd);

                        self.win_result(result)
                    }
                    Some(_) => 1,
                    None => self.fail(WinError::INVALID_HANDLE),
                }
            }
            R::ReadFile {
                file,
                buffer_at,
                wanted,
                done_at,
                overlapped_at,
            } => self.read_file(
                backend,
                file,
                buffer_at.0,
                wanted as usize,
                done_at.0,
                overlapped_at.0,
            ),
            R::WriteFile {
                file,
                buffer_at,
                wanted,
                done_at,
                overlapped_at,
            } => self.write_file(
                backend,
                file,
                buffer_at.0,
                wanted as usize,
                done_at.0,
                overlapped_at.0,
            ),
            R::GetFileSizeEx {
                file,
                size_at,
            } => {
                let Some(len) = self
                    .handle_fd(backend, file)
                    .and_then(|fd| backend.files().descriptor_stat(fd).ok())
                    .map(|file| file.size)
                else {
                    return Some(self.fail(WinError::INVALID_HANDLE));
                };

                write_u64(size_at.0, len);
                1
            }
            R::SetFilePointerEx {
                file,
                distance,
                position_at,
                method,
            } => {
                let Some(pos) = self.handle_fd(backend, file).and_then(|fd| {
                    let whence = match method {
                        0 => Whence::Start,
                        1 => Whence::Current,
                        2 => Whence::End,
                        _ => return None,
                    };

                    backend.files().seek(fd, distance as i64, whence).ok()
                }) else {
                    return Some(self.fail(WinError::INVALID_PARAMETER));
                };

                if position_at.0 != 0 {
                    write_u64(position_at.0, pos);
                }

                1
            }
            R::FindFirstFileW {
                pattern_at,
                data_at,
            } => self.find_first(backend, pattern_at.0, data_at.0),
            R::FindFirstFileExW {
                pattern_at,
                level: _,
                data_at,
                search: _,
                filter_at: _,
                flags: _,
            } => self.find_first(backend, pattern_at.0, data_at.0),
            R::FindNextFileW {
                find,
                data_at,
            } => self.find_next(backend, find, data_at.0),
            R::FindClose {
                find,
            } => {
                if self.finds.remove(&find).is_none() {
                    return Some(self.fail(WinError::INVALID_HANDLE));
                }

                1
            }
            // Nothing a sandboxed program runs may start another process or share memory
            // with one (see `pipe` and `shm_open`).
            R::CreatePipe {}
            | R::CreateProcessW {
                application_at: _,
                line_at: _,
                process_security: _,
                thread_security: _,
                inherit: _,
                flags: _,
                environment_at: _,
                directory_at: _,
                startup_at: _,
                information_at: _,
            }
            | R::CreateProcessA {
                application_at: _,
                line_at: _,
                process_security: _,
                thread_security: _,
                inherit: _,
                flags: _,
                environment_at: _,
                directory_at: _,
                startup_at: _,
                information_at: _,
            }
            | R::CreateFileMappingA {}
            | R::OpenFileMappingW {}
            | R::OpenFileMappingA {} => self.fail(WinError::ACCESS_DENIED),

            _ => return None,
        })
    }

    /// `FindNextFileW`: the next entry of the search, written at `data_at`.
    fn find_next(&mut self, backend: &mut impl WindowsBackend, find: Handle, data_at: u64) -> u64 {
        let Some(next) = self.finds.get_mut(&find).map(Vec::pop) else {
            return self.fail(WinError::INVALID_HANDLE);
        };
        let Some((path, is_dir)) = next else {
            return self.fail(WinError::NO_MORE_FILES);
        };
        let (dir, name) = path.rsplit_once('/').unwrap_or(("/", &path));
        let dir = if dir.is_empty() {
            "/"
        } else {
            dir
        };

        self.fill_find_data(backend, dir, name, is_dir, data_at);
        1
    }

    /// `ReadFile` on a file or the standard input.
    fn read_file(
        &mut self,
        backend: &mut impl WindowsBackend,
        file: Handle,
        buffer_at: u64,
        count: usize,
        done_at: u64,
        overlapped: u64,
    ) -> u64 {
        let Some(fd) = self.handle_fd(backend, file) else {
            return self.fail(WinError::INVALID_HANDLE);
        };

        if let Err(error) = seek_overlapped(backend.files(), fd, overlapped) {
            return self.fail(error);
        }

        let mut bytes = vec![0; count];
        let Ok(n) = backend.files().read(fd, &mut bytes) else {
            return self.fail(WinError::INVALID_HANDLE);
        };

        write_bytes(buffer_at, &bytes[..n]);

        if done_at != 0 {
            write_u32(done_at, n as u32);
        }

        if overlapped != 0 {
            // Only a read at an offset takes the end of the file for an error.
            if n == 0 && count != 0 {
                write_units(overlapped, &[STATUS_END_OF_FILE, 0]);
                return self.fail(WinError::HANDLE_EOF);
            }

            write_units(overlapped, &[0, n as u64]);
        }

        1
    }

    /// `WriteFile` on a file or a standard stream.
    fn write_file(
        &mut self,
        backend: &mut impl WindowsBackend,
        file: Handle,
        buffer_at: u64,
        len: usize,
        done_at: u64,
        overlapped: u64,
    ) -> u64 {
        let bytes = counted(buffer_at, len as i64, 1);
        let written = match self.handle_fd(backend, file) {
            Some(fd @ Fd(1 | 2)) => {
                backend.write(&bytes, fd.0 == 2);
                Some(len)
            }
            Some(fd) => {
                if let Err(error) = seek_overlapped(backend.files(), fd, overlapped) {
                    return self.fail(error);
                }

                backend.files().write(fd, &bytes).ok()
            }
            None => None,
        };
        let Some(n) = written else {
            return self.fail(WinError::INVALID_HANDLE);
        };

        if done_at != 0 {
            write_u32(done_at, n as u32);
        }

        if overlapped != 0 {
            write_units(overlapped, &[0, n as u64]);
        }

        1
    }

    fn move_file(
        &mut self,
        backend: &mut impl WindowsBackend,
        from_at: u64,
        to_at: u64,
        replace: bool,
    ) -> u64 {
        let (from, to) = (
            self.wide_path(backend, from_at),
            self.wide_path(backend, to_at),
        );

        if !replace && exists_file(backend.files(), &to) {
            return self.fail(WinError::ALREADY_EXISTS);
        }

        let result = backend.files().rename(from.as_bytes(), to.as_bytes());
        self.win_result(result)
    }

    /// `FindFirstFile*`: the search handle, with the first entry written at `out`.
    fn find_first(&mut self, backend: &mut impl WindowsBackend, pattern_at: u64, out: u64) -> u64 {
        // `dir/*`, `dir/*.*` or one exact name.
        let pattern = self.wide_path(backend, pattern_at);
        let (dir, name) = pattern.rsplit_once('/').unwrap_or(("/", &pattern));
        let dir = if dir.is_empty() {
            "/"
        } else {
            dir
        };
        let mut entries: Vec<(String, bool)> = if name == "*" || name == "*.*" {
            let mut all = vec![(".".to_string(), true), ("..".to_string(), true)];

            all.extend(list(backend.files(), dir));
            all
        } else {
            let path = join(dir, name);

            if is_dir(backend.files(), &path) {
                vec![(name.to_string(), true)]
            } else if exists_file(backend.files(), &path) {
                vec![(name.to_string(), false)]
            } else {
                Vec::new()
            }
        };

        if entries.is_empty() || !is_dir(backend.files(), dir) {
            self.last_error = WinError::FILE_NOT_FOUND;
            return Handle::INVALID.0;
        }

        let (first, is_dir) = entries.remove(0);

        self.fill_find_data(backend, dir, &first, is_dir, out);
        self.next_find += 1;
        let handle = Handle(OBJECT_HANDLES + self.next_find);
        let rest = entries
            .into_iter()
            .rev()
            .map(|(n, d)| (join(dir, &n), d))
            .collect();

        self.finds.insert(handle, rest);
        handle.0
    }

    /// Read-only views of files; no process-shared or anonymous mappings.
    pub(super) fn windows_mappings(
        &mut self,
        backend: &mut impl WindowsBackend,
        request: &WinRequest,
    ) -> Option<u64> {
        use WinRequest as R;


        Some(match *request {
            // Only unnamed, read-only file mappings are supported. Anonymous or shared
            // mappings retain the sandbox's refusal; views own a snapshot until unmapped.
            R::CreateFileMappingW {
                file,
                security: _,
                protection,
                size_high,
                size_low,
                name_at,
            } => {
                if protection != 2 || size_high != 0 || size_low != 0 || name_at.0 != 0 {
                    return Some(self.fail(WinError::ACCESS_DENIED));
                }

                let Some(bytes) = self
                    .handle_fd(backend, file)
                    .and_then(|fd| contents(backend.files(), fd))
                else {
                    return Some(self.fail(WinError::ACCESS_DENIED));
                };

                self.next_find += 1;
                let handle = Handle(OBJECT_HANDLES + self.next_find);

                self.mappings.insert(handle, bytes);
                handle.0
            }
            R::MapViewOfFile {
                mapping,
                access,
                offset_high,
                offset_low,
                wanted,
            } => {
                let Some(bytes) = self.mappings.get(&mapping) else {
                    return Some(self.fail(WinError::INVALID_HANDLE));
                };

                if access != 4 {
                    return Some(self.fail(WinError::ACCESS_DENIED));
                }

                let offset = (u64::from(offset_high) << 32) | u64::from(offset_low);
                let Some(rest) = usize::try_from(offset).ok().and_then(|n| bytes.get(n..)) else {
                    return Some(self.fail(WinError::INVALID_PARAMETER));
                };
                let count = if wanted == 0 {
                    rest.len()
                } else {
                    wanted as usize
                };
                let Some(bytes) = rest.get(..count) else {
                    return Some(self.fail(WinError::INVALID_PARAMETER));
                };
                let Some(block) = ZeroedBlock::new(count.max(1), 8) else {
                    return Some(self.fail(WinError::ACCESS_DENIED));
                };
                let address = block.addr();

                crate::interp::sandbox::guest::write_bytes(address, bytes);
                self.views.insert(address, block);
                address
            }
            R::UnmapViewOfFile {
                view_at,
            } => {
                if self.views.remove(&view_at.0).is_some() {
                    1
                } else {
                    self.fail(WinError::INVALID_PARAMETER)
                }
            }
            _ => return None,
        })
    }
}

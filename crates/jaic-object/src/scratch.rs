//! The files a writer works through: section bytes and relocation records are spooled under the
//! scratch directory, patched a window at a time, and copied into the object.

use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::ObjectError;

/// The size of the window the in-place patcher keeps of a section.
const WINDOW: u64 = 1 << 20;

/// A file under the scratch directory that bytes are appended to; removed when dropped.
pub(crate) struct Spool {
    pub(crate) path: PathBuf,
    pub(crate) writer: Option<BufWriter<File>>,
    pub(crate) created: bool,
}

impl Spool {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self {
            path,
            writer: None,
            created: false,
        }
    }

    pub(crate) fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        if bytes.is_empty() {
            return Ok(());
        }

        if self.writer.is_none() {
            self.writer = Some(BufWriter::new(File::create(&self.path)?));
            self.created = true;
        }

        self.writer.as_mut().expect("opened above").write_all(bytes)
    }

    pub(crate) fn zeros(&mut self, mut n: u64) -> io::Result<()> {
        const Z: [u8; 4096] = [0; 4096];

        while n > 0 {
            let k = n.min(Z.len() as u64) as usize;

            self.write(&Z[..k])?;
            n -= k as u64;
        }

        Ok(())
    }

    /// Flushes and closes the writer; the file can be read after this.
    pub(crate) fn seal(&mut self) -> io::Result<()> {
        match self.writer.take() {
            Some(mut w) => w.flush(),
            None => Ok(()),
        }
    }

    pub(crate) fn reader(&self) -> io::Result<Option<BufReader<File>>> {
        if self.created {
            Ok(Some(BufReader::new(File::open(&self.path)?)))
        } else {
            Ok(None)
        }
    }
}

impl Drop for Spool {
    fn drop(&mut self) {
        self.writer = None;

        if self.created {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// A read-modify-write view of a section file, one window at a time.
pub(crate) struct Patcher {
    file: File,
    start: u64,
    buf: Vec<u8>,
    dirty: bool,
    len: u64,
}

impl Patcher {
    pub(crate) fn open(path: &Path, len: u64) -> io::Result<Self> {
        Ok(Self {
            file: File::options().read(true).write(true).open(path)?,
            start: 0,
            buf: Vec::new(),
            dirty: false,
            len,
        })
    }

    pub(crate) fn flush(&mut self) -> io::Result<()> {
        if self.dirty {
            self.file.seek(SeekFrom::Start(self.start))?;
            self.file.write_all(&self.buf)?;
            self.dirty = false;
        }

        Ok(())
    }

    /// The `n` bytes at `off`, in the window. The caller checked `off + n <= len`.
    pub(crate) fn field(&mut self, off: u64, n: u64) -> io::Result<&mut [u8]> {
        let inside = off >= self.start && off + n <= self.start + self.buf.len() as u64;

        if !inside {
            self.flush()?;
            self.start = off - off % WINDOW;
            let len = (WINDOW + 8).min(self.len - self.start) as usize;

            // Read into the buffer's spare room, without zeroing it first.
            self.buf.clear();
            self.buf.reserve(len);
            self.file.seek(SeekFrom::Start(self.start))?;
            (&mut self.file)
                .take(len as u64)
                .read_to_end(&mut self.buf)?;

            if self.buf.len() != len {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
        }

        self.dirty = true;
        let at = (off - self.start) as usize;

        Ok(&mut self.buf[at..at + n as usize])
    }
}

pub(crate) struct Wr {
    pub(crate) w: BufWriter<File>,
    pub(crate) pos: u64,
    pub(crate) path: PathBuf,
}

impl Wr {
    pub(crate) fn put(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.pos += bytes.len() as u64;
        self.w.write_all(bytes)
    }

    pub(crate) fn pad_to(&mut self, to: u64) -> io::Result<()> {
        let zero = [0u8; 64];

        while self.pos < to {
            let k = ((to - self.pos) as usize).min(zero.len());

            self.put(&zero[..k])?;
        }

        Ok(())
    }

    pub(crate) fn pad(&mut self, align: u64) -> io::Result<()> {
        self.pad_to(self.pos.next_multiple_of(align.max(1)))
    }
}

pub(crate) fn io_err(path: &Path) -> impl Fn(io::Error) -> ObjectError + '_ {
    move |source| ObjectError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// A name for one writer's scratch files that no other writer has, of this process or another.
pub(crate) fn tag(format: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);

    format!(
        "jaic-{format}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

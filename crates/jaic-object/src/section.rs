//! A section's bytes as the sink calls add them: each append pads to its alignment first. The
//! bytes are spooled; a zero-fill section only counts them. A sink reports the first error when
//! the object is finished, so the offsets it hands out stay valid after one.

use std::io;
use std::path::PathBuf;

use crate::ObjectError;
use crate::scratch::Spool;

/// The first error of a sink's calls.
#[derive(Default)]
pub(crate) struct FirstError(Option<ObjectError>);

impl FirstError {
    pub(crate) fn set(&mut self, error: ObjectError) {
        self.0.get_or_insert(error);
    }

    pub(crate) fn take(&mut self) -> Option<ObjectError> {
        self.0.take()
    }
}

/// The contents of one section.
pub(crate) struct SectionData {
    pub(crate) spool: Spool,
    pub(crate) len: u64,
    /// The largest alignment asked for.
    pub(crate) align: u64,
    /// Whether the object holds no bytes for it: they are all zero and only counted.
    zerofill: bool,
}

impl SectionData {
    pub(crate) fn new(path: PathBuf, align: u64, zerofill: bool) -> Self {
        Self {
            spool: Spool::new(path),
            len: 0,
            align: align.max(1),
            zerofill,
        }
    }

    pub(crate) fn zerofill(&self) -> bool {
        self.zerofill
    }

    /// Appends `bytes` at the next multiple of `align`, and returns their offset.
    pub(crate) fn append(&mut self, bytes: &[u8], align: u64, errors: &mut FirstError) -> u64 {
        let at = self.pad_to(align, errors);

        self.extend(bytes, 0, errors);

        at
    }

    /// [`SectionData::append`] of `size` zero bytes.
    pub(crate) fn append_zero(&mut self, size: u64, align: u64, errors: &mut FirstError) -> u64 {
        let at = self.pad_to(align, errors);

        self.extend(&[], size, errors);

        at
    }

    /// Appends `bytes` and then `zeros` zero bytes, without padding first.
    pub(crate) fn extend(&mut self, bytes: &[u8], zeros: u64, errors: &mut FirstError) {
        self.len += bytes.len() as u64 + zeros;
        self.spooled(errors, |s| {
            s.write(bytes)?;
            s.zeros(zeros)
        });
    }

    /// Fills with zeros up to the next multiple of `align`, and returns it.
    pub(crate) fn pad_to(&mut self, align: u64, errors: &mut FirstError) -> u64 {
        let align = align.max(1);
        let at = self.len.next_multiple_of(align);
        let gap = at - self.len;

        self.align = self.align.max(align);
        self.len = at;
        self.spooled(errors, |s| s.zeros(gap));

        at
    }

    /// Calls `f` on the file, unless the section has none.
    fn spooled(&mut self, errors: &mut FirstError, f: impl FnOnce(&mut Spool) -> io::Result<()>) {
        if self.zerofill {
            return;
        }

        if let Err(source) = f(&mut self.spool) {
            errors.set(ObjectError::Io {
                path: self.spool.path.clone(),
                source,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_are_padded_and_a_zero_fill_section_writes_nothing() {
        let path = std::env::temp_dir().join(crate::scratch::tag("section-test"));
        let mut errors = FirstError::default();

        for zerofill in [false, true] {
            let mut data = SectionData::new(path.clone(), 1, zerofill);

            assert_eq!(data.append(b"ab", 1, &mut errors), 0);
            assert_eq!(data.append(b"c", 8, &mut errors), 8);
            assert_eq!(data.append_zero(2, 4, &mut errors), 12);
            assert_eq!((data.len, data.align), (14, 8));

            data.spool.seal().unwrap();

            let written = data.spool.created.then(|| std::fs::read(&path).unwrap());

            assert_eq!(
                written,
                (!zerofill).then(|| b"ab\0\0\0\0\0\0c\0\0\0\0\0".to_vec())
            );
        }

        assert!(errors.take().is_none());
    }
}

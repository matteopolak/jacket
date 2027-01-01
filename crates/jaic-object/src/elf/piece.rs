//! The ELF writer's side of [`Piece`]s: a piece's references to code already placed are
//! resolved as it is appended, the rest spooled at once; and a section's `.rela` entries are
//! written as its records are read.
#![allow(
    clippy::disallowed_methods,
    reason = "an ELF object for x86-64 and arm64 is little-endian, so its fields are written as such"
)]

use super::reloc::{patch_field, pcrel_field, reloc_type};
use super::{ElfSink, Layout, REC_RUN, Rec, SECTION_TARGET, SHT_NOBITS, Wr, io_err};
use crate::{Binding, ObjectError, ObjectSink, Piece, RelocTarget, SectionId};

impl ElfSink<'_> {
    /// [`ObjectSink::append_piece`]: references to code already placed are resolved now.
    pub(super) fn add_piece(&mut self, section: SectionId, mut piece: Piece, align: u32) -> u64 {
        let at = self.pad_to(section, align);

        for f in &piece.defs {
            self.define(f.sym, section, at + f.at, f.size);
        }

        // A reference to code already placed is resolved now, as `finish` would resolve it; the
        // rest are records, spooled as `reloc` spools them, in one write. (`resolve` patches the
        // same fields with the same values.)
        let machine = self.spec.machine;
        let mut recs = Vec::with_capacity(piece.relocs.len() * 24);
        let mut missing = None;

        for r in &piece.relocs {
            let Some(ty) = reloc_type(machine, r.kind) else {
                missing.get_or_insert(r.kind);
                continue;
            };
            let (target, ty) = match r.target {
                RelocTarget::Sym(s) => (s.0, ty),
                RelocTarget::Section(s) => (s.0, ty | SECTION_TARGET),
            };
            let rec = Rec {
                off: at + r.at,
                addend: r.addend,
                target,
                ty,
            };

            if self.early_in(section, rec, &mut piece.bytes, r.at as usize) {
                continue;
            }

            recs.extend_from_slice(&rec.bytes());
        }

        if let Some(kind) = missing {
            self.fail(ObjectError::NoRelocation {
                kind,
                format: self.spec.format,
                machine,
            });
        }

        let s = &mut self.secs[section.0 as usize];
        let zeros = piece.zeros;

        s.len += piece.bytes.len() as u64 + zeros;

        if s.ty != SHT_NOBITS {
            self.spooled(section, |s| {
                s.data.write(&piece.bytes)?;
                s.data.zeros(zeros)
            });
        }

        let s = &mut self.secs[section.0 as usize];

        s.rels += recs.len() as u64 / 24;

        if let Err(source) = s.rel.write(&recs) {
            let path = s.rel.path.clone();

            self.fail(ObjectError::Io {
                path,
                source,
            });
        }

        at
    }

    /// Whether `rec` of `section` is resolved now, as `finish` would resolve it: its field, at
    /// `at` in `bytes`, is patched. A target placed later, or a value out of range, stays a record.
    fn early_in(&self, section: SectionId, rec: Rec, bytes: &mut [u8], at: usize) -> bool {
        if self.spec.function_sections {
            return false;
        }

        let (Some(field), Some(target)) =
            (pcrel_field(self.spec.machine, rec.ty()), rec.sym_target())
        else {
            return false;
        };
        let Some(def) = self.symbols.def(target).filter(|d| d.sec == section.0) else {
            return false;
        };

        if !matches!(
            self.symbols.run_of(target).binding,
            Binding::Local | Binding::Hidden
        ) {
            return false;
        }

        let value = (def.off as i64)
            .wrapping_add(rec.addend)
            .wrapping_sub(rec.off as i64);

        patch_field(field, &mut bytes[at..at + 4], value)
    }

    /// The `.rela` entry of `rec`, already at its output offset.
    pub(super) fn rela(
        &self,
        layout: &Layout,
        index: &[u32],
        rec: Rec,
    ) -> Result<[u8; 24], ObjectError> {
        let sym = match rec.sym_target() {
            Some(t) => index[t as usize],
            None if layout.split == Some(rec.target as usize) => {
                return Err(self.out_of_range(rec.target as usize, 0));
            }
            None => 1 + layout.first_out[rec.target as usize] as u32,
        };
        let info = u64::from(sym) << 32 | u64::from(rec.ty());
        let mut b = [0u8; 24];

        b[..8].copy_from_slice(&rec.off.to_le_bytes());
        b[8..16].copy_from_slice(&info.to_le_bytes());
        b[16..].copy_from_slice(&rec.addend.to_le_bytes());
        Ok(b)
    }

    /// Writes the `.rela` section of section `src`, which is one output section, as its records
    /// are read: (section, offset, size), or `None` when every record was resolved.
    pub(super) fn stream_relas(
        &self,
        wr: &mut Wr,
        layout: &Layout,
        index: &[u32],
        src: usize,
    ) -> Result<Option<(usize, u64, u64)>, ObjectError> {
        let path = wr.path.clone();
        let werr = io_err(&path);
        let mut at = None;
        let mut size = 0u64;
        let mut buf: Vec<u8> = Vec::with_capacity(24 * REC_RUN as usize);

        self.each_rec(src, |rec| {
            if self.resolves(src, rec) {
                return Ok(());
            }

            if at.is_none() {
                wr.pad(8).map_err(&werr)?;
                at = Some(wr.pos);
            }

            buf.extend_from_slice(&self.rela(layout, index, rec)?);
            size += 24;

            if buf.len() >= 24 * REC_RUN as usize {
                wr.put(&buf).map_err(&werr)?;
                buf.clear();
            }

            Ok(())
        })?;
        wr.put(&buf).map_err(&werr)?;

        Ok(at.map(|at| (layout.first_out[src], at, size)))
    }
}

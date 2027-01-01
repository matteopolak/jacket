//! The output half of the wasm writer: the section encoders, the relocation sections and the
//! streaming of spooled bytes with their fields patched.

use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;

use super::{
    Addend, Binding, Class, Entry, FUNCTION_TABLE, KIND_DATA, KIND_FUNC, KIND_GLOBAL, KIND_SECTION,
    KIND_TABLE, NONE, ObjectError, Part, Plan, Rec, Role, STACK_POINTER, SYM_EXPLICIT_NAME,
    SYM_EXPORTED, SYM_HIDDEN, SYM_LOCAL, SYM_NO_STRIP, SYM_UNDEFINED, SYM_WEAK, Sec, WasmSink, io,
    io_err, name_bytes, sleb, uleb,
};

impl WasmSink<'_> {
    pub(super) fn sym_flags(&self, sym: u32, undefined: bool) -> u32 {
        let base = match self.symbols.run_of(sym).binding {
            Binding::Global => 0,
            Binding::Weak => SYM_WEAK,
            Binding::Local => SYM_LOCAL,
            Binding::Hidden => SYM_HIDDEN,
        };

        if undefined {
            base | SYM_UNDEFINED
        } else {
            base
        }
    }

    pub(super) fn type_section(plan: &Plan) -> Vec<u8> {
        let mut out = Vec::new();

        uleb(&mut out, plan.types.len() as u64);

        for t in &plan.types {
            out.extend_from_slice(t);
        }

        out
    }

    pub(super) fn import_section(&self, plan: &Plan) -> Vec<u8> {
        let mut out = Vec::new();
        let n = 1 + plan.imports.len() + usize::from(plan.need_table) + usize::from(plan.need_sp);

        uleb(&mut out, n as u64);
        name_bytes(&mut out, "env");
        name_bytes(&mut out, "__linear_memory");
        out.push(2);
        out.push(if self.is64() {
            4
        } else {
            0
        });
        uleb(&mut out, 0);

        for &s in &plan.imports {
            name_bytes(&mut out, self.modules.get(&s).map_or("env", String::as_str));
            name_bytes(&mut out, &self.symbols.name_of(s));
            out.push(0);
            uleb(&mut out, u64::from(plan.sym_type[&s]));
        }

        if plan.need_table {
            name_bytes(&mut out, "env");
            name_bytes(&mut out, FUNCTION_TABLE);
            out.push(1);
            out.push(0x70);
            out.push(if self.is64() {
                4
            } else {
                0
            });
            uleb(&mut out, 0);
        }

        if plan.need_sp {
            name_bytes(&mut out, "env");
            name_bytes(&mut out, STACK_POINTER);
            out.push(3);
            out.push(if self.is64() {
                0x7e
            } else {
                0x7f
            });
            out.push(1);
        }

        out
    }

    pub(super) fn function_section(plan: &Plan) -> Vec<u8> {
        let mut out = Vec::new();

        uleb(&mut out, plan.funcs.len() as u64);

        for f in &plan.funcs {
            uleb(&mut out, u64::from(plan.sym_type[&f.sym]));
        }

        out
    }

    pub(super) fn linking_section(&self, plan: &Plan) -> Result<Vec<u8>, ObjectError> {
        let mut out = Vec::new();
        let mut name = String::new();

        name_bytes(&mut out, "linking");
        uleb(&mut out, 2);

        let mut info = Vec::new();

        uleb(&mut info, plan.segs.len() as u64);

        for s in &plan.segs {
            let sec = &self.secs[s.sec as usize];

            name_bytes(&mut info, &sec.name);
            uleb(&mut info, u64::from(s.align_log2));
            uleb(&mut info, 0);
        }

        if !plan.segs.is_empty() {
            out.push(5);
            uleb(&mut out, info.len() as u64);
            out.extend_from_slice(&info);
        }

        let mut table = Vec::new();

        uleb(&mut table, plan.entries.len() as u64);

        for e in &plan.entries {
            match *e {
                Entry::Sym(sym) => {
                    let defined = self.symbols.def(sym);
                    let class = plan.class[sym as usize].expect("every symbol has a class");
                    let undefined = defined.is_none();

                    match class {
                        Class::Func => {
                            // An import with a named module is a deliberate one: the explicit
                            // name tells `wasm-ld` it is not an undefined C function.
                            let explicit = undefined && self.modules.contains_key(&sym);
                            let exported = !undefined && self.exports.contains(&sym);
                            let flags = self.sym_flags(sym, undefined)
                                | if explicit {
                                    SYM_EXPLICIT_NAME
                                } else {
                                    0
                                }
                                | if exported {
                                    SYM_EXPORTED
                                } else {
                                    0
                                };

                            table.push(KIND_FUNC);
                            uleb(&mut table, u64::from(flags));
                            uleb(&mut table, u64::from(plan.func_index[sym as usize]));

                            if !undefined || explicit {
                                name.clear();
                                self.symbols.name_into(sym, &mut name);
                                name_bytes(&mut table, &name);
                            }
                        }
                        Class::Global | Class::Table => {
                            table.push(if class == Class::Global {
                                KIND_GLOBAL
                            } else {
                                KIND_TABLE
                            });
                            // The table is kept live (no-strip), since a call through it names it
                            // by a field no relocation here describes.
                            let keep = if class == Class::Table {
                                SYM_NO_STRIP
                            } else {
                                0
                            };

                            uleb(&mut table, u64::from(self.sym_flags(sym, true) | keep));
                            uleb(&mut table, 0);
                        }
                        Class::Data => {
                            table.push(KIND_DATA);
                            uleb(&mut table, u64::from(self.sym_flags(sym, undefined)));
                            name.clear();
                            self.symbols.name_into(sym, &mut name);
                            name_bytes(&mut table, &name);

                            if let Some(d) = defined {
                                let seg = self.seg_of(plan, d.sec, d.off).ok_or_else(|| {
                                    Self::missing(format!(
                                        "no segment holds the data symbol `{name}`"
                                    ))
                                })?;

                                uleb(&mut table, u64::from(seg));
                                uleb(&mut table, d.off - plan.segs[seg as usize].start);
                                uleb(&mut table, d.size);
                            }
                        }
                    }
                }
                Entry::Section(sec) => {
                    table.push(KIND_SECTION);
                    uleb(&mut table, u64::from(SYM_LOCAL));
                    let at = Self::part_index(plan, Part::Custom(sec)).expect("an emitted section");

                    uleb(&mut table, at);
                }
                Entry::Seg(seg) => {
                    table.push(KIND_DATA);
                    uleb(&mut table, u64::from(SYM_LOCAL));
                    name_bytes(&mut table, &format!(".Lseg{seg}"));
                    uleb(&mut table, u64::from(seg));
                    uleb(&mut table, 0);
                    uleb(&mut table, plan.segs[seg as usize].len);
                }
                Entry::Table => {
                    table.push(KIND_TABLE);
                    uleb(&mut table, u64::from(SYM_UNDEFINED | SYM_NO_STRIP));
                    uleb(&mut table, 0);
                }
            }
        }

        out.push(8);
        uleb(&mut out, table.len() as u64);
        out.extend_from_slice(&table);
        Ok(out)
    }

    /// The `reloc.*` payload for the sections of `role` (or just section `only`).
    pub(super) fn reloc_section(
        &self,
        plan: &Plan,
        name: &str,
        target_part: Part,
        select: impl Fn(&Sec) -> bool,
    ) -> Result<Vec<u8>, ObjectError> {
        let mut entries = Vec::new();
        let mut count = 0u64;

        for sec in self.secs.iter().filter(|s| select(s)) {
            let mut recs = sec.recs.clone();

            recs.sort_by_key(|r| r.off);

            for rec in &recs {
                let (info, index, addend, _) = self.patch(plan, sec, rec)?;
                let off = self.mapped(plan, sec, rec, info.width)?;

                entries.push(info.ty);
                uleb(&mut entries, off);
                uleb(&mut entries, u64::from(index));

                match info.addend {
                    Addend::No => {}
                    Addend::W32 | Addend::W64 => sleb(&mut entries, addend),
                }

                count += 1;
            }
        }

        let mut out = Vec::new();

        name_bytes(&mut out, name);
        uleb(
            &mut out,
            Self::part_index(plan, target_part).expect("an emitted section"),
        );
        uleb(&mut out, count);
        out.extend_from_slice(&entries);
        Ok(out)
    }

    pub(super) fn write_all(&self, plan: &Plan, path: &Path) -> Result<(), ObjectError> {
        let mut out = BufWriter::new(File::create(path).map_err(io_err(path))?);
        let to = io_err(path);
        let put = |out: &mut BufWriter<File>, id: u8, payload: &[u8]| -> Result<(), ObjectError> {
            out.write_all(&[id]).map_err(&to)?;
            let mut head = Vec::new();

            uleb(&mut head, payload.len() as u64);
            out.write_all(&head).map_err(&to)?;
            out.write_all(payload).map_err(&to)
        };

        out.write_all(b"\0asm\x01\0\0\0").map_err(io_err(path))?;

        for part in &plan.parts {
            match *part {
                Part::Type => {
                    if !plan.types.is_empty() {
                        put(&mut out, 1, &Self::type_section(plan))?;
                    }
                }
                Part::Import => put(&mut out, 2, &self.import_section(plan))?,
                Part::Function => put(&mut out, 3, &Self::function_section(plan))?,
                Part::Code => self.write_code(plan, &mut out, path)?,
                Part::Data => self.write_data(plan, &mut out, path)?,
                Part::Custom(i) => self.write_custom(plan, i, &mut out, path)?,
                Part::RelocCode => {
                    let body = self
                        .reloc_section(plan, "reloc.CODE", Part::Code, |s| s.role == Role::Code)?;

                    put(&mut out, 0, &body)?;
                }
                Part::RelocData => {
                    let body = self
                        .reloc_section(plan, "reloc.DATA", Part::Data, |s| s.role == Role::Data)?;

                    put(&mut out, 0, &body)?;
                }
                Part::RelocCustom(i) => {
                    let sec = &self.secs[i as usize];
                    let name = format!("reloc.{}", sec.name);
                    let body =
                        self.reloc_section(plan, &name, Part::Custom(i), |s| std::ptr::eq(s, sec))?;

                    put(&mut out, 0, &body)?;
                }
                Part::Linking => put(&mut out, 0, &self.linking_section(plan)?)?,
            }
        }

        out.flush().map_err(io_err(path))
    }

    /// Copies `sec`'s spooled bytes `[start, end)` to `out`, overwriting the fields of the
    /// relocations in `recs` (sorted, starting at `*next`) that begin in the range.
    #[allow(
        clippy::too_many_arguments,
        reason = "one streaming step with its cursor state"
    )]
    pub(super) fn stream(
        &self,
        plan: &Plan,
        sec: &Sec,
        rd: &mut Option<BufReader<File>>,
        out: &mut BufWriter<File>,
        recs: &[Rec],
        next: &mut usize,
        end: u64,
        path: &Path,
        pos: &mut u64,
    ) -> Result<(), ObjectError> {
        let spool = io_err(&sec.data.spool.path);
        let to = io_err(path);

        let copy = |rd: &mut Option<BufReader<File>>,
                    out: &mut BufWriter<File>,
                    n: u64,
                    skip: bool|
         -> Result<(), ObjectError> {
            if n == 0 {
                return Ok(());
            }

            let r = rd
                .as_mut()
                .ok_or_else(|| spool(io::Error::from(io::ErrorKind::UnexpectedEof)))?;

            if skip {
                r.seek_relative(n as i64).map_err(&spool)?;
            } else {
                let got = io::copy(&mut r.by_ref().take(n), out).map_err(&to)?;

                if got != n {
                    return Err(spool(io::Error::from(io::ErrorKind::UnexpectedEof)));
                }
            }

            Ok(())
        };

        while *next < recs.len() && recs[*next].off < end {
            let rec = &recs[*next];
            let (info, _, _, bytes) = self.patch(plan, sec, rec)?;

            if rec.off < *pos || rec.off + u64::from(info.width) > end {
                return Err(ObjectError::OutOfRange {
                    section: sec.name.clone(),
                    offset: rec.off,
                });
            }

            copy(rd, out, rec.off - *pos, false)?;
            copy(rd, out, u64::from(info.width), true)?;
            out.write_all(&bytes).map_err(&to)?;
            *pos = rec.off + u64::from(info.width);
            *next += 1;
        }

        copy(rd, out, end - *pos, false)?;
        *pos = end;
        Ok(())
    }

    pub(super) fn sorted(sec: &Sec) -> Vec<Rec> {
        let mut recs = sec.recs.clone();

        recs.sort_by_key(|r| r.off);
        recs
    }

    pub(super) fn write_code(
        &self,
        plan: &Plan,
        out: &mut BufWriter<File>,
        path: &Path,
    ) -> Result<(), ObjectError> {
        let sec = self
            .secs
            .iter()
            .find(|s| s.role == Role::Code)
            .expect("a function implies a text section");
        let recs = Self::sorted(sec);
        let mut rd = sec
            .data
            .spool
            .reader()
            .map_err(io_err(&sec.data.spool.path))?;
        let mut head = vec![10];

        uleb(&mut head, plan.code_len);
        uleb(&mut head, plan.funcs.len() as u64);
        out.write_all(&head).map_err(io_err(path))?;
        let (mut next, mut pos) = (0, 0);

        for f in &plan.funcs {
            let mut len = Vec::new();

            uleb(&mut len, f.len);
            out.write_all(&len).map_err(io_err(path))?;
            self.stream(
                plan,
                sec,
                &mut rd,
                out,
                &recs,
                &mut next,
                f.start + f.len,
                path,
                &mut pos,
            )?;
        }

        if next != recs.len() {
            return Err(ObjectError::OutOfRange {
                section: sec.name.clone(),
                offset: recs[next].off,
            });
        }

        Ok(())
    }

    pub(super) fn write_data(
        &self,
        plan: &Plan,
        out: &mut BufWriter<File>,
        path: &Path,
    ) -> Result<(), ObjectError> {
        let mut head = vec![11];

        uleb(&mut head, plan.data_len);
        uleb(&mut head, plan.segs.len() as u64);
        out.write_all(&head).map_err(io_err(path))?;

        for (i, sec) in self.secs.iter().enumerate() {
            if sec.role != Role::Data || plan.first_seg[i] == NONE {
                continue;
            }

            let recs = Self::sorted(sec);
            let mut rd = sec
                .data
                .spool
                .reader()
                .map_err(io_err(&sec.data.spool.path))?;
            let (mut next, mut pos) = (0, 0);

            for s in plan.segs.iter().filter(|s| s.sec as usize == i) {
                let mut seg = vec![0];

                seg.extend_from_slice(if self.is64() {
                    &[0x42, 0, 0x0b]
                } else {
                    &[0x41, 0, 0x0b]
                });
                uleb(&mut seg, s.len);
                out.write_all(&seg).map_err(io_err(path))?;
                self.stream(
                    plan,
                    sec,
                    &mut rd,
                    out,
                    &recs,
                    &mut next,
                    s.start + s.len,
                    path,
                    &mut pos,
                )?;
            }

            if next != recs.len() {
                return Err(ObjectError::OutOfRange {
                    section: sec.name.clone(),
                    offset: recs[next].off,
                });
            }
        }

        Ok(())
    }

    pub(super) fn write_custom(
        &self,
        plan: &Plan,
        i: u32,
        out: &mut BufWriter<File>,
        path: &Path,
    ) -> Result<(), ObjectError> {
        let sec = &self.secs[i as usize];
        let recs = Self::sorted(sec);
        let mut rd = sec
            .data
            .spool
            .reader()
            .map_err(io_err(&sec.data.spool.path))?;
        let mut name = Vec::new();

        name_bytes(&mut name, &sec.name);
        let mut head = vec![0];

        uleb(&mut head, name.len() as u64 + sec.data.len);
        out.write_all(&head).map_err(io_err(path))?;
        out.write_all(&name).map_err(io_err(path))?;
        let (mut next, mut pos) = (0, 0);

        self.stream(
            plan,
            sec,
            &mut rd,
            out,
            &recs,
            &mut next,
            sec.data.len,
            path,
            &mut pos,
        )?;

        if next != recs.len() {
            return Err(ObjectError::OutOfRange {
                section: sec.name.clone(),
                offset: recs[next].off,
            });
        }

        Ok(())
    }

    pub(super) fn run_finish(&mut self, path: &Path) -> Result<(), ObjectError> {
        if let Some(e) = self.error.take() {
            return Err(e);
        }

        for s in &mut self.secs {
            s.data.spool.seal().map_err(io_err(&s.data.spool.path))?;
        }

        let plan = self.plan()?;

        self.write_all(&plan, path)
    }
}

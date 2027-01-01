//! The layout half of the wasm writer: classes, functions, segments, relocation
//! resolution, symbol and type numbering and the order of the output sections.

use super::{
    Addend, Binding, Class, Entry, FUNCTION_TABLE, Func, Info, NONE, ObjectError, Part, Plan, Rec,
    RelocKind, RelocTarget, Role, STACK_POINTER, Sec, Seg, SymKind, Target, WasmSink, padded, uleb,
    uleb_len,
};

impl WasmSink<'_> {
    /// The class of every symbol, from its kind and, for the two imported names, its spelling.
    pub(super) fn classes(&self) -> Vec<Option<Class>> {
        let mut out = vec![None; self.symbols.len() as usize];

        for run in self.symbols.runs() {
            for i in 0..run.count {
                let special = match self.symbols.single_name(run) {
                    Some(STACK_POINTER) => Some(Class::Global),
                    Some(FUNCTION_TABLE) => Some(Class::Table),
                    _ => None,
                };

                out[(run.base + i) as usize] = Some(special.unwrap_or(match run.kind {
                    SymKind::Func => Class::Func,
                    SymKind::Data => Class::Data,
                }));
            }
        }

        out
    }

    /// The functions in code order, checked to cover the text section exactly.
    pub(super) fn functions(&self, class: &[Option<Class>]) -> Result<Vec<Func>, ObjectError> {
        let mut funcs = Vec::new();
        let mut text = None;

        for (sym, class) in class.iter().enumerate() {
            let Some(d) = self.symbols.def(sym as u32) else {
                continue;
            };
            let sec = &self.secs[d.sec as usize];

            match (class, sec.role) {
                (Some(Class::Func), Role::Code) => {
                    text = Some(d.sec);
                    funcs.push(Func {
                        sym: sym as u32,
                        start: d.off,
                        len: d.size,
                    });
                }
                (Some(Class::Func), _) => {
                    return Err(Self::missing(format!(
                        "the function `{}` is defined in `{}`, which is not the text section",
                        self.symbols.name_of(sym as u32),
                        sec.name
                    )));
                }
                (Some(Class::Data), Role::Code) => {
                    return Err(Self::missing(format!(
                        "the data symbol `{}` is defined in the text section",
                        self.symbols.name_of(sym as u32)
                    )));
                }
                (Some(Class::Global | Class::Table), _) => {
                    return Err(Self::missing(format!(
                        "`{}` is imported by every wasm module, so it cannot be defined",
                        self.symbols.name_of(sym as u32)
                    )));
                }
                _ => {}
            }
        }

        funcs.sort_by_key(|f| f.start);
        let mut at = 0;

        for f in &funcs {
            if f.start != at || f.len == 0 {
                return Err(Self::missing(format!(
                    "the function `{}` does not start where the one before it ends (text offset {:#x}, expected {at:#x}), or is empty: a wasm function is one `append`",
                    self.symbols.name_of(f.sym),
                    f.start
                )));
            }

            at += f.len;
        }

        for (i, s) in self.secs.iter().enumerate() {
            if s.role == Role::Code && s.data.len != at {
                let _ = text;

                return Err(Self::missing(format!(
                    "text section {i} holds bytes outside any defined function ({at:#x} of {:#x} covered)",
                    s.data.len
                )));
            }
        }

        Ok(funcs)
    }

    /// Cuts every data section into segments at its data symbols.
    pub(super) fn segments(&self, class: &[Option<Class>], plan: &mut Plan) {
        plan.first_seg = vec![NONE; self.secs.len()];

        for (i, s) in self.secs.iter().enumerate() {
            if s.role != Role::Data {
                continue;
            }

            let mut cuts = vec![0u64];

            for (sym, c) in class.iter().enumerate() {
                if let (Some(Class::Data), Some(d)) = (c, self.symbols.def(sym as u32))
                    && d.sec as usize == i
                    && d.off < s.data.len
                {
                    cuts.push(d.off);
                }
            }

            cuts.sort_unstable();
            cuts.dedup();

            if s.data.len == 0 && !self.defines_in(class, i) {
                continue;
            }

            plan.first_seg[i] = plan.segs.len() as u32;

            for (k, &start) in cuts.iter().enumerate() {
                let end = cuts.get(k + 1).copied().unwrap_or(s.data.len);
                let align = if start == 0 {
                    s.data.align
                } else {
                    (1u64 << start.trailing_zeros()).min(s.data.align)
                };

                plan.segs.push(Seg {
                    sec: i as u32,
                    start,
                    len: end - start,
                    align_log2: align.trailing_zeros(),
                });
            }
        }
    }

    pub(super) fn defines_in(&self, class: &[Option<Class>], sec: usize) -> bool {
        class.iter().enumerate().any(|(sym, c)| {
            *c == Some(Class::Data)
                && self
                    .symbols
                    .def(sym as u32)
                    .is_some_and(|d| d.sec as usize == sec)
        })
    }

    pub(super) fn seg_of(&self, plan: &Plan, sec: u32, off: u64) -> Option<u32> {
        let first = *plan.first_seg.get(sec as usize)?;

        if first == NONE {
            return None;
        }

        let n = plan.segs[first as usize..]
            .iter()
            .take_while(|s| s.sec == sec)
            .count();
        let segs = &plan.segs[first as usize..first as usize + n];
        let at = segs.partition_point(|s| s.start <= off).checked_sub(1)?;
        let s = &segs[at];

        (off <= s.start + s.len).then_some(first + at as u32)
    }

    pub(super) fn func_at(plan: &Plan, off: u64) -> Option<usize> {
        let at = plan
            .funcs
            .partition_point(|f| f.start <= off)
            .checked_sub(1)?;

        (off < plan.funcs[at].start + plan.funcs[at].len).then_some(at)
    }

    /// The symbol a relocation really names, and its addend relative to it.
    pub(super) fn resolve(
        &self,
        plan: &Plan,
        sec: &Sec,
        rec: &Rec,
    ) -> Result<(Target, i64), ObjectError> {
        let bad = |what: &str| {
            Self::missing(format!(
                "a relocation in `{}` at {:#x} names {what}",
                sec.name, rec.off
            ))
        };

        match rec.target {
            RelocTarget::Sym(s) => Ok((Target::Sym(s.0), rec.addend)),
            RelocTarget::Section(id) => {
                let t = &self.secs[id.0 as usize];
                let off =
                    u64::try_from(rec.addend).map_err(|_| bad("a negative section offset"))?;

                match t.role {
                    Role::Custom => Ok((Target::Custom(id.0), rec.addend)),
                    Role::Data => {
                        let seg = self
                            .seg_of(plan, id.0, off)
                            .ok_or_else(|| bad("a data section offset no segment holds"))?;

                        Ok((
                            Target::Seg(seg),
                            (off - plan.segs[seg as usize].start) as i64,
                        ))
                    }
                    Role::Code => {
                        let f = Self::func_at(plan, off)
                            .ok_or_else(|| bad("a text offset outside every function"))?;

                        Ok((
                            Target::Sym(plan.funcs[f].sym),
                            (off - plan.funcs[f].start) as i64,
                        ))
                    }
                    Role::Bad => Err(bad("a section a wasm module cannot have")),
                }
            }
        }
    }

    pub(super) fn info(
        &self,
        plan: &Plan,
        sec: &Sec,
        rec: &Rec,
        target: Target,
    ) -> Result<Info, ObjectError> {
        let w64 = self.is64();
        let class = match target {
            Target::Sym(s) => plan.class[s as usize],
            Target::Custom(_) => None,
            Target::Seg(_) => Some(Class::Data),
        };
        let custom_target = matches!(target, Target::Custom(_));
        let in_custom = sec.role == Role::Custom;
        let func = class == Some(Class::Func);
        let data = class == Some(Class::Data);
        let leb = |ty32, ty64| -> Option<(u8, u8)> {
            Some(if w64 {
                (ty64, 10)
            } else {
                (ty32, 5)
            })
        };
        let add = |w: Addend| w;
        let found: Option<Info> = match rec.kind {
            RelocKind::WasmFuncIndexLeb if func => Some(Info {
                ty: 0,
                width: 5,
                addend: Addend::No,
                type_index: false,
            }),
            RelocKind::WasmTableIndexSleb if func => leb(1, 18).map(|(ty, width)| Info {
                ty,
                width,
                addend: Addend::No,
                type_index: false,
            }),
            RelocKind::WasmTableIndexI32 if func => Some(Info {
                ty: 2,
                width: 4,
                addend: Addend::No,
                type_index: false,
            }),
            RelocKind::WasmTableIndexI64 if func && w64 => Some(Info {
                ty: 19,
                width: 8,
                addend: Addend::No,
                type_index: false,
            }),
            RelocKind::WasmMemAddrLeb if data => leb(3, 14).map(|(ty, width)| Info {
                ty,
                width,
                addend: add(if w64 {
                    Addend::W64
                } else {
                    Addend::W32
                }),
                type_index: false,
            }),
            RelocKind::WasmMemAddrSleb if data => leb(4, 15).map(|(ty, width)| Info {
                ty,
                width,
                addend: add(if w64 {
                    Addend::W64
                } else {
                    Addend::W32
                }),
                type_index: false,
            }),
            RelocKind::WasmMemAddrI32 | RelocKind::Abs32 if data => Some(Info {
                ty: 5,
                width: 4,
                addend: Addend::W32,
                type_index: false,
            }),
            RelocKind::WasmMemAddrI64 | RelocKind::Abs64 if data && w64 => Some(Info {
                ty: 16,
                width: 8,
                addend: Addend::W64,
                type_index: false,
            }),
            RelocKind::WasmTypeIndexLeb => Some(Info {
                ty: 6,
                width: 5,
                addend: Addend::No,
                type_index: true,
            }),
            RelocKind::WasmGlobalIndexLeb if class == Some(Class::Global) => Some(Info {
                ty: 7,
                width: 5,
                addend: Addend::No,
                type_index: false,
            }),
            RelocKind::WasmFuncOffsetI32 | RelocKind::Abs32
                if func && (in_custom || rec.kind != RelocKind::Abs32) =>
            {
                Some(Info {
                    ty: 8,
                    width: 4,
                    addend: Addend::W32,
                    type_index: false,
                })
            }
            RelocKind::Abs32 if func => Some(Info {
                ty: 2,
                width: 4,
                addend: Addend::No,
                type_index: false,
            }),
            RelocKind::Abs64 if func && w64 && in_custom => Some(Info {
                ty: 22,
                width: 8,
                addend: Addend::W64,
                type_index: false,
            }),
            RelocKind::Abs64 if func && w64 => Some(Info {
                ty: 19,
                width: 8,
                addend: Addend::No,
                type_index: false,
            }),
            RelocKind::WasmFuncOffsetI64 if func && w64 => Some(Info {
                ty: 22,
                width: 8,
                addend: Addend::W64,
                type_index: false,
            }),
            RelocKind::WasmTableNumberLeb if class == Some(Class::Table) => Some(Info {
                ty: 20,
                width: 5,
                addend: Addend::No,
                type_index: false,
            }),
            RelocKind::WasmSectionOffsetI32 | RelocKind::Abs32 if custom_target => Some(Info {
                ty: 9,
                width: 4,
                addend: Addend::W32,
                type_index: false,
            }),
            _ => None,
        };

        found.ok_or(ObjectError::NoRelocation {
            kind: rec.kind,
            format: self.spec.format,
            machine: self.spec.machine,
        })
    }

    /// The type index of `sym`'s signature, adding the type on first use.
    pub(super) fn type_of(&self, plan: &mut Plan, sym: u32) -> Result<u32, ObjectError> {
        if let Some(&t) = plan.sym_type.get(&sym) {
            return Ok(t);
        }

        let (params, results) = self.sig(sym).ok_or_else(|| {
            Self::missing(format!(
                "the function `{}` has no `wasm_signature`",
                self.symbols.name_of(sym)
            ))
        })?;
        let mut ty = vec![0x60];

        uleb(&mut ty, params.len() as u64);
        ty.extend_from_slice(params);
        uleb(&mut ty, results.len() as u64);
        ty.extend_from_slice(results);

        let at = if let Some(at) = plan.types.iter().position(|t| *t == ty) {
            at as u32
        } else {
            plan.types.push(ty);
            plan.types.len() as u32 - 1
        };

        plan.sym_type.insert(sym, at);
        Ok(at)
    }

    pub(super) fn plan(&self) -> Result<Plan, ObjectError> {
        for s in &self.secs {
            if s.role == Role::Bad {
                return Err(Self::missing(format!(
                    "a wasm module has no section `{}`",
                    s.name
                )));
            }
        }

        let mut plan = Plan {
            table_sym: NONE,
            ..Plan::default()
        };

        plan.class = self.classes();
        plan.funcs = self.functions(&plan.class)?;
        self.segments(&plan.class.clone(), &mut plan);
        plan.used = vec![false; self.symbols.len() as usize];
        plan.sec_sym = vec![NONE; self.secs.len()];
        plan.seg_sym = vec![NONE; plan.segs.len()];

        let mut used_sec = vec![false; self.secs.len()];
        let mut used_seg = vec![false; plan.segs.len()];
        let mut type_syms = Vec::new();

        for sec in &self.secs {
            for rec in &sec.recs {
                let (target, _) = self.resolve(&plan, sec, rec)?;
                let info = self.info(&plan, sec, rec, target)?;

                match target {
                    Target::Sym(s) if info.type_index => type_syms.push(s),
                    Target::Sym(s) => {
                        plan.used[s as usize] = true;

                        if info.ty == 1 || info.ty == 2 || info.ty == 18 || info.ty == 19 {
                            plan.need_table = true;
                        }
                    }
                    Target::Custom(s) => used_sec[s as usize] = true,
                    Target::Seg(s) => used_seg[s as usize] = true,
                }
            }
        }

        // Which symbols are in the symbol table, and which functions are imports.
        for sym in 0..self.symbols.len() {
            let (defined, binding) = (
                self.symbols.def(sym).is_some(),
                self.symbols.run_of(sym).binding,
            );
            let used = plan.used[sym as usize];

            if !defined && used && binding == Binding::Local {
                return Err(ObjectError::Undefined(self.symbols.name_of(sym)));
            }

            let keep = used || (defined && binding != Binding::Local);

            match plan.class[sym as usize] {
                Some(Class::Table) if used => plan.need_table = true,
                Some(Class::Global) if used => plan.need_sp = true,
                _ => {}
            }

            if keep {
                plan.entries.push(Entry::Sym(sym));
            }

            if keep && !defined && plan.class[sym as usize] == Some(Class::Func) {
                plan.imports.push(sym);
            }
        }

        for (i, e) in plan.entries.iter().enumerate() {
            if let Entry::Sym(s) = e {
                plan.sym_index.resize(self.symbols.len() as usize, NONE);
                plan.sym_index[*s as usize] = i as u32;
            }
        }

        plan.sym_index.resize(self.symbols.len() as usize, NONE);
        plan.func_index = vec![NONE; self.symbols.len() as usize];

        for (i, &s) in plan.imports.iter().enumerate() {
            plan.func_index[s as usize] = i as u32;
        }

        for (i, f) in plan.funcs.iter().enumerate() {
            plan.func_index[f.sym as usize] = (plan.imports.len() + i) as u32;
        }

        for s in plan.imports.clone() {
            self.type_of(&mut plan, s)?;
        }

        for f in plan.funcs.iter().map(|f| f.sym).collect::<Vec<_>>() {
            self.type_of(&mut plan, f)?;
        }

        for s in type_syms {
            self.type_of(&mut plan, s)?;
        }

        // Section and segment symbols, then the table's, come after the named ones.
        for (i, used) in used_sec.iter().enumerate() {
            if *used {
                plan.sec_sym[i] = plan.entries.len() as u32;
                plan.entries.push(Entry::Section(i as u32));
            }
        }

        for (i, used) in used_seg.iter().enumerate() {
            if *used {
                plan.seg_sym[i] = plan.entries.len() as u32;
                plan.entries.push(Entry::Seg(i as u32));
            }
        }

        let explicit_table = plan
            .entries
            .iter()
            .any(|e| matches!(e, Entry::Sym(s) if plan.class[*s as usize] == Some(Class::Table)));

        if plan.need_table && !explicit_table {
            plan.table_sym = plan.entries.len() as u32;
            plan.entries.push(Entry::Table);
        }

        self.lay_out(&mut plan);
        Ok(plan)
    }

    /// The sections of the output in order, and the payload offsets of bodies and segments.
    pub(super) fn lay_out(&self, plan: &mut Plan) {
        let mut body = uleb_len(plan.funcs.len() as u64);

        for f in &plan.funcs {
            body += uleb_len(f.len);
            plan.body_off.push(body);
            body += f.len;
        }

        plan.code_len = body;

        let mut at = uleb_len(plan.segs.len() as u64);

        for s in &plan.segs {
            at += 4 + uleb_len(s.len);
            plan.seg_off.push(at);
            at += s.len;
        }

        plan.data_len = at;

        let has_recs = |role: Role| {
            self.secs
                .iter()
                .any(|s| s.role == role && !s.recs.is_empty())
        };

        plan.parts.push(Part::Type);
        plan.parts.push(Part::Import);

        if !plan.funcs.is_empty() {
            plan.parts.push(Part::Function);
            plan.parts.push(Part::Code);
        }

        if !plan.segs.is_empty() {
            plan.parts.push(Part::Data);
        }

        for (i, s) in self.secs.iter().enumerate() {
            if s.role == Role::Custom && s.data.len > 0 {
                plan.parts.push(Part::Custom(i as u32));
            }
        }

        plan.parts.push(Part::Linking);

        if has_recs(Role::Code) {
            plan.parts.push(Part::RelocCode);
        }

        if has_recs(Role::Data) {
            plan.parts.push(Part::RelocData);
        }

        for (i, s) in self.secs.iter().enumerate() {
            if s.role == Role::Custom && s.data.len > 0 && !s.recs.is_empty() {
                plan.parts.push(Part::RelocCustom(i as u32));
            }
        }
    }

    pub(super) fn part_index(plan: &Plan, part: Part) -> Option<u64> {
        plan.parts.iter().position(|p| *p == part).map(|i| i as u64)
    }

    /// The offset of a relocated field in the payload of the wasm section that holds it.
    pub(super) fn mapped(
        &self,
        plan: &Plan,
        sec: &Sec,
        rec: &Rec,
        width: u8,
    ) -> Result<u64, ObjectError> {
        let out_of_range = || ObjectError::OutOfRange {
            section: sec.name.clone(),
            offset: rec.off,
        };
        let end = rec.off + u64::from(width);

        match sec.role {
            Role::Code => {
                let f = Self::func_at(plan, rec.off).ok_or_else(out_of_range)?;
                let f_end = plan.funcs[f].start + plan.funcs[f].len;

                if end > f_end {
                    return Err(out_of_range());
                }

                Ok(plan.body_off[f] + (rec.off - plan.funcs[f].start))
            }
            Role::Data => {
                let sid = self
                    .secs
                    .iter()
                    .position(|s| std::ptr::eq(s, sec))
                    .expect("a section of this sink") as u32;
                let seg = self.seg_of(plan, sid, rec.off).ok_or_else(out_of_range)?;
                let s = &plan.segs[seg as usize];

                if end > s.start + s.len {
                    return Err(out_of_range());
                }

                Ok(plan.seg_off[seg as usize] + (rec.off - s.start))
            }
            _ => {
                if end > sec.data.len {
                    return Err(out_of_range());
                }

                Ok(rec.off)
            }
        }
    }

    /// The bytes that replace the field of `rec`, and the entry's index and addend.
    pub(super) fn patch(
        &self,
        plan: &Plan,
        sec: &Sec,
        rec: &Rec,
    ) -> Result<(Info, u32, i64, Vec<u8>), ObjectError> {
        let (target, addend) = self.resolve(plan, sec, rec)?;
        let info = self.info(plan, sec, rec, target)?;
        let width = usize::from(info.width);
        let narrow = |v: u32| -> Vec<u8> {
            if width >= 5 {
                padded(u64::from(v), width)
            } else {
                vec![0; width]
            }
        };
        let (index, bytes) = match (target, info.ty) {
            (Target::Sym(s), 6) => {
                let t = plan.sym_type[&s];

                (t, narrow(t))
            }
            (Target::Sym(s), 0) => (
                plan.sym_index[s as usize],
                narrow(plan.func_index[s as usize]),
            ),
            (Target::Sym(s), _) => (plan.sym_index[s as usize], narrow(0)),
            (Target::Custom(s), _) => (plan.sec_sym[s as usize], narrow(0)),
            (Target::Seg(s), _) => (plan.seg_sym[s as usize], narrow(0)),
        };

        if matches!(info.addend, Addend::W32) && i32::try_from(addend).is_err() {
            return Err(ObjectError::OutOfRange {
                section: sec.name.clone(),
                offset: rec.off,
            });
        }

        Ok((info, index, addend, bytes))
    }
}

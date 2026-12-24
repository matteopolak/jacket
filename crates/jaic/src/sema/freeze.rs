//! Reading a `#run` result out of interpreter memory: pointers inside it become relocations and
//! the memory they reach is copied into program globals.
use super::value::Aggregate;
use super::{Arc, Compiler, HashMap, Result, Span, TypeId, Value, err, ir};
use crate::diagnostics::Code;
use crate::types::{ArrayKind, Field, StructInfo, TypeKind};

/// `TAG` of `stdlib/Default_Allocator/default-c.jai`.
const C_BLOCK_TAG: u64 = 0x4a41_434b_4554_4231;

/// The `count` elements of `elem` (`bytes` in all) that a pointer freezes to, read at `p` in the
/// interpreter's memory.
struct Run {
    p: u64,
    elem: TypeId,
    bytes: u64,
    count: u64,
    /// A `*T`, not the data of a string or view: nothing but the memory says how far it reaches.
    single: bool,
}

/// Whether the union word `p`, which points into no global, is an address of memory only the
/// interpreter holds, `readable` saying whether the interpreter can read it. A host with
/// 64-bit addresses keeps them far from the numbers programs store, so a readable word is an
/// address. On a 32-bit host (the browser engine) every integer below the memory size is
/// readable, so a word cannot be told from data and stays as written.
fn holds_host_address(p: u64, host_bits: u32, readable: impl FnOnce(u64) -> bool) -> bool {
    host_bits >= 64 && readable(p)
}

impl Compiler {
    pub(super) fn type_at(&self, p: u64, span: Span) -> Result<TypeId> {
        if let Some((g, 0)) = self.ct.interp.global_at(p)
            && let Some(t) = self.ty.type_from_info_global(g)
        {
            return Ok(t);
        }

        err(
            Code::CompileTimeValueUnreadable,
            span,
            "compile-time value of type Type does not refer to a type descriptor",
        )
    }

    pub(super) fn read_aggregate(&mut self, addr: u64, ty: TypeId, span: Span) -> Result<Value> {
        let size = self.size_of(ty, span)?;
        let mut agg = Aggregate {
            bytes: self.ct.program_bytes(addr, size as usize, span)?,
            relocs: Vec::new(),
        };

        self.ct.frozen.clear();
        let result = self.freeze(&mut agg, 0, addr, ty, span);

        if result.is_ok() {
            self.join_shared_runs(&mut agg);
        }

        self.ct.frozen.clear();
        result?;
        Ok(Value::Bytes(Arc::new(agg)))
    }

    /// Pointers into one block of compile-time memory were each copied from where they point.
    /// Make one global of every set of copies whose memory overlaps or touches (`&a[0]` and
    /// `&a[2]`, a view and `data + count`), so they stay the same memory in the program.
    fn join_shared_runs(&mut self, agg: &mut Aggregate) {
        let mut runs: Vec<(u64, u64, ir::GlobalId)> = self
            .ct
            .frozen
            .iter()
            .map(|(&(p, bytes), &g)| (p, bytes, g))
            .collect();

        runs.sort_unstable_by_key(|&(p, bytes, g)| (p, bytes, g.0));
        let mut moved: HashMap<ir::GlobalId, (ir::GlobalId, i64)> = HashMap::default();
        let mut first = 0;

        while first < runs.len() {
            let start = runs[first].0;
            let mut end = start + runs[first].1;
            let mut last = first + 1;

            while last < runs.len() && runs[last].0 <= end {
                end = end.max(runs[last].0 + runs[last].1);
                last += 1;
            }

            if last - first > 1 {
                self.join_runs(&runs[first..last], end, &mut moved);
            }

            first = last;
        }

        if moved.is_empty() {
            return;
        }

        let redirect = |relocs: &mut Vec<ir::Reloc>| {
            for reloc in relocs {
                if let ir::RelocTarget::Global(g) = reloc.target
                    && let Some(&(to, by)) = moved.get(&g)
                {
                    reloc.target = ir::RelocTarget::Global(to);
                    reloc.addend += by;
                }
            }
        };

        redirect(&mut agg.relocs);

        for &(_, _, g) in &runs {
            redirect(&mut self.out.program.globals[g.0 as usize].relocs);
        }
    }

    /// Move the copies `runs`, in address order and ending at `end`, into the first one's global,
    /// and leave the others empty. `moved` says where a pointer to each now goes.
    fn join_runs(
        &mut self,
        runs: &[(u64, u64, ir::GlobalId)],
        end: u64,
        moved: &mut HashMap<ir::GlobalId, (ir::GlobalId, i64)>,
    ) {
        let (start, _, into) = runs[0];
        let align = runs
            .iter()
            .map(|r| self.out.program.globals[r.2.0 as usize].align)
            .max()
            .unwrap_or(1)
            .max(1);
        // Each address keeps its alignment.
        let lead = start % align;
        // One more byte: the NUL after a frozen string.
        let size = lead + (end - start) + 1;
        let mut init = vec![0u8; size as usize];
        let mut relocs: Vec<ir::Reloc> = Vec::new();

        for &(p, _, g) in runs {
            let at = lead + (p - start);
            let global = &mut self.out.program.globals[g.0 as usize];
            let part = std::mem::take(&mut global.init);

            init[at as usize..at as usize + part.len() - 1]
                .copy_from_slice(&part[..part.len() - 1]);

            for mut reloc in std::mem::take(&mut global.relocs) {
                reloc.offset += at;
                relocs.push(reloc);
            }

            global.size = 0;
            moved.insert(g, (into, at as i64));
        }

        relocs.sort_by_key(|r| r.offset);
        relocs.dedup_by_key(|r| r.offset);
        let pointer = self.options.layout().pointer_size as usize;

        // A copy made through a type without the pointer still held the interpreter's address.
        for reloc in &relocs {
            let at = reloc.offset as usize;

            init[at..at + pointer].fill(0);
        }

        let global = &mut self.out.program.globals[into.0 as usize];

        global.size = size;
        global.align = align;
        global.init = init;
        global.relocs = relocs;
    }

    /// The `s64` a frozen value holds at `offset`, which `agg` copied from `addr` a moment ago.
    fn frozen_u64(&self, agg: &Aggregate, offset: u64, addr: u64, span: Span) -> Result<u64> {
        let at = offset as usize;

        match agg.bytes.get(at..at + 8) {
            Some(bytes) => Ok(self.options.layout().read_u64(bytes)),
            None => self.ct.program_u64(addr, span),
        }
    }

    /// The pointer a frozen value holds at `offset`, which `agg` copied from `addr` a moment ago.
    fn frozen_ptr(&self, agg: &Aggregate, offset: u64, addr: u64, span: Span) -> Result<u64> {
        let at = offset as usize;
        let size = self.options.layout().pointer_size as usize;

        match agg.bytes.get(at..at + size) {
            Some(bytes) => Ok(self.options.layout().read_ptr(bytes)),
            None => self.ct.program_ptr(addr, span),
        }
    }

    /// Zero what a view at `offset` has after its data pointer, up to `size`: with addresses of
    /// four bytes, four that nothing writes.
    fn clear_after_data(&self, agg: &mut Aggregate, offset: u64, size: u64) {
        let view = self.ty.types.builtins().view;
        let from = offset + view.data + self.options.layout().ptr_bytes();

        if let Some(bytes) = agg.bytes.get_mut(from as usize..(offset + size) as usize) {
            bytes.fill(0);
        }
    }

    /// Store the pointer `p` in a frozen value at `offset`.
    fn put_frozen_ptr(&self, agg: &mut Aggregate, offset: u64, p: u64) {
        self.options
            .layout
            .write_ptr(&mut agg.bytes[offset as usize..], p);
    }

    /// Zero the pointer in a frozen value at `offset`.
    fn clear_frozen_ptr(&self, agg: &mut Aggregate, offset: u64) {
        let at = offset as usize;

        agg.bytes[at..at + self.options.layout().pointer_size as usize].fill(0);
    }

    /// Turn pointers inside a value read from interpreter memory into relocations,
    /// copying pointed-to data that does not live in a global.
    fn freeze(
        &mut self,
        agg: &mut Aggregate,
        offset: u64,
        addr: u64,
        ty: TypeId,
        span: Span,
    ) -> Result<()> {
        let layout = *self.ty.types.builtins();
        // A distinct or `isa` type holds the pointers its base does.
        let repr = self.ty.types.repr_struct(ty);

        match self.ty.types.kind(repr).clone() {
            TypeKind::Struct(s) => {
                self.layout_struct(s, span)?;
                let info = self.ty.types.struct_info(s).clone();

                if info.is_union {
                    let size = self.size_of(ty, span)?;

                    self.reject_union_heap_view(agg, offset, &info, span)?;

                    return self.freeze_union_words(agg, offset, size);
                }

                for field in info.fields.iter() {
                    self.freeze(
                        agg,
                        offset + field.offset,
                        addr + field.offset,
                        field.ty,
                        span,
                    )?;
                }

                self.clear_padding(agg, offset, &info);
            }
            TypeKind::Array {
                elem,
                kind: ArrayKind::Fixed(n),
            } => {
                let size = self.size_of(elem, span)?;

                for i in 0..n {
                    self.freeze(agg, offset + i * size, addr + i * size, elem, span)?;
                }
            }
            TypeKind::Array {
                elem,
                kind,
            } => {
                let count = self.frozen_u64(
                    agg,
                    offset + layout.view.count,
                    addr + layout.view.count,
                    span,
                )?;
                let data = self.frozen_ptr(
                    agg,
                    offset + layout.view.data,
                    addr + layout.view.data,
                    span,
                )?;
                let esize = self.size_of(elem, span)?;
                let after_data = match kind {
                    ArrayKind::Resizable => layout.resizable.allocated,
                    _ => layout.view.size,
                };

                self.clear_after_data(agg, offset, after_data);

                // Only the elements in use: the unused capacity of a resizable array is memory the
                // program never wrote, so copying it would put whatever the interpreter's heap held
                // before into the output, differently from one run to the next.
                self.freeze_pointer(
                    agg,
                    offset + layout.view.data,
                    Run {
                        p: data,
                        elem,
                        bytes: esize * count,
                        count,
                        single: false,
                    },
                    span,
                )?;

                if kind == ArrayKind::Resizable {
                    // The frozen copy is not owned by any allocator.
                    let allocated = (offset + layout.resizable.allocated) as usize;
                    let end = (offset + layout.resizable.size) as usize;

                    agg.bytes[allocated..end].fill(0);
                    self.options
                        .layout
                        .write_u64(&mut agg.bytes[allocated..], count);
                }
            }
            TypeKind::String => {
                let count = self.frozen_u64(
                    agg,
                    offset + layout.view.count,
                    addr + layout.view.count,
                    span,
                )?;
                let data = self.frozen_ptr(
                    agg,
                    offset + layout.view.data,
                    addr + layout.view.data,
                    span,
                )?;

                self.clear_after_data(agg, offset, layout.view.size);
                self.freeze_pointer(
                    agg,
                    offset + layout.view.data,
                    Run {
                        p: data,
                        elem: TypeId::U8,
                        bytes: count,
                        count,
                        single: false,
                    },
                    span,
                )?;
            }
            TypeKind::Pointer(to) => {
                let p = self.frozen_ptr(agg, offset, addr, span)?;
                let size = if to == TypeId::VOID {
                    0
                } else {
                    self.size_of(to, span)?
                };

                self.freeze_pointer(
                    agg,
                    offset,
                    Run {
                        p,
                        elem: to,
                        bytes: size,
                        count: 1,
                        single: true,
                    },
                    span,
                )?;
            }
            TypeKind::Type => {
                let p = self.frozen_ptr(agg, offset, addr, span)?;

                if p != 0 {
                    let t = self.type_at(p, span)?;
                    let g = self.type_info_global(t, span)?;

                    agg.relocs.push(ir::Reloc {
                        offset,
                        target: ir::RelocTarget::Global(g),
                        addend: 0,
                    });
                    self.clear_frozen_ptr(agg, offset);
                }
            }
            TypeKind::Proc(_) => {
                let p = self.frozen_ptr(agg, offset, addr, span)?;

                self.clear_frozen_ptr(agg, offset);

                if let Some(func) = self.ct.interp.func_of(p) {
                    agg.relocs.push(ir::Reloc {
                        offset,
                        target: ir::RelocTarget::Func(func),
                        addend: 0,
                    });
                } else if self.ct.interp.is_integer_address(p) {
                    // Sentinels cast to a procedure type (`SIG_IGN`, `SIG_ERR`) stay integers.
                    self.put_frozen_ptr(agg, offset, p);
                } else {
                    return err(
                        Code::CompileTimeValueUnreadable,
                        span,
                        "a compile-time value holds a foreign procedure address",
                    );
                }
            }
            TypeKind::Any => {
                let t = self.frozen_ptr(
                    agg,
                    offset + layout.any.type_,
                    addr + layout.any.type_,
                    span,
                )?;
                let v = self.frozen_ptr(
                    agg,
                    offset + layout.any.value_pointer,
                    addr + layout.any.value_pointer,
                    span,
                )?;

                agg.bytes[offset as usize..(offset + layout.any.size) as usize].fill(0);

                if t != 0 {
                    let vt = self.type_at(t, span)?;
                    let g = self.type_info_global(vt, span)?;

                    agg.relocs.push(ir::Reloc {
                        offset,
                        target: ir::RelocTarget::Global(g),
                        addend: 0,
                    });
                    let size = self.size_of(vt, span)?;

                    self.freeze_pointer(
                        agg,
                        offset + layout.any.value_pointer,
                        Run {
                            p: v,
                            elem: vt,
                            bytes: size,
                            count: 1,
                            single: false,
                        },
                        span,
                    )?;
                }
            }
            _ => {}
        }

        Ok(())
    }

    /// Zero the bytes of the struct at `offset` that no member holds. Compile-time code never
    /// wrote them, so they are what its stack held before, addresses of this run of the compiler
    /// among them, and would differ in the output from one build to the next.
    fn clear_padding(&self, agg: &mut Aggregate, offset: u64, info: &StructInfo) {
        let mut held = 0;
        let mut hold = |start: u64, end: u64| {
            if start > held {
                let gap = (offset + held) as usize..(offset + start) as usize;

                if let Some(bytes) = agg.bytes.get_mut(gap) {
                    bytes.fill(0);
                }
            }

            held = held.max(end);
        };
        let end = |field: &Field| field.offset + self.ty.types.size_of(field.ty);

        if info.fields.is_sorted_by_key(|field| field.offset) {
            for field in info.fields.iter() {
                hold(field.offset, end(field));
            }
        } else {
            // `#overlay` and `#place` put a member before the one declared above it, where it can
            // hold what looks like a gap.
            let mut fields: Vec<&Field> = info.fields.iter().collect();

            fields.sort_unstable_by_key(|field| field.offset);

            for field in fields {
                hold(field.offset, end(field));
            }
        }

        hold(info.size, info.size);
    }

    /// A string or view member of a union that points into memory only the interpreter holds
    /// cannot be kept: which member is live is not recorded, so its elements are not copied, and
    /// a null pointer with the count beside it is not the value.
    fn reject_union_heap_view(
        &self,
        agg: &Aggregate,
        offset: u64,
        info: &StructInfo,
        span: Span,
    ) -> Result<()> {
        let layout = self.options.layout();
        let data_at = self.ty.types.builtins().view.data;

        for field in info.fields.iter() {
            let view = matches!(
                self.ty.types.kind(self.ty.types.repr_struct(field.ty)),
                TypeKind::String
                    | TypeKind::Array {
                        kind: ArrayKind::View,
                        ..
                    }
            );
            let at = (offset + field.offset) as usize;
            let data = at + data_at as usize;
            let (Some(count), Some(data)) = (
                agg.bytes.get(at..at + 8),
                agg.bytes.get(data..data + layout.pointer_size as usize),
            ) else {
                continue;
            };
            let (count, p) = (layout.read_u64(count), layout.read_ptr(data));

            if view
                && count.cast_signed() > 0
                && !self.ct.interp.is_integer_address(p)
                && self.ct.interp.global_at(p).is_none()
                && holds_host_address(p, usize::BITS, |p| self.ct.interp.read(p, 1).is_some())
            {
                return err(
                    Code::CompileTimeValueUnreadable,
                    span,
                    "a union in a compile-time value holds a string or view of memory allocated \
                     while compiling; keep it outside the union",
                );
            }
        }

        Ok(())
    }

    /// A union has no single type for its bytes, so each aligned word that is an address into
    /// compile-time memory is handled as an opaque pointer is: relocated when it points into a
    /// global, null when it points at memory only the interpreter holds. Other words are data.
    /// See `holds_host_address` for what counts as an address.
    fn freeze_union_words(&mut self, agg: &mut Aggregate, offset: u64, size: u64) -> Result<()> {
        let word = self.options.layout().ptr_bytes();

        for at in (offset..offset + size / word * word).step_by(word as usize) {
            let Some(bytes) = agg.bytes.get(at as usize..(at + word) as usize) else {
                break;
            };
            let p = self.options.layout().read_ptr(bytes);

            if p == 0 || self.ct.interp.is_integer_address(p) {
                continue;
            }

            if let Some((g, off)) = self.ct.interp.global_at(p)
                && !self.ct.temporary.holds(g)
            {
                self.clear_frozen_ptr(agg, at);
                agg.relocs.push(ir::Reloc {
                    offset: at,
                    target: ir::RelocTarget::Global(g),
                    addend: off as i64,
                });
            } else if holds_host_address(p, usize::BITS, |p| self.ct.interp.read(p, 1).is_some()) {
                self.clear_frozen_ptr(agg, at);
            }
        }

        Ok(())
    }

    /// The start and size of the block compile-time code allocated that holds `p`: as `malloc`
    /// was asked for it, or as the default allocator was, whose blocks have their size and the
    /// start of the `malloc` block in the two words before their contents.
    fn compile_time_block(&self, p: u64) -> Option<(u64, u64)> {
        if self.options.layout().pointer_size != 8 {
            return None;
        }

        let (region, asked) = crate::memory_limit::heap_block(p)?;
        let word = |at: u64| {
            let bytes = self.ct.interp.read(at, 8)?;

            Some(self.options.layout().read_u64(&bytes))
        };

        // `Allocation_Header` is 32 bytes; contents of a cache line or more are pushed up to
        // the next line, with 56 bytes asked for that purpose (`aligned-blocks.jai`).
        for before in (32..=88).step_by(8).take_while(|&before| before <= asked) {
            let contents = region + before;

            if word(contents - 8) != Some(region) {
                continue;
            }

            // The allocator that `malloc` backs (`default-c.jai`) tags that word and keeps the
            // size in the one before.
            let size = match word(contents - 16)? {
                tag if tag == C_BLOCK_TAG ^ contents => word(contents - 24)?,
                size => size,
            };

            if (asked.checked_sub(size) == Some(32) || asked.checked_sub(size) == Some(88))
                && size <= asked - before
            {
                return (contents..=contents + size)
                    .contains(&p)
                    .then_some((contents, size));
            }
        }

        Some((region, asked))
    }

    /// The bytes of a copied block past what its type describes are copied as they are, so an
    /// address of other compile-time memory there would be left in the program.
    fn reject_untyped_pointers(
        &self,
        contents: &[u8],
        start: u64,
        typed: u64,
        span: Span,
    ) -> Result<()> {
        let end = start + contents.len() as u64;
        let pointer = contents
            .as_chunks::<8>()
            .0
            .iter()
            .skip(typed.div_ceil(8) as usize)
            .map(|word| self.options.layout().read_u64(word))
            .any(|v| {
                !(start..=end).contains(&v)
                    && !self.ct.interp.is_integer_address(v)
                    && crate::memory_limit::heap_block(v).is_some()
            });

        if pointer {
            return err(
                Code::CompileTimeValueUnreadable,
                span,
                "a compile-time value points at a block that holds more than the pointer's type \
                 describes, with pointers in the rest that cannot be kept; point at it with the \
                 larger type",
            );
        }

        Ok(())
    }

    /// Replace the pointer at `offset` with a relocation to (a frozen copy of) `count` elements at `p`.
    fn freeze_pointer(
        &mut self,
        agg: &mut Aggregate,
        offset: u64,
        run: Run,
        span: Span,
    ) -> Result<()> {
        let Run {
            p,
            elem,
            bytes,
            count,
            single,
        } = run;

        self.clear_frozen_ptr(agg, offset);

        if p == 0 {
            return Ok(());
        }

        // One past a global's last byte (`table.data + table.count`) is still that global's. No
        // block of the heap starts there: each has its bookkeeping first.
        let in_global = self.ct.interp.global_at(p).or_else(|| {
            let (g, last) = self.ct.interp.global_at(p - 1)?;

            Some((g, last + 1))
        });

        if let Some((g, off)) = in_global
            && !self.ct.temporary.holds(g)
        {
            agg.relocs.push(ir::Reloc {
                offset,
                target: ir::RelocTarget::Global(g),
                addend: off as i64,
            });
            return Ok(());
        }

        if self.ct.interp.is_integer_address(p) {
            // Integers cast to pointers (handle-like constants such as `cast(*void) 32512` or
            // `HKEY_CLASSES_ROOT`) have no memory to freeze.
            self.put_frozen_ptr(agg, offset, p);
            return Ok(());
        }

        if bytes == 0 {
            // Opaque pointers have no pointee extent, so there is no data to capture. Globals
            // above still relocate. Memory only the interpreter holds has no address in the
            // program (copying it would make the output depend on where the host put it), so
            // the pointer is null; anything else is a number and stays one.
            if self.ct.interp.read(p, 1).is_none() {
                self.put_frozen_ptr(agg, offset, p);
            }

            return Ok(());
        }

        // `to_c_string`'s result, a `*Base` at the head of a larger thing, `data + count`: the
        // pointee's size is not what the pointer reaches, the block it was allocated as is.
        let block = single
            .then(|| self.compile_time_block(p))
            .flatten()
            // Past the last element, a pointee does not fit (the block may be a few bytes longer
            // than the array in it).
            .filter(|&(start, len)| (p == start && bytes < len) || p + bytes > start + len);
        let typed = block.map(|(start, len)| {
            if p == start {
                (1, bytes)
            } else {
                (len / bytes, len / bytes * bytes)
            }
        });
        // Where in the copy the pointer points.
        let mut into = 0;
        let (p, bytes, count) = match (block, typed) {
            (Some((start, len)), Some((elements, _))) => {
                into = (p - start).cast_signed();
                (start, len, elements)
            }
            _ => (p, bytes, count),
        };

        // Nothing to copy where nothing can be read: an integer cast to a pointer that the
        // range above does not catch (`cast(*T) 80000000`). It stays a number, like those.
        let Some(contents) = self.ct.interp.read(p, bytes as usize) else {
            self.put_frozen_ptr(agg, offset, p);
            return Ok(());
        };

        if let Some(&g) = self.ct.frozen.get(&(p, bytes)) {
            agg.relocs.push(ir::Reloc {
                offset,
                target: ir::RelocTarget::Global(g),
                addend: into,
            });
            return Ok(());
        }

        let align = if elem == TypeId::VOID {
            self.options.layout().pointer_align as u64
        } else {
            self.align_of(elem, span)?
        };
        // A whole block may hold more than the type says, with `malloc`'s alignment.
        let align = if block.is_some() {
            align.max(16)
        } else {
            align
        };

        if let Some((_, typed)) = typed {
            self.reject_untyped_pointers(&contents, p, typed, span)?;
        }

        // Registered before its contents are frozen, so a pointer back to it ends the walk.
        let g = self.out.program.add_global(ir::Global {
            name: "frozen".into(),
            size: bytes + 1,
            align,
            init: Vec::new(),
            relocs: Vec::new(),
            read_only: false,
            export: None,
            section: None,
        });

        self.ct.frozen.insert((p, bytes), g);
        let mut inner = Aggregate {
            bytes: contents,
            relocs: Vec::new(),
        };

        if elem != TypeId::U8 && elem != TypeId::VOID {
            let esize = self.size_of(elem, span)?;

            for i in 0..count {
                self.freeze(&mut inner, i * esize, p + i * esize, elem, span)?;
            }
        }

        let mut init = inner.bytes;

        init.push(0); // NUL after frozen strings
        let global = &mut self.out.program.globals[g.0 as usize];

        global.init = init;
        global.relocs = inner.relocs;
        agg.relocs.push(ir::Reloc {
            offset,
            target: ir::RelocTarget::Global(g),
            addend: into,
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::holds_host_address;

    #[test]
    fn a_readable_word_is_an_address_only_on_a_64_bit_host() {
        assert!(holds_host_address(0x1234_5678, 64, |_| true));
        assert!(!holds_host_address(0x1234_5678, 64, |_| false));
        assert!(!holds_host_address(0x1234_5678, 32, |_| true));
    }
}

//! What each compile-time run starts with. It has empty temporary storage of its own, so what it
//! gives does not depend on what ran before it, and one answered from the cache leaves nothing to
//! make up for. What a run left there stays valid until the compile ends.
//!
//! A run inside another starts with the context the outermost one started with: a constant does
//! not depend on which run asks for it first.
use super::Compiler;
use crate::diagnostics::Diagnostic;
use crate::interp::Trap;
use crate::ir;

/// The memory runs of one nesting depth take their first pages from, one after the other.
#[derive(Clone, Copy)]
struct Room {
    buffer: ir::GlobalId,
    used: u64,
}

/// The record behind `context.temporary_storage` in compile-time code.
#[derive(Clone)]
pub(crate) struct Record {
    pub global: ir::GlobalId,
    /// What it holds as a run starts, but for its page, and the size of the context it is in.
    /// Kept here, as a finished compile drops what its globals start with.
    pub start: std::sync::Arc<[u8]>,
    pub context: usize,
    /// Where the record holds the address of its page, and how many bytes are in use.
    pub data: u64,
    pub total: u64,
    /// The bytes of a run's first page.
    pub page: u64,
}

#[derive(Default)]
pub(crate) struct Temporary {
    pub(crate) record: Option<Record>,
    /// Every buffer made. They start empty in the program, so a pointer into one is frozen by
    /// copying what it points at, not by relocating to the global.
    buffers: Vec<ir::GlobalId>,
    /// One for each depth of runs inside runs, up to the deepest so far.
    rooms: Vec<Room>,
    /// How many runs with storage are going on.
    depth: usize,
    /// The bytes of the context when the outermost of them started, and whether a global was
    /// changed then (`Compiler::compile_time_state_changed`).
    context: Vec<u8>,
    pub(in crate::sema) changed: bool,
}

impl Temporary {
    /// Whether a run is going on.
    pub(in crate::sema) fn running(&self) -> bool {
        self.depth > 0
    }

    /// Has the runs inside the one going on start with the context `start`, where `changed` says
    /// whether a global had changed. What it was before, to be given back the same way.
    pub(in crate::sema) fn restart(&mut self, start: Vec<u8>, changed: bool) -> (Vec<u8>, bool) {
        (
            std::mem::replace(&mut self.context, start),
            std::mem::replace(&mut self.changed, changed),
        )
    }

    /// Whether `g` is memory of temporary storage.
    pub(crate) fn holds(&self, g: ir::GlobalId) -> bool {
        self.buffers.contains(&g)
    }
}

/// Why the record and the context can be read and written: the compiler made them.
const OWN: &str = "the context of compile-time code is the compiler's own memory";

impl Compiler {
    /// Calls the compile-time function `id` with the context at `context` and empty temporary
    /// storage. The run around it, if any, has its own of both back afterwards.
    pub(in crate::sema) fn call_from_the_start(
        &mut self,
        id: ir::FuncId,
        context: u64,
        deferred: &mut Option<Box<Diagnostic>>,
    ) -> std::result::Result<Vec<u64>, Trap> {
        let Some(record) = self.ct.temporary.record.clone() else {
            return self.call_with_dependencies(id, &[context], deferred);
        };
        let depth = self.ct.temporary.depth;
        let room = self.temporary_room(depth, record.page);
        let program = &self.out.program;
        let page = self.ct.interp.global_addr(program, room.buffer)? + room.used;
        let at = self.ct.interp.global_addr(program, record.global)?;
        let mut fresh = record.start.to_vec();
        let around = self.ct.interp.read(at, fresh.len()).expect(OWN);

        self.options
            .layout
            .write_ptr(&mut fresh[record.data as usize..], page);
        assert!(self.ct.interp.write(at, &fresh), "{OWN}");

        let size = record.context;
        let mut context_around = None;

        if depth == 0 {
            let start = &mut self.ct.temporary.context;

            start.resize(size, 0);
            assert!(self.ct.interp.read_into(context, start), "{OWN}");
            self.ct.temporary.changed = self.ct.state_changed.is_none_or(|(_, changed)| changed);
        } else {
            let start = &self.ct.temporary.context;

            context_around = Some(self.ct.interp.read(context, size).expect(OWN));
            assert!(self.ct.interp.write(context, start), "{OWN}");
        }

        self.ct.temporary.depth += 1;
        let result = self.call_with_dependencies(id, &[context], deferred);

        self.ct.temporary.depth = depth;

        if let Some(around) = context_around {
            assert!(self.ct.interp.write(context, &around), "{OWN}");
        }

        // What did not fit the first page is in pages of the allocator's.
        let used = self.ct.interp.read_u64(at + record.total).expect(OWN);

        self.ct.temporary.rooms[depth].used += used.min(record.page).next_multiple_of(16);
        assert!(self.ct.interp.write(at, &around), "{OWN}");
        result
    }

    /// Where the next run at `depth` takes its first page of `page` bytes from.
    fn temporary_room(&mut self, depth: usize, page: u64) -> Room {
        if let Some(&room) = self.ct.temporary.rooms.get(depth)
            && room.used <= page
        {
            return room;
        }

        let room = Room {
            buffer: self.temporary_buffer(page),
            used: 0,
        };

        self.ct.temporary.rooms.truncate(depth);
        self.ct.temporary.rooms.push(room);
        room
    }

    /// A buffer with room for the first pages of two runs, so that small runs share one.
    fn temporary_buffer(&mut self, page: u64) -> ir::GlobalId {
        let buffer = self.out.program.add_scratch_global(ir::Global {
            name: "compile_time_temporary".into(),
            size: page * 2,
            align: 16,
            init: Vec::new(),
            relocs: Vec::new(),
            read_only: false,
            export: None,
            section: None,
        });

        self.ct.temporary.buffers.push(buffer);
        buffer
    }
}

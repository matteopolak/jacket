//! What the handles of the scheduler name: each its own thread, semaphore or event, or one that
//! several handles share under a name.
use std::sync::Arc;

use super::Object;
use crate::fxhash::HashMap;
use crate::interp::windows_types::Handle;

enum Entry {
    Own(Object),
    /// One of the handles to the object of this name.
    Named(Arc<str>),
}

/// An object with a name, and how many handles are open to it: it ends with the last.
struct Named {
    object: Object,
    handles: usize,
}

/// The open handles. Events and semaphores share one set of names, as in Windows.
#[derive(Default)]
pub(in crate::interp::threads) struct Objects {
    handles: HashMap<Handle, Entry>,
    named: HashMap<Arc<str>, Named>,
}

impl Objects {
    pub(in crate::interp::threads) fn contains_key(&self, handle: Handle) -> bool {
        self.handles.contains_key(&handle)
    }

    pub(in crate::interp::threads) fn get(&self, handle: Handle) -> Option<&Object> {
        match self.handles.get(&handle)? {
            Entry::Own(object) => Some(object),
            Entry::Named(name) => self.of_name(name),
        }
    }

    pub(in crate::interp::threads) fn get_mut(&mut self, handle: Handle) -> Option<&mut Object> {
        match self.handles.get_mut(&handle)? {
            Entry::Own(object) => Some(object),
            Entry::Named(name) => self.named.get_mut(name).map(|named| &mut named.object),
        }
    }

    pub(in crate::interp::threads) fn insert(&mut self, handle: Handle, object: Object) {
        self.handles.insert(handle, Entry::Own(object));
    }

    /// Close `handle`. The object, when no other handle is open to it.
    pub(in crate::interp::threads) fn remove(&mut self, handle: Handle) -> Option<Object> {
        let name = match self.handles.remove(&handle)? {
            Entry::Own(object) => return Some(object),
            Entry::Named(name) => name,
        };
        let named = self.named.get_mut(&name)?;

        named.handles -= 1;

        if named.handles > 0 {
            return None;
        }

        self.named.remove(&name).map(|named| named.object)
    }

    /// The object called `name`.
    pub(super) fn of_name(&self, name: &str) -> Option<&Object> {
        self.named.get(name).map(|named| &named.object)
    }

    /// Makes `handle` one more handle to the object called `name`, which is `object` when there is
    /// none yet.
    pub(super) fn insert_named(&mut self, handle: Handle, name: &Arc<str>, object: Object) {
        self.named
            .entry(name.clone())
            .or_insert(Named {
                object,
                handles: 0,
            })
            .handles += 1;
        self.handles.insert(handle, Entry::Named(name.clone()));
    }
}

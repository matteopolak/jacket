//! A body that frees storage reachable from a parameter releases that argument.
use std::sync::Arc;

use super::*;

pub(super) fn summaries(source: &str) -> (Compiler, Summaries) {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let mut c = Compiler::new(options, Arc::new(NativeFs));
    let mut facts = IdeFacts::new(vec![IdeRoot::Virtual]);

    facts.lint = true;
    c.ed.record(facts);
    c.begin_sources(&[ProgramSource::String(source.into())])
        .unwrap();
    c.finish_program().unwrap();
    assert!(c.ide_check_all().is_empty());
    let all = Summaries::build(&c);
    (c, all)
}

pub(super) fn summary<'a>(c: &Compiler, all: &'a Summaries, name: &str) -> &'a Summary {
    let id =
        c.pr.procs
            .iter()
            .position(|p| p.name.as_str() == name)
            .unwrap();
    &all.procs[&ProcId(id as u32)]
}

fn contents(c: &Compiler, all: &Summaries, name: &str) -> Option<(Vec<String>, bool)> {
    let released = summary(c, all, name).released_contents(0)?;
    let fields = released
        .fields
        .map(|f| {
            f.iter()
                .map(|chain| {
                    chain
                        .iter()
                        .map(|n| n.as_str())
                        .collect::<Vec<_>>()
                        .join(".")
                })
                .collect()
        })
        .unwrap_or_default();

    Some((fields, released.reset))
}

#[test]
fn bodies_release_what_their_argument_owns() {
    let (c, all) = summaries(
        r#"
        #import "Basic";
        Holder :: struct { name: string; items: [..] int; other: int; ptr: *u8; allocator: Allocator; inner: Holder_Inner; }
        Holder_Inner :: struct { data: *s32; scroll: s32; }
        rel_nested :: (h: *Holder) { free(h.inner.data); }
        rel_nested_via :: (h: *Holder) { rel_nested(h); }
        rel_name :: (h: *Holder) { free(h.name); }
        rel_reset :: (h: *Holder) { free(h.name); h.name = ""; }
        rel_items :: (h: *Holder) { array_reset(*h.items); }
        rel_both :: (h: *Holder) { rel_name(h); array_reset(*h.items); h.* = .{}; }
        rel_via :: (h: *Holder) { rel_name(h); }
        rel_allocator :: (h: *Holder) { h.allocator.proc(.FREE, 0, 0, h.ptr, h.allocator.data); }
        rel_conditional :: (h: *Holder, c: bool) { if c free(h.name); }
        rel_maybe_reset :: (h: *Holder, c: bool) { free(h.name); if c h.name = ""; }
        rel_temp :: (h: *Holder) { t := copy_string("x"); free(t); }
        rel_whole :: (h: *Holder) { free(h); }
        main :: () {}
    "#,
    );
    let strings = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();

    assert_eq!(
        contents(&c, &all, "rel_name"),
        Some((strings(&["name.data"]), false))
    );
    assert_eq!(
        contents(&c, &all, "rel_nested"),
        Some((strings(&["inner.data"]), false))
    );
    assert_eq!(
        contents(&c, &all, "rel_nested_via"),
        Some((strings(&["inner.data"]), false))
    );
    assert_eq!(
        contents(&c, &all, "rel_via"),
        Some((strings(&["name.data"]), false))
    );
    assert_eq!(
        contents(&c, &all, "rel_items"),
        Some((strings(&["items.data"]), true))
    );
    assert_eq!(
        contents(&c, &all, "rel_allocator"),
        Some((strings(&["ptr"]), false))
    );
    // Freed and then written over: released, and usable again.
    assert_eq!(
        contents(&c, &all, "rel_reset"),
        Some((strings(&["name.data"]), true))
    );
    let (fields, reset) = contents(&c, &all, "rel_both").unwrap();

    assert!(reset && fields.len() == 2, "{fields:?}");
    // Written over on only some paths: the argument may still hold the released storage.
    assert_eq!(
        contents(&c, &all, "rel_maybe_reset"),
        Some((strings(&["name.data"]), false))
    );
    // Not on every path, or not the argument's: nothing to rely on.
    assert_eq!(contents(&c, &all, "rel_conditional"), None);
    assert_eq!(contents(&c, &all, "rel_temp"), None);
    // The argument itself is a plain release.
    assert_eq!(contents(&c, &all, "rel_whole"), None);
}

/// The definitely freed places of `name`, as (parameter, member names and `*` for a pointee).
fn freed(c: &Compiler, all: &Summaries, name: &str) -> Vec<(usize, String)> {
    let mut places: Vec<_> = summary(c, all, name)
        .guaranteed
        .keys()
        .filter(|e| e.kind == Kind::Free && e.guard.is_none())
        .filter_map(|e| {
            let Root::Parameter(formal) = e.target.root else {
                return None;
            };
            let steps: String = e
                .target
                .steps
                .iter()
                .map(|s| match s {
                    Step::Field(name) => format!(".{}", name.as_str()),
                    Step::Deref => ".*".to_string(),
                    _ => ".?".to_string(),
                })
                .collect();

            Some((formal, steps))
        })
        .collect();

    places.sort();
    places.dedup();
    places
}

#[test]
fn a_field_freed_after_a_store_frees_the_stored_value() {
    let (c, all) = summaries(
        r#"
        #import "Basic";
        Holder :: struct { storage: *int; }
        replace_then_free :: (h: *Holder, new: *int) { h.storage = new; free(h.storage); }
        free_then_replace :: (h: *Holder, new: *int) { free(h.storage); h.storage = new; }
        main :: () {}
    "#,
    );

    // The stored value is the second parameter; the old value stays.
    assert_eq!(freed(&c, &all, "replace_then_free"), [(1, String::new())]);
    // The old value is the one freed, and the member is written over afterwards.
    assert_eq!(
        freed(&c, &all, "free_then_replace"),
        [(0, ".storage.*".to_string())]
    );
    assert_eq!(
        contents(&c, &all, "free_then_replace"),
        Some((vec!["storage".to_string()], true))
    );
}

#[test]
fn an_array_without_capacity_owns_no_storage_to_release() {
    let (c, all) = summaries(
        r#"
        #import "Basic";
        Holder :: struct { items: [..] int; }
        // Names are looked up in the whole program, so none may match a standard library procedure.
        release_by_value :: (a: [..] int) { if a.allocated == 0 return; free(a.data); }
        release_through :: (h: *Holder) { if h.items.allocated == 0 return; free(h.items.data); }
        release_empty_only :: (a: [..] int) { if a.allocated == 0 free(a.data); }
        release_count :: (a: [..] int) { if a.count == 0 return; free(a.data); }
        release_custom :: (a: [..] int) { if a.allocated == 0 return; if a.allocator.proc a.allocator.proc(.FREE, 0, 0, a.data, a.allocator.data); else free(a.data); }
        release_array_free :: (a: [..] int) { array_free(a); }
        main :: () {}
    "#,
    );

    assert_eq!(
        freed(&c, &all, "release_by_value"),
        [(0, ".data.*".to_string())]
    );
    assert_eq!(
        freed(&c, &all, "release_custom"),
        [(0, ".data.*".to_string())]
    );
    assert_eq!(
        freed(&c, &all, "release_array_free"),
        [(0, ".data.*".to_string())]
    );
    assert_eq!(
        freed(&c, &all, "release_through"),
        [(0, ".items.data.*".to_string())]
    );
    // Only the capacity says whether storage is owned: a zero count may still hold some, and a
    // release on the empty edge is not guaranteed.
    assert_eq!(freed(&c, &all, "release_empty_only"), []);
    assert_eq!(freed(&c, &all, "release_count"), []);
}

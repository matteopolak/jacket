//! Ours: a body that keeps a value where its caller still reaches it (a global, or storage
//! reached through a parameter) hands it on, directly or through a callee; storage of its own
//! keeps nothing for the caller.
use super::releases::{summaries, summary};

#[test]
fn allocations_kept_through_a_parameter_or_a_global_are_kept_returns() {
    let (c, all) = summaries(
        r#"
        #import "Basic";
        Item :: struct { id: int; }
        Owner :: struct { items: [..] *Item; }
        registry: [..] *Item;
        keep :: (owner: *Owner, item: *Item) { array_add(*owner.items, item); }
        keep_global :: (item: *Item) { array_add(*registry, item); }
        open :: (owner: *Owner) -> *Item { item := New(Item); array_add(*owner.items, item); return item; }
        open_global :: () -> *Item { item := New(Item); array_add(*registry, item); return item; }
        open_nested :: (owner: *Owner) -> *Item { item := New(Item); keep(owner, item); return item; }
        open_wrapped :: (owner: *Owner) -> *Item { return open(owner); }
        open_local :: () -> *Item { items: [..] *Item; item := New(Item); array_add(*items, item); return item; }
        open_other :: (owner: *Owner) -> *Item { kept := New(Item); array_add(*owner.items, kept); item := New(Item); return item; }
        main :: () {
            o: Owner;
            keep(*o, New(Item));
            keep_global(New(Item));
            open(*o);
            open_global();
            open_nested(*o);
            open_wrapped(*o);
            open_local();
            open_other(*o);
        }
    "#,
    );
    let keeps = |name| {
        let mut found: Vec<_> = summary(&c, &all, name).keeps.iter().copied().collect();

        found.sort();
        found
    };
    let kept = |name| {
        let mut found: Vec<_> = summary(&c, &all, name)
            .kept_returns
            .iter()
            .copied()
            .collect();

        found.sort();
        found
    };

    assert_eq!(keeps("keep"), [(1, Some(0))]);
    assert_eq!(keeps("keep_global"), [(0, None)]);
    assert_eq!(kept("open"), [(0, Some(0))]);
    assert_eq!(kept("open_global"), [(0, None)]);
    assert_eq!(kept("open_nested"), [(0, Some(0))]);
    assert_eq!(kept("open_wrapped"), [(0, Some(0))]);
    // Kept only in a local that dies, or another allocation kept: the caller owns the result.
    assert_eq!(kept("open_local"), []);
    assert_eq!(kept("open_other"), []);
}

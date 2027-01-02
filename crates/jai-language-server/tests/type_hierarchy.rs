//! A struct's supertypes are the types it embeds with `using`; its subtypes embed it.
use test_support::lsp::server::{Cursor, Doc, Server, Setup, TypeItem};

const SOURCE: &str = "\
Entity :: struct { id: int; }
Named :: struct { name: string; }
Monster :: struct {
    #as using entity: Entity;
    using named: Named;
    health: int;
}
Dragon :: struct {
    #as using monster: Monster;
    wings: int;
}
Rock :: struct { weight: int; }
main :: () {
    d: Dragon;
}
";

fn open() -> (Server, Doc) {
    let mut server = Setup::lean().start();
    let doc = server.open("/types/main.jai", SOURCE);

    (server, doc)
}

#[track_caller]
fn item(server: &mut Server, doc: &Doc, cursor: impl Cursor) -> TypeItem {
    let mut items = server.type_hierarchy(doc, cursor);

    assert_eq!(items.len(), 1, "{items:?}");
    items.remove(0)
}

fn names(items: &[TypeItem]) -> Vec<&str> {
    items.iter().map(|i| i.name.as_str()).collect()
}

#[test]
fn a_declaration_and_a_use_prepare_the_same_item() {
    let (mut server, doc) = open();
    let declared = item(&mut server, &doc, "Mo|nster :: struct");
    let used = item(&mut server, &doc, "monster: Monst|er");

    assert_eq!(declared, used);
    assert_eq!(declared.name, "Monster");
    assert_eq!(
        declared.selection_range.start,
        doc.position("Monster :: struct")
    );
}

#[test]
fn supertypes_are_the_embedded_types() {
    let (mut server, doc) = open();
    let monster = item(&mut server, &doc, "Mo|nster :: struct");
    let supers = server.supertypes(&monster);

    assert_eq!(names(&supers), ["Entity", "Named"]);
    assert_eq!(server.supertypes(&supers[0]), []);
}

#[test]
fn subtypes_are_the_types_that_embed_it() {
    let (mut server, doc) = open();
    let entity = item(&mut server, &doc, "E|ntity :: struct");
    let subs = server.subtypes(&entity);

    assert_eq!(names(&subs), ["Monster"]);
    assert_eq!(names(&server.subtypes(&subs[0])), ["Dragon"]);
}

#[test]
fn a_struct_that_embeds_nothing_has_no_hierarchy() {
    let (mut server, doc) = open();
    let rock = item(&mut server, &doc, "R|ock ::");

    assert_eq!(server.supertypes(&rock), []);
    assert_eq!(server.subtypes(&rock), []);
}

#[test]
fn only_structs_prepare_an_item() {
    let (mut server, doc) = open();

    assert_eq!(server.type_hierarchy(&doc, "ma|in ::"), []);
}

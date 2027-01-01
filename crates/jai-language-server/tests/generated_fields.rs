//! Fields of a struct whose body compile-time code writes (`#insert #run`) per parameter value,
//! the shape a typed query row takes: one type per query text, its fields named by the query.
use test_support::lsp::server::{Expect::*, Setup};

const PROGRAM: &str = r#"#import "Basic";
fields_for :: (sql: string) -> string {
    if sql == "SELECT id, name FROM users"  return "id: s64; name: string;";
    return "n: s64;";
}
Row :: struct ($sql: string) { #insert #run fields_for(sql); }
Query :: struct ($sql: string) { rows: [..] Row(sql); }
query :: ($sql: string) -> Query(sql) { q: Query(sql); return q; }

main :: () {
    users := query("SELECT id, name FROM users");
    for users.rows  print("%\n", it.na);
    first := users.rows[0];
    print("%\n", first.id);
}
"#;

#[test]
fn generated_fields_complete_and_hover() {
    let mut server = Setup::stdlib().project(&[("main.jai", PROGRAM)]).start();
    let main = server.open_disk("main.jai");

    server
        .completion(&main, "it.|na")
        .check(&["id", "name"], &[]);
    server.completion(&main, "first.|id").check(&["name"], &[]);
    server.hover(&main, "first.|id").check(&[Has("s64")]);
}

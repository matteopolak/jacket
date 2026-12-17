# Editor requests in constant time

Every request of an editor session should answer within 5 ms, whatever the size of the program, without each request being made fast on its own. This note is the design that gets there and the order it is built in. [`tools/bench/lsp_editor.py`](../compiler/language-server.md#editor-session-work) checks each step.

## Why requests waited

Typing in a procedure body of a file of about 4,500 lines, in the generated programs of `tools/bench/lsp_editor.py` (25,000 lines in 6 files, 150,000 in 36), cost one keystroke:

| Work of one keystroke | Grows with |
|---|---|
| Parse of the document (`Syntax::new`, outline, exports) | file |
| Moving the compile's spans to the new text (`settle`: the syntax's spans, then the facts') | program |
| Lints run again on a worker | program |

A request that needed the compile in the text's own positions (semantic tokens, code actions) was parked until the spans had moved; code actions also waited for the lints. Inlay hints, which placed their spans themselves, waited only for the parse.

Moving spans costs what the program costs because a span is a byte offset into its whole file: an edit moves every span after it, in every table that holds one.

## The design

**The compile keeps its own positions.** A compile's spans are offsets into the text it read. After an edit inside one body, the body is checked again in a source of its own (`Compiler::ide_replace_body`), and the file's edit map ([`DocMap`](../../../crates/jai-language-server/src/semantic/doc_map.rs)) says where each part of the compile is in the text now. Nothing in the compile moves.

1. **One conversion.** Every request reads a compile through its placement (`semantic::Placement`): the cursor becomes a part of the compile (the file or a replaced body) and an offset in it, and every span it answers with goes back to the text through the same map. After 64 replaced bodies, an edit outside a body or an edit in a second file, the program is checked again on a worker. Moving the compile's spans to the text (`settle`, `Compiler::ide_rebase_file`) is left only in the lint job, since the lints read a file's tree and text whole, until step 3.
2. **Facts by owner.** The facts a compile records are kept in runs by owner (a body, or the file level) and file (`ide::owned::OwnedLog`), with where each run lies. A request reads the runs that touch the lines it asks about; an edit takes back one body's runs and records them again.
3. **Lints by body.** A body's lints are kept with the body: an edit runs the edited body's lints again, not the program's, on the body's own segment. Code actions answer with the lints there are. Moving spans goes.
4. **Requests never wait.** Every request answers from the newest compile and parse it has. Work for newer text runs on the workers, and the client is asked to fetch hints, tokens, lenses and diagnostics again when it lands.
5. **Parses by item.** An item is one top-level statement of a file with the comments and blank lines before it. After an edit, only the items it touches are lexed and parsed again, up to where the tokens line up with an old item; the rest are kept. The result equals a parse of the whole text, which tests check on random edits.

The rest of the planned work fits the same units. Rechecking only what a signature edit changed is a dependency list per declaration. Bodies on demand check a body when a request first needs it. The shared module base shares the parses and checks of modules that several programs read.

A program a metaprogram built (a project's `first.jai` or `build.jai`) is edited the same way, as long as the metaprogram itself did not load the edited file.

**What still costs more than one body.** References, rename and workspace symbols cost what their matches cost. A signature edit costs what the bodies that use it cost. An edit inside code that generates code (`#run`, `#insert`, macros) checks again what it generated. Opening a program checks all of it once.

**Rejected:**

- Spans relative to their item, so an edit moves none. Every place the compiler reads a span's text or line, or compares files, would change (about 200 files, debug info included), and the editor layer would still convert each span to the document, since a cursor is a document offset. The conversion alone gives the same speed.
- Keeping spans absolute and moving one file's facts in place after an edit: cheaper than today but still work for every fact of a 5,000-line file on each keystroke, which the budget does not allow.
- A general query framework (salsa-style). The type checker is a worklist with polymorph instantiation and compile-time execution, not pure queries; making it one is a rewrite.

## Order

| Step | Changes | Removes |
|---|---|---|
| One conversion | the server's semantic queries | requests parked while spans move |
| Lints by body | the server's lint cache, `jailint`'s entry by body | lints of the whole program per edit, `settle`, `rebase.rs` |
| Requests never wait | the server | parked requests |
| Parses by item | `jaic-syntax` (`Syntax`), the server's document parse | the parse wait |
| Dependencies by declaration | `jaic` (sema) | whole-program checks after a signature edit |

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
5. **Parses by item.** The syntax tree of a document (`jaic::parser::Tree`) is a list of its top-level items. An item is one statement of the top level, with the declarations its expressions hoist before it, or the damaged text one recovery skips. Each item is its own `Arc`, and the spans inside it are relative to where it starts, in a file id no real file has (`ITEM_FILE`). Every position read from an item goes through its `Frame` (`Item::frame().span(span)`), which adds the start; the trees that other code reads whole (`parse_file_ide`, the compile) keep spans of the text, and `Frame::WHOLE` leaves those as they are. After an edit, `Syntax::edited` lexes the touched lines again and builds the new list by walking the old one: an item is kept (the same `Arc`, a new start) when it was read without recovering from an error and neither its tokens nor the tokens it looked at past its end are among the ones the edit replaced, and every other item is read again from the new tokens. An item that starts at the first replaced token is read again too, as a read may look at the token before it. The result is the tree of a parse of the whole text: `incremental_fuzz` (through `verify_relexing`) and the tests of `parser::items_tests` and `lexer::relex_tests` compare every edited tree with a whole one on random edits, including edits that open a comment, a string or a brace, join items, and change `#if`, `#insert`, `#load` and here-strings. A tree is read whole when the lines cannot be lexed alone or a literal is scanned again. The outline, the exports and the symbols read the items through their frames, so an edit costs the items it touches and the old list is not freed with it: whoever still holds the old tree (the outline, a request) keeps it. The readers that need statements in the document's positions (call hierarchy, selection ranges, refactorings) read only the items at the cursor or selection again from the tokens (`Syntax::items_file`); a tree whose literal was scanned again is read whole instead. `jaic::parser::items_read` counts the items a thread has read, which `tests/item_reads.rs` uses to check that a request after an edit reads a few items however long the file is.

6. **Dependencies by declaration.** An edit that adds, removes or replaces top-level declarations, and lies outside any body, is made in the kept compile (`Compiler::ide_replace_declarations`, `Cache::replace_declaration`). While a body is checked, each name it looks up is recorded with the scope it looked from (`IdeFacts::lookups`, by owner). An edit finds the entities, signatures and struct layouts that read the names it touches, makes each of those again from its own declaration, and checks again the bodies that looked the names up, through the same path as a body edit. The rest of what an edit costs is the work around the compile, kept small the same way: the help of an error (similar names, the imports that declare a name) is kept for each error and warning and made again only for one an edit touched or one whose word is near a name the edit declared or took away (`Analysis::forget_suggestions`); the settings files above a folder are read again only after a settings file may have changed (`Index::config_changed`); the closed files no program reaches are read again only when something reported them changed; the programs of the workspace are found again only when an edit touches a line that names a directive, a build call, `main` or a test (`auto_import::shape_kept`), not for a procedure pasted; and the bodies that failed are indexed by the words of their text (`FailedIndex`), kept up to date as bodies are checked again, so the names an edit touches find them without reading every text. A declaration pasted between two others replaces only the new text: the declarations at the ends of the edited block whose text did not change stay in the compile, and so does what was checked against them. A declaration taken out is dropped, and the bodies that named it are checked again and report what is missing; a paste taken out again (an undo) leaves the compile as it was. A pasted procedure costs what its own body and the bodies that call its name cost: on `focus-editor--focus` (`src/buffer.jai`, 2,265 lines) opening the program costs about 12.2 G instructions, a check of the whole program again about 0.58 G, and pasting a procedure into the file (built from `first.jai`), or taking it out again, about 0.04 G. On a generated program of 25,000 lines in one file (`large-25k`, `tools/bench/main.py lsp`), taking out a procedure that a few bodies call costs about 4.0 G instructions in place against 6.6 G for a check of the whole program again, and changing a procedure that a body with a bad signature names costs 3.9 G against 6.5 G; both sit on the 3.6 G a pasted procedure costs there, which is the work around the compile (lints, tokens, hints). Declaring the type that a procedure with an unresolved signature names in its header (probe `did_change_unresolved`, on `large-25k`) costs 3.8 G instructions in place against 7.2 G for the check of the whole program again that it needed. Edits that alternate between two open files (a procedure pasted into each and both taken out, probe `did_change_two_files` on `large-25k-split`: 25,000 lines in a main file and two loaded files) cost 1.3 G instructions an edit, in place; when the compile kept the edits of one file only, every edit after the first checked the program again and an edit cost 2.0 G on average (`tools/bench/main.py lsp` probes `did_change_paste`, `did_change_delete`, `did_change_two_files` and `did_change_large` report instructions on macOS).

   When the edit cannot be made in place, the program is checked again. That is the defined path for these edits, and `jai/stats` says why: `declarations` counts the declarations replaced, and `declarationFallbacks` counts the checks again by reason (`DeclarationFallback`; tests read `Session::compile_work().fallbacks`). The reasons:

   | Reason | The edit |
   |---|---|
   | `placement` | is not one change in one open file the compile still has (several files differ, the file is the metaprogram's own, a metaprogram that loaded the file may have built the program from it, or too many parts replaced in the file since the last check; each file keeps the map of its own replaced parts, so edits that alternate between two files stay in place) |
   | `noDeclarations`, `besideDeclarations` | reaches no declaration: white space, a comment, text between declarations that takes nothing out |
   | `failedBodies` | a procedure of a file the editor checks whole has a signature that did not resolve, its header names one the edit changes, and the declaration that made it is not written in a file of the compile (one whose declaration is, is made again in place with what read the name). A body that failed partway is not a reason: the names it would have looked up after the failure are not recorded, so the edit checks it again when its text names one the edit changes |
   | `notADeclaration`, `syntax` | holds an `#import`, `#if`, `#load` or other statement, a syntax error, or nothing where nothing was |
   | `dropsUse` | takes declarations out that were the only use of a polymorphic instance or library body |
   | `runsCode`, `needsCompileTime`, `ranAtCompileTime`, `dependentRanAtCompileTime`, `compileTimeCodeFailed` | runs or inserts code, or compile-time code ran a procedure the edit changes or checks again, or compile-time code failed in the kept compile: what it did came from the old text |
   | `type` | makes or drops a polymorphic struct, turns a type into something else or the reverse, adds or removes a polymorphic procedure without one replacing it, or a struct holds a type declared in a body |
   | `macro` | takes away a macro, whose expansions hold spans of its text |
   | `readByDirective` | makes again a name that a check made once as the program loaded read: a static `#if`, an `#import`'s arguments, a `using`, a top-level `#run` or `#assert`, or the type of an `#add_context` member |
   | `duplicate` | declares a name another declaration keeps: which of the two an error calls the first depends on the order of the text |
   | `readByMetaprogram` | takes away or makes a declaration of a kind the build program reads from the messages of the program it built (`Message_Typechecked`: its `declarations`, `structs`, procedure headers or bodies); pasting a procedure into a built program is made in place when it reads none |
   | `entryPoint` | makes `main` come, go, change its signature or be something other than a procedure |
   | `operator` | adds or removes an operator overload, which is looked up by operand types, not by name |
   | `unresolved` | declares a procedure whose signature does not resolve |
   | `sharedTree`, `notRecorded`, `noSuchDeclaration` | is made in a compile that cannot take it |

   `tests/lsp/` fixtures and `incremental_fuzz --declarations` apply random additions, removals and replacements of declarations (copies under new names, renames, header type changes, one declaration written over another) and compare the server with a fresh one after each; `incremental_fresh::declaration_edits_agree_with_a_fresh_server` runs a fixed set.

The rest of the planned work fits the same units. Bodies on demand check a body when a request first needs it. The shared module base shares the parses and checks of modules that several programs read.

A program a metaprogram built (a project's `first.jai` or `build.jai`) is edited the same way, as long as the metaprogram itself did not load the edited file. Declarations are edited there when the metaprogram reads none of that kind from its messages (`Compiler::ide_declarations_read_by_metaprogram`).

**Lexing an edit.** The parse thread keeps the lexing and the tree of the text it parsed last. For an edit, `Syntax::edited` lexes again only the lines the edit touches (widened to whole tokens and comments) and moves the tokens and comments after them by the change in length, so the cost follows the edit instead of the file. A text with lexical errors, or one whose edit makes a parse rescan a literal, is lexed and parsed whole. `incremental_fuzz` checks every such lexing and tree against those of the whole text (`verify_relexing`), and `relex_tests` and `items_tests` do the same on random edits of fixed texts.

**What still costs more than one body.** References, rename and workspace symbols cost what their matches cost. A signature edit costs what the bodies that use it cost. The cases of the table above check the program again. An edit inside code that generates code (`#run`, `#insert`, macros) checks again what it generated. Opening a program checks all of it once.

**Rejected:**

- Spans relative to their item in the compile's tree. Every place the compiler reads a span's text or line, or compares files, would change (about 200 files, debug info included), and the editor layer would still convert each span to the document, since a cursor is a document offset. Only the editor's syntax tree is read this way.
- Keeping spans absolute and moving one file's facts in place after an edit: cheaper than today but still work for every fact of a 5,000-line file on each keystroke, which the budget does not allow.
- A general query framework (salsa-style). The type checker is a worklist with polymorph instantiation and compile-time execution, not pure queries; making it one is a rewrite.

## Order

| Step | Changes | Removes |
|---|---|---|
| One conversion | the server's semantic queries | requests parked while spans move |
| Lints by body | the server's lint cache, `jailint`'s entry by body | lints of the whole program per edit, `settle`, `rebase.rs` |
| Requests never wait | the server | parked requests |
| Parses by item | `jaic-syntax` (`Syntax`), the server's document parse | the parse wait |
| Dependencies by declaration | `jaic` (sema), the server's cache | whole-program checks after a pasted or replaced declaration |

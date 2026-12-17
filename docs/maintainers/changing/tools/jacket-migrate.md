# Changing jacket migrate

Notes for changing the code behind [jacket migrate](../../../tools/jacket-migrate.md).

## Making a change

Migrations are written from what changed in jaic. Never name a language version in a migration's name or text.

The planner is `jailint::migrate::plan`. It uses `jailint::driver` to compile roots and collect compile errors, with an in-memory overlay (`driver::Options::overlay`) for the edited text. `similar` prints the diffs.

To add a migration:

1. Write the test first, in `crates/jacket/tests/migrate.rs` or the unit tests in `crates/jailint/src/migrate/tests.rs`: old code in, the expected new code out.
2. Add a `Migration` constant to `crates/jailint/src/migrate/rules.rs`. List it in `MIGRATIONS`, which runs in the order the language changed.
   - Use `Detect::Tokens` for a form the current lexer reads but the language rejects.
   - Use `Detect::Error` to answer a diagnostic code. Copy the code from the compiler's output (`error[unknown-identifier]`).
3. Make the detection decide from the code alone, and mark the migration `ambiguous` if it can't. A rename that is only a table entry goes in the table of `renamed-identifiers` or `renamed-arguments`.
4. When no rewrite can be right, return `Answer::Manual` with what to do instead.
5. Add a line to the table above.

## How migrations run

Each migration is named after the feature that changed (`foreign-library-directive`), not a language version. Migrations recognise the old form on their own, so you give no "from" version. Every migration runs, and those that find nothing do nothing.

Migrations come in two kinds:

- **Token migrations** rewrite a form that the current language rejects outright, such as a removed directive.
- **Error migrations** answer a compile error that the current compiler reports on the old form. For example, `renamed-identifiers` rewrites a name that is unknown only where the checker reports `unknown-identifier` for it. A program that declares or imports its own procedure of that name has no error there, so it is left alone.

Neither kind can touch code that already means something today. A migration whose old form could also be valid current code with a different meaning is marked ambiguous. It runs only when you name it with `--only`, and `--list` says so.

`jacket migrate` plans all edits in memory:

1. Find the files a migration could change: those with a token migration's old form, and those whose text holds something an error migration answers (`table_find`, `Swap`, an `allocator =` argument). Compile the programs that include them and record the errors. Other files are not compiled, so a run that finds nothing to migrate compiles nothing.
2. Run the migrations and apply the edits that don't overlap.
3. Compile again over the edited text, without writing anything. Only the programs that include an edited file are compiled again.
4. Repeat steps 2 and 3 until nothing changes, for at most 8 passes.
5. Compare the final errors with the original errors, matched by file, code and message.

If a pass adds an error that the original didn't have, the plan tries each migration of that pass alone. A migration that adds an error is wrong for this code. The command leaves its rewrites out, prints its errors, and exits 1. The other migrations are still planned, and `--apply` writes them. Errors that no migration covers are left alone and counted in a note. The count covers the files that were compiled.

Files that are not UTF-8 text are not read or edited. A `note:` lists each one.

When a migration finds the old form but can't tell what it should become, it reports a `note:` with what to do by hand instead of guessing.

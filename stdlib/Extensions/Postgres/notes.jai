// The notes of the structs in db/schema.jai. `generate` writes them, and the ORM and `diff` read
// them with `Reflect`.

#scope_module

// `@PgTable("public.users")`, or `@PgTable("users")` for one in the `public` schema.
Pg_Table :: struct {
    name: string; @Positional @Required
} @Note("PgTable")

// `@PgBelongsTo("author", "User", columns("author_id"), references("id"))`: the row of `target`
// whose `references` this row's `columns` hold.
Pg_Belongs_To :: struct {
    name: string; @Positional @Required
    target: string; @Positional @Required
    columns: [] string; @Required @Example("author_id")
    references: [] string; @Required @Example("id")
} @Note("PgBelongsTo") @Repeatable

// `@PgHasMany("posts", "Post", columns("author_id"), references("id"))`: the rows of `target`
// whose `columns` hold this row's `references`.
Pg_Has_Many :: struct {
    name: string; @Positional @Required
    target: string; @Positional @Required
    columns: [] string; @Required @Example("author_id")
    references: [] string; @Required @Example("id")
} @Note("PgHasMany") @Repeatable

Pg_Primary_Key :: struct {} @Note("PgPrimaryKey")
Pg_Default :: struct {} @Note("PgDefault")
Pg_Generated :: struct {} @Note("PgGenerated")
Pg_Json :: struct {} @Note("PgJson")

has_note :: (notes: [] string, $N: Type) -> bool {
    return Reflect.read_note(notes, N,, temp).found;
}

// What is wrong with the `N` note of `notes`, which is written `@written`, or "".
note_problem :: (notes: [] string, $N: Type, written: string) -> string {
    reading := Reflect.read_note(notes, N,, temp);

    if !reading.problems.count return "";

    return tprint("`@%`: %", written, reading.problems[0].message);
}

// What is wrong with a column's notes, or "".
column_note_problem :: (notes: [] string) -> string {
    problem := note_problem(notes, Pg_Primary_Key, "PgPrimaryKey");
    if !problem problem = note_problem(notes, Pg_Default, "PgDefault");
    if !problem problem = note_problem(notes, Pg_Generated, "PgGenerated");
    if !problem problem = note_problem(notes, Pg_Json, "PgJson");

    return problem;
}

// The whole-document calls and the common verbs: from_csv, to_csv, free, copy, error_text.
#scope_file
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Csv";

User :: struct {
    name: string;
    age: int;
}

#scope_export

a_document_round_trips :: () {
    users, error := from_csv(User, "name,age\nada,36\nbob,41\n", .{ header = true });

    require(error.kind == .NONE);
    require(users.count == 2);
    expect_equal(users[1].name, "bob");
    expect_equal(users[1].age, 41);

    text, write_error := to_csv(users, .{ line_ending = .LF });

    require(write_error.kind == .NONE);
    expect_equal(text, "name,age\nada,36\nbob,41\n");
    free(text);
    free(*users, Csv_Decoded);
    expect_equal(users.count, 0);
} @test

a_bad_row_gives_no_rows_and_a_readable_error :: () {
    users, error := from_csv(User, "ada,36\nbob,x\n");

    expect(error.kind == .TYPE);
    expect_equal(users.count, 0);
    expect(error_text(error).count > 0);
} @test

free_overloads_resolve_to_the_csv_ones :: () {
    reader := csv_reader(cast([] u8) "a,b\n");
    fields, present, error := next(*reader);

    require(present && error.kind == .NONE);
    owned := copy(fields);

    free(*reader);
    expect_equal(owned.fields[1], "b");
    free(*owned);
    expect_equal(owned.fields.count, 0);

    typed := csv_reader(User, cast([] u8) "ada,36\n");
    user, typed_present, _ := next(*typed);

    require(typed_present);
    free(*user, Csv_Decoded);
    free(*typed);
    expect_equal(user.name.count, 0);
} @test

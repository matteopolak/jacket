// Streams: open modes, reading and writing in pieces, seeking, cutting, syncing, and the failures each reports.
#import "Basic";
F :: #import "Extensions/File";

check :: (failure: F.Fs_Failure, location := #caller_location) {
    assert(!F.failed(failure), "%: %", location.line_number, F.describe(failure));
}

content_of :: (path: string) -> string {
    text, failure := F.read_text(path);

    check(failure);

    return text;
}

main :: () {
    folder, made := F.make_temp_dir("jai-file-streams-");

    check(made);
    defer F.remove_temp_dir(*folder);

    path := F.join(folder.path, "s.bin");

    // REPLACE creates and empties; reading back sees what was written, in pieces of any size.
    stream, failure := F.open(path, .REPLACE);

    check(failure);
    check(F.write(*stream, "hel"));
    check(F.write_string(*stream, "lo "));
    check(F.write(*stream, u8.[119, 111, 114, 108, 100]));
    assert(F.position(*stream) == 11);
    check(F.close(*stream));
    assert(!F.is_open(stream));
    check(F.close(*stream)); // closing twice is harmless
    assert(content_of(path) == "hello world");

    stream, failure = F.open(path, .REPLACE);
    check(failure);
    assert(F.size(*stream) == 0);
    check(F.close(*stream));

    // READ: pieces, the end of the file, and exact reads.
    check(F.write_text(path, "0123456789"));
    stream, failure = F.open(path);
    check(failure);

    piece: [4] u8;
    got, problem := F.read(*stream, piece);

    check(problem);
    assert(got == 4 && piece[0] == #char "0" && piece[3] == #char "3");

    check(F.read_exact(*stream, piece));
    assert(piece[0] == #char "4");

    big: [10] u8;

    assert(F.read_exact(*stream, big).error == .SHORT);
    got, problem = F.read(*stream, big);
    assert(got == 0 && !F.failed(problem)); // at the end

    // Seeking from each place; a position past the end is allowed.
    position, seek_failure := F.seek(*stream, 2, .START);

    check(seek_failure);
    assert(position == 2);
    position, seek_failure = F.seek(*stream, 3, .CURRENT);
    assert(position == 5);
    position, seek_failure = F.seek(*stream, -1, .END);
    assert(position == 9);
    got, problem = F.read(*stream, piece);
    assert(got == 1 && piece[0] == #char "9");

    // read_at reads elsewhere and puts the position back.
    F.seek(*stream, 1, .START);
    got, problem = F.read_at(*stream, piece, 6);
    assert(got == 4 && piece[0] == #char "6");
    assert(F.position(*stream) == 1);
    check(F.close(*stream));

    // A read-only stream refuses writes, a write-only one refuses reads, a closed one refuses both.
    stream, failure = F.open(path);
    check(failure);
    assert(F.write_string(*stream, "x").error == .INVALID);
    assert(F.truncate(*stream, 1).error == .INVALID);
    check(F.close(*stream));

    stream, failure = F.open(path, .REPLACE);
    check(failure);
    _, problem = F.read(*stream, piece);
    assert(problem.error == .INVALID);
    check(F.close(*stream));

    _, problem = F.read(*stream, piece);
    assert(problem.error == .INVALID);
    assert(F.flush(*stream).error == .INVALID);
    assert(F.sync(*stream).error == .INVALID);

    // APPEND writes at the end whatever the position, and creates the file.
    appended := F.join(folder.path, "appended.txt");

    stream, failure = F.open(appended, .APPEND);
    check(failure);
    check(F.write_string(*stream, "one"));
    check(F.close(*stream));
    stream, failure = F.open(appended, .APPEND);
    check(failure);
    F.seek(*stream, 0, .START);
    check(F.write_string(*stream, "two"));
    check(F.close(*stream));
    assert(content_of(appended) == "onetwo");

    // CREATE_NEW refuses what exists.
    _, failure = F.open(appended, .CREATE_NEW);
    assert(failure.error == .EXISTS);
    stream, failure = F.open(F.join(folder.path, "fresh.txt"), .CREATE_NEW);
    check(failure);
    check(F.close(*stream));

    // READ_WRITE keeps the content and mixes reads and writes on one stream.
    check(F.write_text(path, "abcdef"));
    stream, failure = F.open(path, .READ_WRITE);
    check(failure);
    got, problem = F.read(*stream, piece);
    assert(got == 4);
    check(F.write_string(*stream, "XY"));
    F.seek(*stream, 0, .START);
    got, problem = F.read(*stream, big);
    assert(got == 6 && big[4] == #char "X" && big[5] == #char "Y");
    check(F.close(*stream));
    assert(content_of(path) == "abcdXY");

    // Failures say why.
    _, failure = F.open(F.join(folder.path, "nothing/at/all"));
    assert(failure.error == .NOT_FOUND && failure.path.count > 0);
    _, failure = F.open("");
    assert(failure.error == .INVALID);
    _, failure = F.read_all(folder.path);
    assert(failure.error == .IS_A_DIRECTORY || failure.error == .OTHER);

    // Lines: both endings, an unterminated last line, and the end.
    check(F.write_text(path, "a\r\nbb\nlast"));
    stream, failure = F.open(path);
    check(failure);

    line, more := F.read_line(*stream);

    assert(more && line == "a");
    line, more = F.read_line(*stream);
    assert(more && line == "bb");
    line, more = F.read_line(*stream);
    assert(more && line == "last");
    line, more = F.read_line(*stream);
    assert(!more);
    check(F.close(*stream));

    print("ok\n");
}

//= stdout
//| ok

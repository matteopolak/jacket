// Text_Buffer watchers hear every change, including undo, redo and replacing the whole text.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Text_Buffer";

Log :: struct {
    changes: [..][3] int;
}

record :: (data: *void, offset: int, removed: int, inserted: int) {
    array_add(*(cast(*Log) data).changes, .[offset, removed, inserted]);
}

watchers_hear_every_change :: () {
    buffer: Text_Buffer;

    defer free_buffer(*buffer);

    log: Log;
    other: Log;

    watch_changes(*buffer, *log, record);
    watch_changes(*buffer, *other, record);

    set_text(*buffer, "hello world");
    expect(log.changes.count == 1 && log.changes[0][0] == 0 && log.changes[0][1] == 0 && log.changes[0][2] == 11);

    replace(*buffer, 6, 5, "there");
    expect(log.changes.count == 3);
    expect(log.changes[1][0] == 6 && log.changes[1][1] == 5 && log.changes[1][2] == 0);
    expect(log.changes[2][0] == 6 && log.changes[2][1] == 0 && log.changes[2][2] == 5);

    undo(*buffer);
    expect(log.changes.count == 5);
    expect_equal(buffer_to_string(*buffer, temp), "hello world");

    redo(*buffer);
    expect(log.changes.count == 7);
    expect_equal(buffer_to_string(*buffer, temp), "hello there");

    set_text(*buffer, "x");
    expect(log.changes[7][0] == 0 && log.changes[7][1] == 11 && log.changes[7][2] == 1);
    expect(other.changes.count == log.changes.count);

    stop_watching(*buffer, *other);
    insert(*buffer, 1, "y");
    expect(log.changes.count == 9 && other.changes.count == 8);

    // Positions follow the edits the way a caret does.
    expect(moved_offset(10, 4, 0, 3) == 13);
    expect(moved_offset(10, 4, 2, 0) == 8);
    expect(moved_offset(5, 4, 3, 0) == 4);
    expect(moved_offset(4, 4, 0, 3) == 4);
    expect(moved_offset(2, 4, 3, 0) == 2);

    array_free(log.changes);
    array_free(other.changes);
} @test

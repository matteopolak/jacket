#import "Basic";
#import "Extensions/Jai_Format";
#load "../../test-support/counting-allocator.jai";

// Replacing `ignore` through apply_setting releases the globs it replaces.
main :: () {
    tally: Tally;

    {
        push_allocator(tally_proc, *tally);

        config, failure_ok := parse_config("[format]\nignore = ['a', 'b']\n");
        ok := failure_ok.kind == .NONE;
        error := error_text(failure_ok);

        assert(ok, error);
        assert(config.ignore.count == 2);

        failure_set_ok := apply_setting(*config, "ignore=[\"c\"]");
        set_ok := failure_set_ok.kind == .NONE;
        set_error := error_text(failure_set_ok);

        assert(set_ok, set_error);
        assert(config.ignore.count == 1 && config.ignore[0] == "c");

        for config.ignore free(it);

        array_free(config.ignore);
    }

    assert(tally.outstanding == 0, tprint("% allocations were not released", tally.outstanding));
    print("ok\n");
}

//= exit 0

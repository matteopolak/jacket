// Ours: what a `with=` handler writes with `json_write_raw` is the same value in `to_json_value` as
// in the output of `to_json`, whatever its kind.
//
//     jaic stdlib/Extensions/Json/tests/raw-values.jai -interp

#import "Basic";
#import "Extensions/Json";
CT :: #import "Extensions/Testing";

raw: string;

Holder :: struct {
    v: int; @Json(with="written")

    written_encode :: (w: *Json_Writer, value: *int) {
        json_write_raw(w, raw);
    }

    written_decode :: (r: *Json_Reader, out: *int) -> bool {
        return json_skip_value(r);
    }
}

main :: () {
    for string.["[1,2]", "{\"a\": [true, null], \"b\": {}}", "12.50", "-0", "false", "null", "\"a\\nb\"", " 7 "] {
        raw = it;

        parsed, error := from_json(Json_Value, to_json(Holder.{}));

        assert(error.kind == .NONE, "% %", it, error.message);

        tree := to_json_value(Holder.{});

        assert(to_json(tree) == to_json(parsed), "%: %", it, to_json(tree));
        free_json(*tree);
        free_json(*parsed);
    }

    // Text that is not one value has no place in a tree: the member is null, and nothing is kept.
    for string.["", "[1,", "1,\"w\":2", "{\"a\": \"b\"} x"] {
        raw = it;

        tally: CT.Tally;
        kind: Json_Kind;

        {
            push_allocator(CT.tally_proc, *tally);

            logger := context.logger;

            context.logger = (message: string, data: *void, info: Log_Info) {};
            tree := to_json_value(Holder.{});

            context.logger = logger;

            kind = get(*tree, "v").kind;
            free_json(*tree);
        }

        assert(kind == .NULL, "%: %", it, kind);
        assert(tally.outstanding == 0, "%: % blocks left", it, tally.outstanding);
    }

    print("ok\n");
}

//= exit 0

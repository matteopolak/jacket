#import "Basic";
CT :: #import "Extensions/Testing";
Leak_Time :: #import "Extensions/Time";

time_zone_allocation_balance :: () {
    tally: CT.Tally;

    {
        push_allocator(CT.tally_proc, *tally);
        zone, error := Leak_Time.time_zone_from_posix("EST5EDT,M3.2.0,M11.1.0");

        assert(error.kind == .NONE);
        other := Leak_Time.time_zone_retain(zone);

        Leak_Time.time_zone_free(*zone);
        Leak_Time.time_zone_free(*other);

        for text: string.["", "EST5EDT,", "EST26"] {
            _, e := Leak_Time.time_zone_from_posix(text);
            assert(e.kind != .NONE);
        }
    }

    assert(tally.outstanding == 0 && tally.allocations > 0);
} @Test

Leak_Json :: #import "Extensions/Json";

Leak_Record :: struct {
    day: Leak_Time.Date; @Json(with="time_json")
    time_json_encode :: Leak_Time.time_json_encode;
    time_json_decode :: Leak_Time.time_json_decode;
}

time_json_allocation_balance :: () {
    tally: CT.Tally;

    {
        push_allocator(CT.tally_proc, *tally);

        for text: string.["{\"day\":\"2024-02-29\"}", "{\"day\":\"2024-02-30\"}", "{\"day\":\"2024-02-\\u00329\"}", "{\"day\":\"2024-02-29\",\"extra\":["] {
            v, e := Leak_Json.from_json(Leak_Record, text);
            if e.kind == .NONE {
                s := Leak_Json.to_json(v);
                free(s);
                Leak_Json.free_json(*v);
            }
        }
    }

    assert(tally.outstanding == 0);
} @Test

#import "Basic";
using S :: #import "Soa";

Point :: struct {
    x: s32;
    y: float64;
    label: string;
    MARKER :: 17;
}

With_Overlay :: struct {
    first: s32;
    #overlay(first) alias: s32;
    tail: u16;
}

change_first :: (array: *S.Soa(Point, 4)) {
    for *array {
        it.x = 88;
        return;
    }
}

main :: () {
    points: S.Soa(Point, 4);

    #assert type_of(points.x) == [4] s32;
    #assert type_of(points.y) == [4] float64;
    #assert type_of(points.label) == [4] string;

    for i: 0..3 {
        points.x[i] = cast(s32) i;
        points.y[i] = cast(float64) i + 0.5;
        points.label[i] = "point";
    }

    assert(points.x[2] == 2 && points.y[2] == 2.5 && points.label[2] == "point");
    count: s64;

    for points {
        assert(it.x == it_index && it.y == cast(float64) it_index + 0.5);
        count += 1;
    }

    assert(count == 4);

    for *points {
        it.x += 10;
        if it_index == 1 continue;
        it.y += 1;
        if it_index == 2 break;
    }

    assert(points.x[0] == 10 && points.y[0] == 1.5);
    assert(points.x[1] == 11 && points.y[1] == 1.5);
    assert(points.x[2] == 12 && points.y[2] == 3.5);
    assert(points.x[3] == 3 && points.y[3] == 3.5);
    change_first(*points);
    assert(points.x[0] == 88);
    assert(points.x[1] == 11 && points.x[2] == 12 && points.x[3] == 3);
    overlay: S.Soa(With_Overlay, 2);

    assert(type_info(type_of(overlay)).members.count == 2);
    overlay.first[0] = 31;
    overlay.tail[0] = 17;

    for overlay if it_index == 0 assert(it.alias == 31 && it.tail == 17);

    empty: S.Soa(Point, 0);
    for empty assert(false, "zero-extent Soa must not iterate");

    print("ok\n");
}

// Cites: [@farzher/clipman, src/modules/my_lru_cache.jai:2]
//= stdout
//| ok

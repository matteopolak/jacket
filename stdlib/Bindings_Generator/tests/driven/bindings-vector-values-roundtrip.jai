#import "Basic";

#load "vector_values_declarations.jai";

main :: () {
    a, b: Vec;

    Vec.Constructor(*a, 1, 2, 3);
    Vec.Constructor(*b, 10, 20, 30);

    assert(add(a, b).f[2] == 33, "a vector goes in and comes out by value");
    assert(Vec.plus(*a, b).f[0] == 11, "a method takes and returns one");
    assert(scale(a).f[1] == 4, "a default argument stays");
    assert(scale(a, 3).f[1] == 6);
    assert(Vec.sum(*a) == 6);
    assert(Vec.splat(5).f[2] == 5, "a static method returns one");

    doubled := twice(a.lanes);

    assert(doubled[0] == 2 && doubled[2] == 6, "a bare vector is an array of its lanes");

    box := box_around(a, 1);

    assert(box.id == 7 && box.low.f[0] == 0 && box.high.f[2] == 4, "a record holding vectors comes out whole");
    assert(volume(box) == 8);

    offset(*a, b);
    assert(a.f[0] == 11, "a reference is still a pointer");

    storage := s32.[1, 2, 3];
    values := storage.data;
    all: seq.Span(s32);
    all.data = values;
    all.size = 3;
    some := seq.head(all, 2);

    assert(some.size == 2 && some.data == values, "a template instance comes back by value");

    readonly: seq.Span(s32);
    readonly.data = values;
    readonly.size = 3;
    assert(seq.total(readonly) == 6, "and goes in by value");

    counted: Counted;

    Counted.Constructor(*counted, 5);
    assert(counted.value == 5, "a constructor the header forces inline runs");
    Counted.Destructor(*counted);
    assert(counted.value == -1, "and so does its destructor");

    reader: Reader;

    Reader.Constructor(*reader);
    assert(reader.kind == 5, "a record with a virtual method that cannot be written is still written");

    listener: Listener;

    Listener.Constructor(*listener);
    assert(Listener.weigh(*listener, b) == 60, "a virtual method is called through its wrapper");
    assert(Listener.ask(*listener, b) == 60);
    print("ok\n");
}

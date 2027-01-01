// Ours: part of the program `build.jai` builds and reads the notes of.
Pair :: struct(T: Type) @serialize {
    first: T;
    second: T;
}

Style :: struct @serialize {
    filled: bool;
    label: string;
}

Shape :: struct @serialize {
    name: string;
    kind: Shape_Kind;
    style: Style;
    corners: [3] Point;
    sizes: [..] int;
}

Draft :: struct {
    ignored: int;
}

show_shapes :: () {
    shape: Shape;
    shape.name = "roof";
    shape.kind = .SQUARE;
    shape.style = .{ true, "red" };
    shape.corners = .[.{ 0, 0 }, .{ 2, 0 }, .{ 1, 1 }];
    array_add(*shape.sizes, 4);
    array_add(*shape.sizes, area(shape.kind, 4));

    numbers := Pair(int).{ 1, 2 };
    points: Pair(Point);
    points.second = .{ 5, 6 };

    builder: String_Builder;

    serialize(*builder, shape);
    append(*builder, "\n");
    serialize(*builder, numbers);
    append(*builder, "\n");
    serialize(*builder, points);
    write_string(builder_to_string(*builder));
    write_string("\n");
}

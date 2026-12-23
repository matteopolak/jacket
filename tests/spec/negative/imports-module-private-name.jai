// A `#scope_module` name reached as `Module.name` still resolves, with a warning.
Shapes :: #import,string #string END
#scope_module
sides :: () -> int { return 4; }
LIMIT :: 3;
Hidden :: struct { x: int; }
counter := 5;
END;

main :: () {
    value: Shapes.Hidden;
    total := Shapes.sides() + Shapes.LIMIT + Shapes.counter + value.x;
}

// test.warning_contains: "`sides` is private to the module"

// Conformance for docs/spec/basics/scopes.md.
#import "Basic";
using SP :: #import "Scope_Pack";
using Mth :: #import "Math";

// A name the program declares wins over the same name an import exports; the import stays
// reachable through its namespace.
PI :: 3;

sqrt :: (x: float) -> float {
    return -1;
}

Vector2 :: struct {
    tag: int;
}

// Global scope: declarations are not stack variables, and their order does not matter.
counter := 0;

bump_counter :: () -> *int {
    counter += 1;
    return *counter;
}

uses_later :: () -> int {
    return LATER_CONSTANT + later_procedure();
}

later_procedure :: () -> int {
    return 2;
}

LATER_CONSTANT :: EARLIER_CONSTANT * 2;
EARLIER_CONSTANT :: 20;

// A name defined later may be used by an earlier constant.
SIZE_OF_TABLE :: TABLE_ROWS * 2;
TABLE_ROWS :: 4;
table: [SIZE_OF_TABLE] int;

Color :: enum {
    RED;
    GREEN;
}

// Overloads: declarations with one name in one scope merge into an overload set.
describe :: (x: int) -> string {
    return "int";
}

describe :: (x: string) -> string {
    return "string";
}

// Data scopes: unordered; a procedure later in the scope is callable from earlier.
Data :: struct {
    first: int = second_value();
    second_value :: () -> int {
        return 9;
    }
    SUM :: #run 3 + 4;
}

// Imperative and declarative scopes.
PRE_RUN :: 5;
AFTER_RUN :: #run PRE_RUN * 2;

main :: () {
    // Scopes: names declared in an explicit scope stay in it; an unnamed scope is just braces.
    value := 1;

    {
        inner := 2;
        value += inner;
    }

    {}
    assert(value == 3 && !#exists(inner), "names declared in a block do not reach the enclosing scope");

    // Global scope: not a stack variable, so its address is stable.
    a := bump_counter();
    b := bump_counter();

    assert(a == b && a.* == 2, "globals have one address");
    assert(uses_later() == 42 && SIZE_OF_TABLE == 8 && table.count == 8, "global declarations in any order");

    // File scope and module scope, through a module of two files.
    assert(SP.exported_answer == 42 && exported_answer == 42, "exported by default, qualified and through using");
    assert(SP.first_total() == 100 + 101 + 3, "each file sees its own file-scope names");
    assert(SP.second_file_value() == 30, "the second file's own file-scope name");
    assert(second_reads_module_value() == 101, "module scope is shared by the files of the module");
    assert(SP.module_only_value == 100 && !#exists(module_only_value), "module scope names need qualification from outside");
    assert(!#exists(file_only_value), "file scope names are not visible from outside");

    // Identifier lookup: the nearest scope wins; a nested declaration shadows the outer one.
    shadowed := 1;

    {
        shadowed := 2;
        assert(shadowed == 2, "the nearer scope wins");
    }

    assert(shadowed == 1, "the outer name is unchanged");
    counter := 100;

    assert(counter == 100, "a local shadows a global");

    // A name is looked up in the parent scope when it is not in the current one.
    outer := 7;

    {
        {
            assert(outer == 7, "lookup moves outward through scopes");
        }
    }

    // A unary dot names an enum value when context fixes the enum type.
    color: Color = .GREEN;

    assert(color == .GREEN && color == Color.GREEN, "a unary dot with a known enum type");

    // The program's own names win over an import's.
    own: Vector2;

    assert(PI == 3 && Mth.PI > 3.0 && sqrt(4) == -1 && Mth.sqrt(4.0) == 2.0, "own declaration wins over an import");
    assert(type_of(own.tag) == int, "an own type wins over an imported type");

    // Overloads.
    assert(describe(1) == "int" && describe("s") == "string", "overloads in one scope");

    // Imperative scopes: statements take effect in order.
    n := 1;
    n += 1;

    double :: (x: int) -> int {
        return x * 2;
    }

    assert(double(n) == 4, "a procedure defined before its use");
    assert(triple(n) == 6, "a procedure of the scope may also be called before its declaration");

    triple :: (x: int) -> int {
        return x * 3;
    }

    FIRST :: 3;
    SECOND :: FIRST + 1;

    #if SECOND == 4 {
        known := true;
    } else {
        known := false;
    }

    assert(known, "an #if sees constants declared before it");
    assert(AFTER_RUN == 10, "a #run sees constants declared before it");

    // Declarative scopes: a procedure may be declared after the statements that call it.
    assert(later_procedure() == 2, "declarative order is free");

    // Data scopes.
    d: Data;

    assert(d.first == 9 && Data.SUM == 7, "a procedure and a #run in a data scope");

    print("ok\n");
}

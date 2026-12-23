// Conformance for docs/spec/compile-time/static-if.md.
#import "Basic";

// Conditions: comparisons joined with `||`, `else #if` chains, a bare compile-time parameter.
#if OS == .WINDOWS || OS == .LINUX || OS == .MACOS || OS == .WASM {
    KNOWN_OS :: true;
} else {
    KNOWN_OS :: false;
}

#if OS == .WINDOWS {
    PLATFORM :: "windows";
} else #if OS == .LINUX {
    PLATFORM :: "linux";
} else #if OS == .MACOS {
    PLATFORM :: "macos";
} else {
    PLATFORM :: "other";
}

describe :: ($flag: bool) -> string {
    #if flag return "on";
    else return "off";
}

on_float :: ($w: float) -> string {
    #if w return "nonzero";
    else return "zero";
}

element :: ($children := #code,null) -> int #expand {
    #if children {
        #insert children;
        return 1;
    } else {
        return 0;
    }
}

// Scope: a static if has no scope of its own, so its declarations land in the enclosing scope.
#if true {
    FROM_STATIC_IF :: 11;

    from_static_if_proc :: () -> int {
        return FROM_STATIC_IF + 1;
    }
}

// Declarations: between struct members, and as a field.
With_Field :: struct {
    first: int;
    #if true {
        added: int = 5;
    }
    #if false {
        removed: int;
    }
    last: int;
}

// A static if may insert an overload into a data scope.
With_Overload :: struct {
    pick :: (a: int) -> int {
        return 1;
    }

    #if true {
        pick :: (a: float) -> int {
            return 2;
        }
    }
}

// A symbol referenced inside a static if is looked up outward through the enclosing scopes.
OUTER_LIMIT :: 5;

// Evaluation: per instantiation of a polymorphic procedure and of a polymorphic struct.
size_name :: (x: $T) -> string {
    #if size_of(T) == 1 {
        return "byte";
    } else #if size_of(T) == 8 {
        return "word";
    } else {
        return "other";
    }
}

Box :: struct(T: Type) {
    value: T;
    #if T == string {
        is_text: bool = true;
    }
}

// Errors and restrictions: an excluded branch must parse but need not type-check.
excluded :: () -> int {
    #if false {
        return this_name_does_not_exist(1, 2);
    }

    #if 1 == 2 {
        x: Type_That_Is_Missing;
        x.nothing = missing_procedure();
    }

    #if false {
        #asm { not_an_instruction rax, rbx, 9; }
    }

    return 3;
}

main :: () {
    // Syntax and conditions.
    assert(KNOWN_OS, "an #if with || chooses a branch");
    #if OS == .MACOS assert(PLATFORM == "macos", "else #if chain, macos");
    #if OS == .LINUX assert(PLATFORM == "linux", "else #if chain, linux");
    #if OS == .WINDOWS assert(PLATFORM == "windows", "else #if chain, windows");
    assert(describe(true) == "on" && describe(false) == "off", "a bare compile-time parameter as the condition");
    assert(on_float(1.0) == "nonzero" && on_float(0.5) == "nonzero" && on_float(0.0) == "zero", "a float constant is true when nonzero");
    assert(element() == 0 && element(#code {}) == 1, "Code is true unless it is the empty #code,null");

    // Scope.
    assert(FROM_STATIC_IF == 11 && from_static_if_proc() == 12, "declarations move to the enclosing scope");

    count := 0;

    #if true {
        local_from_block := 4;
        count += local_from_block;
    }

    assert(local_from_block == 4 && count == 4, "locals of a static if block are visible after it");

    // Declarations.
    w: With_Field;

    assert(w.added == 5 && !#exists(w.removed) && size_of(With_Field) == 24, "a static if inside a struct adds a field in place");
    assert(type_info(With_Field).members[1].name == "added", "at its lexical position");

    assert(With_Overload.pick(1) == 1 && With_Overload.pick(1.0) == 2, "an overload inserted into a data scope");

    #if true {
        assert(OUTER_LIMIT == 5 && count == 4, "names are found outward from inside a static if");
    }

    // Evaluation: once per instantiation.
    assert(size_name(cast(u8) 1) == "byte" && size_name(1) == "word" && size_name(cast(s16) 1) == "other", "static if per procedure instantiation");
    bs: Box(string);
    bi: Box(int);

    assert(bs.is_text && size_of(Box(string)) == 24 && size_of(Box(int)) == 8, "static if per struct instantiation");

    // Restrictions.
    assert(excluded() == 3, "excluded code need not type-check, nor assemble");

    print("ok\n");
}

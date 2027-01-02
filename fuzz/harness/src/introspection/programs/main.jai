// A program that writes every construct the contract names, for the coverage check.

#import "Basic";
#import "Compiler";
Shapes :: #import "Shapes" (SIDES = 5);
#load "other.jai";

libc :: #system_library "libc";
labs :: (x: s64) -> s64 #foreign libc "llabs";
abs_value :: (x: s64) -> s64 #foreign libc;

#add_context depth: int = 2;

Color :: enum u16 #specified { RED :: 1; GREEN :: 2; }
Bits :: enum_flags u8 { A; B; }
Whole :: enum u8 #complete { ONE; TWO; }

Base :: struct { id := 4; name: string; }
Tagged :: union tag: enum u8 { INT; FLOAT; } { .INT,, i: int; .FLOAT,, f: float; }
Aligned :: struct #type_info_none #align 16 {
    #as using base: Base;
    wide: [4] u8 #align 8; @wide
    #place base;
    raw: [4] u8;
    #overlay(wide) first: u8;
}
Poly :: struct (T: Type, N: int) #modify { return N > 0; } { LIMIT :: N; items: [N] T; }
Filtered :: struct { using,only(id) base: Base; }
Renamed :: struct { using,except(name) base: Base; }
Mapped :: struct { using,map(renamer) base: Base; }
Sized :: struct (N: int) { filled: int; }

renamer :: (names: [] string) #compile_time {}

scale :: ($$factor: int, x: int) -> int { return x * factor; }
doubled :: #bake_arguments scale(factor = 2);
sum :: (a: $T, b: T) -> T { return a + b; }
sum_int :: #bake_constants sum(T = int);
shown :: (x: Formatter) {}

Meters :: #type,distinct int;
Feet :: #type,isa int;
Callback :: #type (int) -> int;
Same :: #type int;
interface_of :: (x: $T/interface Base) {}
restricted :: (x: $T/Base) {}

#scope_file
hidden := 1;
#scope_module
shared := 2;
#scope_export

counters: [3] int = ---;
#assert(size_of(int) == 8, "int is %", size_of(int));
#run { x := 1; assert(x == 1); }
computed :: #run square(3);
square :: (x: int) -> int { return x * x; }

inlined :: (x: int) -> int #no_abc #no_aoc { return x; }
old :: () #deprecated "use another" {}
exported :: (x: int) -> int #c_call #program_export "exported_name" { return x; }
main_thing :: () #runtime_support {}
must_use :: () -> int #must { return 1; }
hint :: () #no_context #symmetric {}
cpp :: (x: int) #cpp_method #cpp_return_type_is_non_pod {}

each :: (numbers: [] int, body: Code, loc := #caller_location, code := #caller_code) #expand {
    for `it, `it_index: numbers {
        #insert (break=break it, continue=continue it) body;
    }
}

fill :: (x: *$T) #modify { return true; } #expand { x.* += 1; }

name_of :: () -> string { return #procedure_name(); }

uses_code :: ($code: Code) #expand { #insert,scope(code) code; }

queries :: () {
    a := size_of(Base);
    b := type_of(a);
    c := type_info(Base);
    d := initializer_of(Base);
    e := is_constant(a);
    f := code_of(square);
    g := #exists(square);
    h := #location();
    i := #location(a);
    j := #filepath;
    k := #file;
    l := #line;
    m := #bytes .[cast(u8) 1, 2];
    n := #this;
    o := #compile_time;
    p := #code,typed a + 1;
    q := #code,null;
    r := #string END
text
END
    s := 0x1F + 0b11 + -3 + ifx a > 0 then ~a else 0;
    s2 := !e;
    t := #char "x";
    u := #procedure_of_call square(1);
    v := Poly(int, 3).{ items = .[1, 2, 3] };
    w := #run,stallable square(2);
    x := cast,truncate(u8) a;
    y := cast,force(float) a;
    z := a.(u8);
}

control :: () {
    numbers: [4] int;
    view: [] int = numbers;
    for * numbers { it.* = 1; }
    for < view { if it == 0 remove it; }
    for *= true numbers {}
    for <= true numbers {}
    for_here := 0;
    for :each_other numbers { for_here += it; }
    each(view, { for_here += it; if it > 2 break; continue; });
    for x: 0..numbers.count - 1 { if x == 1 continue x; break x; }
    value := 0;
    if #complete Color.RED == {
        case .RED; value = 1; #through;
        case .GREEN; value = 2;
    }
    #if OS == .LINUX { value += 1; } else { value -= 1; }
    #if OS == { case .LINUX; value += 2; case; value += 3; }
    defer value = 0;
    while outer := value < 10 { value += 1; if value > 3 break outer; }
    new_context := context;
    new_context.depth = 3;
    push_context new_context { print("%\n", context.depth); }
    push_context,defer_pop new_context;
    print("%\n", value,, depth = 4);
    inline square(2);
    no_inline square(2);
    a, b := 1, 2.5;
    c := 0; d := 0;
    c, d = d, c;
    e, f := results();
    {
        base: Base;
        using base;
        id = 5;
    }
    bytes: [2] u8 = .[1, 2];
    #asm { pause; }
    #no_abc { bytes[0] = 1; }
    #no_aoc { value += 1; }
    inserted := 0;
    #insert "inserted = 1;";
    #insert,scope() "inserted = 2;";
    #insert -> string { return "inserted = 3;"; }
    uses_code(#code { inserted = 4; });
    fill(*value);
    first := Shapes.make();
    fill_all(*value, ..int.[1, 2]);
}

results :: () -> (count: int, name: string) { return 1, "one"; }
fill_all :: (x: *int, rest: ..int) {}
keep :: (rest: .. Any) {}
default_of :: (x := 5, loc := #caller_location) {}
scopes :: () #expand {
    `defer_target := 0;
    `defer defer_target = 0;
    a :: #scope_current;
    b :: #scope_caller;
}
Placeholder_Use :: () { x: int = ---; }
#placeholder LATER;
LATER :: 3;
poked :: 1;

main :: () {
    control();
    queries();
    scopes();
}

// Top-level directives are not items of a message, so they are also quoted here.
quoted :: () {
    a := #code {
        #scope_file;
        #import "Basic";
        Other :: #import,dir "modules/Shapes"(SIDES = 2)(TRACE = true);
        #load "other.jai";
        #module_parameters (N := 2) (M := 3) { K :: 1; }
        #placeholder THING;
        #add_context other: int;
        libm :: #library,link_always "libm";
        #scope_export;
        #foo;
    };
    b := #code {
        x := 0;
        #assert(x == 0, "x is %", x);
        if x == { case 0; #through; case; }
        push_context,defer_pop context;
        `return,macro_constant 1, b = 2;
        return b = 1, a = 2;
        #poke_name Basic name;
        y := x >>,logical 2;
        y >>=,logical 1;
        #through;
        using,only(id) base;
        using,except(name) base;
        using,map(renamer) base;
        sized: Sized(2);
        using,no_parameters sized;
    };
    filtered :: (using,only(id) base: Base) {};
    c := #code {
        #run,stallable { };
        s := #scope_ident(quoted);
        p := #scope_parent(s);
        m := #scope_make(p);
        #scope_bind(m)(x, y);
        n := #procedure_name(quoted);
        e := #exists(x, s);
        #insert,internal,scope(m) x;
        #insert (remove=remove it, break=break) body;
        v := .[1, 2] #align 16;
        t: #type (x: int) -> int #c_call;
        u: $T/interface Base;
        d: #context_type;
        w := #wildcard;
        f := #location(x);
        q, r := results() #align 16;
        q2, r2 := results(); @both
    };
}

named_returns :: () -> a: int, b: int { return b = 1, a = 2; }
quick :: (x: int) => x + 1;
pointers :: () {
    x: int;
    p := *x;
    n: *int = null;
    big: u64 = 0xffff_ffff_ffff_ffff;
}

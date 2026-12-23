// Spec conformance: docs/spec/types/enums.md
#import "Basic";
#import "String";

Shade :: enum {
    DARK;
    MID :: 10;
    LIGHT;
    BRIGHT;
}

Tiny :: enum u8 {
    P;
    Q;
    R;
}

Medium :: enum s16 {
    P;
}

Invader_Action :: enum u8 {
    FALLING_IN :: 0;
    POST_SPLINING :: 2;
}

Hexed :: enum u32 {
    LOW :: 0x10;
    HIGH :: 0x2000;
    AFTER_HIGH;
    SAME_AS_LOW :: LOW;
    AFTER_ALIAS;
}

Counted :: enum {
    A;
    B;
    C;
    NUM_VALUES;
}

Perm :: enum_flags u32 {
    READ;
    WRITE;
    EXEC;
}

Shading_Flag :: enum_flags s32 {
    Emissive :: 1;
    Ambient :: 2;
    Direct :: 4;
    Diffuse :: 8;
    Specular :: 16;
    All :: Emissive | Ambient | Direct | Diffuse | Specular;
}

Mixed_Flags :: enum_flags u16 {
    A :: 0x1;
    B;
    C :: 0x10;
    D;
}

Exact :: enum u16 #specified {
    ONE :: 1;
    TWO :: 2;
}

Whole :: enum #complete {
    YES;
    NO;
}

Generated :: enum {
    #insert "GEN_A; GEN_B;";
    LAST;
}

// A static if inside an enum body adds members.
Conditional :: enum {
    BASE;
    #if true {
        EXTRA;
    }
}

Sc :: enum s32 {
    FIRST;
    LAST;
    IPV6 :: LAST + cast(Sc) 50;
}

Rank :: enum {
    FIRST;
    SECOND;
    THIRD;
}

Ticket :: struct(order: Rank = .FIRST) {
    seats: int;
}

Cursor :: enum {
    ARROW;
    IBEAM;
    WAIT;
}

Access :: enum_flags {
    READ;
    WRITE;
}

// Bare member names: where the context fixes the enum type, the dot can be left off.
// Only the parameter names this enum: bare members find it all the same.
Grant :: enum_flags {
    GIVE;
    TAKE;
}

grant :: (g: Grant) -> int {
    return cast(int) g;
}

// So do those of a member's anonymous enum, in the struct's own procedures.
Valve :: struct {
    position: enum {
        SHUT;
        AJAR;
    };

    union {
        fault: enum {
            NONE;
            STUCK;
        };
        fault_bits: int;
    }

    #if true {
        rate: enum {
            SLOW;
            FAST;
        };
    }

    describe :: () -> int {
        now := AJAR;
        worst := STUCK;
        pace := FAST;

        return cast(int) now * 100 + cast(int) worst * 10 + cast(int) pace;
    }
}

// The values of a variable's anonymous enum enter the variable's scope.
global_state: enum {
    ASLEEP;
    AWAKE;
};

set_cursor :: (c: Cursor, a: Access = READ) -> int {
    return cast(int) c * 10 + cast(int) a;
}

Holder :: struct {
    kind: enum {
        SMALL;
        LARGE;
    };
    bias: int;
}

Other :: enum {
    ZERO;
    ONE;
}

rank_name :: (r: Rank) -> string {
    if r == {
        case .FIRST; return "first";
        case .SECOND; return "second";
        case; return "other";
    }
}

Starts_Late :: enum {
    FIRST :: 3;
    SECOND;
}

Step :: enum {
    FIRST;
    SECOND;
    THIRD;
}

main :: () {
    // An integer constant converts to an enum, and adding one gives a value of the enum.
    from_constant: Step = 1;
    moved := from_constant + 1;

    assert(from_constant == .SECOND && moved == .THIRD);
    assert(cast(bool) from_constant && !cast(bool) Step.FIRST);

    // As a condition, an enum value is true when it is not zero.
    assert(!!Step.SECOND && !Step.FIRST);

    // An enum with no initial value is zero, even when no member is.
    unset: Starts_Late;

    assert(cast(int) unset == 0);

    // Members count up from zero, and the first member is the default.
    assert(cast(int) Shade.DARK == 0);
    assert(cast(int) Tiny.Q == 1 && cast(int) Tiny.R == 2);
    default_shade: Shade;

    assert(default_shade == .DARK);
    default_rank: Rank;

    assert(default_rank == Rank.FIRST);

    // An explicit value sets the member and numbering continues after it.
    assert(cast(int) Shade.MID == 10);
    assert(cast(int) Shade.LIGHT == 11 && cast(int) Shade.BRIGHT == 12);
    assert(cast(int) Invader_Action.POST_SPLINING == 2);

    // Underlying type: the default is eight bytes; an explicit type sets the size.
    assert(size_of(Shade) == 8);
    assert(size_of(Tiny) == 1 && size_of(Medium) == 2 && size_of(Perm) == 4);

    // Member values: hexadecimal, references to earlier members, and a final count member.
    assert(cast(u32) Hexed.LOW == 0x10 && cast(u32) Hexed.HIGH == 0x2000);
    assert(cast(u32) Hexed.AFTER_HIGH == 0x2001);
    assert(Hexed.SAME_AS_LOW == Hexed.LOW);
    assert(cast(u32) Hexed.AFTER_ALIAS == 0x11);
    assert(cast(int) Counted.NUM_VALUES == 3);

    // A member prints by name; a value without a name prints with an out-of-range marker.
    assert(tprint("%", Shade.MID) == "MID");
    assert(tprint("%", cast(int) Shade.MID) == "10");
    marker := tprint("%", cast(Shade) 99);

    assert(contains(marker, "out of range") && contains(marker, "99"));

    // Flag enums: automatic values double, members combine with `|`, and testing yields a boolean.
    assert(cast(u32) Perm.READ == 1 && cast(u32) Perm.WRITE == 2 && cast(u32) Perm.EXEC == 4);
    assert(cast(u16) Mixed_Flags.B == 2 && cast(u16) Mixed_Flags.D == 0x20);
    assert(cast(s32) Shading_Flag.All == 31);
    fl := Perm.READ | Perm.WRITE;

    assert(cast(u32) fl == 3);
    hit := false;
    if fl & .WRITE hit = true;

    assert(hit);
    miss := false;
    if fl & .EXEC miss = true;

    assert(!miss);
    assert(tprint("%", Perm.READ | Perm.EXEC) == "READ | EXEC");

    // Zero converts implicitly to a flags type; other integers need a cast.
    none: Perm = 0;

    assert(cast(u32) none == 0);
    assert(cast(u32) cast(Perm) 5 == 5);

    // Anonymous enums: the members are in the struct's scope.
    h: Holder;
    h.kind = .LARGE;
    assert(h.kind == .LARGE && h.kind != .SMALL);

    assert(grant(GIVE | TAKE) == 3, "bare flags for a parameter nothing else names");
    assert(Valve.describe() == 111, "a member's anonymous enum values by name");

    local_state: enum {
        IDLE;
        BUSY;
    };

    local_state = BUSY;
    global_state = AWAKE;
    copied := BUSY;

    assert(copied == local_state && local_state != IDLE, "anonymous enum values by name");
    assert(global_state == AWAKE && type_of(ASLEEP) == type_of(global_state));

    // Bare member names work in declarations, arguments, defaults, comparisons, case labels
    // and array literals, including flag enums.
    cursor: Cursor = ARROW;

    assert(cursor == .ARROW);
    assert(set_cursor(IBEAM, READ | WRITE) == 13);
    assert(set_cursor(WAIT) == 21);
    cursors := Cursor.[ARROW, IBEAM];

    assert(cursors[1] == .IBEAM);
    bare_hit := false;

    if cursor == {
        case ARROW; bare_hit = true;
        case; bare_hit = false;
    }

    assert(bare_hit && cursor != WAIT);

    // A bare name is a member only when nothing in scope has that name.
    ARROW := Cursor.WAIT;

    assert(ARROW == .WAIT && cursor == .ARROW);

    // Member access: the leading dot, or the qualified name, with the type known from context.
    r := Rank.SECOND;

    assert(.SECOND == r && !(.FIRST == r));
    assert(r == Rank.SECOND);
    assert(rank_name(.FIRST) == "first" && rank_name(.THIRD) == "other");

    // An enum value indexes an array when written fully qualified.
    table: [3] int = .[10, 20, 30];

    assert(table[cast(int) Rank.THIRD] == 30);

    // A named enum is strict; cast to its integer type to convert.
    as_int: int = cast(int) Rank.THIRD;

    assert(as_int == 2);
    from_int := cast(Rank) 1;

    assert(from_int == .SECOND);

    // Iteration over values and names.
    info := type_info(Shade);

    assert(info.names.count == 4 && info.values.count == 4);
    assert(info.names[1] == "MID" && info.values[1] == 10);
    assert(info.names[3] == "BRIGHT" && info.values[3] == 12);
    count := 0;
    for info.names count += 1;

    assert(count == 4);
    assert(enum_highest_value(Shade) == 12);

    // enum_type_flags: FLAGS 0x1, COMPLETE 0x2, SPECIFIED 0x4.
    assert(cast(u16) type_info(Shade).enum_type_flags == 0);
    assert(cast(u16) type_info(Perm).enum_type_flags == 0x1);
    assert(cast(u16) type_info(Whole).enum_type_flags == 0x2);
    assert(cast(u16) type_info(Exact).enum_type_flags == 0x4);

    // Members generated by #insert in the body.
    assert(cast(int) Generated.GEN_A == 0 && cast(int) Generated.GEN_B == 1);
    assert(cast(int) Generated.LAST == 2);

    // A polymorphic struct's enum parameter types `.MEMBER` arguments and defaults.
    t: Ticket(.THIRD);

    assert(t.order == .THIRD);
    d: Ticket();

    assert(d.order == .FIRST);

    // A static if in the body adds its members.
    assert(cast(int) Conditional.EXTRA == 1);

    // A member's value may name the enum itself.
    assert(cast(s32) Sc.IPV6 == 51);

    // A value outside the declared members can be held.
    stray := cast(Rank) 42;

    assert(cast(int) stray == 42 && stray != .FIRST);
}

// not yet: the page says assigning the integer 10 to a named enum is a type mismatch and that
// adding an integer to an enum value is an error without autocast. jaic accepts an integer
// literal wherever an enum is expected (`r: Rank = 10;`, `Rank.FIRST + 1`), and existing code
// compares and combines enum values with literals (`kind == #char "+"`, `turn ^ 1`).
//
//     r: Rank = 10;
//     n := Rank.FIRST + 1;

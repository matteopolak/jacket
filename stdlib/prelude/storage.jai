// The layout of a `string`: a byte count and a pointer to the bytes.
// Sources: [@petengine/petengine, source/common/arena.jai:195]
Newstring :: struct {
    count: s64;
    data: *u8;
}

// The layout of any `[] T` with the element type erased, for code that handles array views of
// every type through one pointer cast.
//
// ```jai
// numbers := int.[3, 1, 4];
// view: [] int = numbers;
// raw := cast(*Array_View_64) *view;
// assert(raw.count == 3);
// assert(raw.data == cast(*u8) numbers.data);
// ```
// Sources: [@jblow-stream-2020-12-04-compiler-attacc-bacc-end-3, 1:36:09], [@rluba/jai-postgres, module.jai:223], [@tsoding/markut, jai/modules/jaison/typed.jai:533]
Array_View_64 :: struct {
    count: s64;
    data: *u8;
}

// The layout of any `[..] T` with the element type erased. `allocated` is the capacity in elements
// and `allocator` is where `data` came from. Basic's `array_reserve` grows one through this view.
// Sources: [@jblow-stream-2020-12-04-compiler-attacc-bacc-end-3, 1:36:00], [@rluba/jai-postgres, module.jai:439], [@tsoding/markut, jai/modules/jaison/typed.jai:479]
Resizable_Array :: struct {
    count: s64;
    data: *void;
    allocated: s64;

    allocator: Allocator;
}

// The layout of an `Any`: the value's type and a pointer to it.
// Sources: [@sjorsdonkers/toml-jai, src/deserialize.jai:110], [@n00bmind/json.jai, modules/unotest.jai:166], [@n00bmind/unotest, unotest.jai:185]
Any_Struct :: struct {
    type: *Type_Info;
    value_pointer: *void;
}

// A procedure pointer and the state to call it with, both untyped.
// Sources: [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 1:00:30], [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 2:00:57], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:08:31]
Procedure_With_Data :: struct {
    proc: *void;
    data: *void;
}

// How a `for` loop calls a `for_expansion` macro: `for *` sets `.POINTER` and `for <` sets
// `.REVERSE`. The macro reads them from its `flags` parameter.
// Sources: [@mimhufford/adventofcode, 2015/13.jai:34], [@rluba/uniform, sparse.jai:34], [@sogocze/jai_parser, tests/hang.jai:9]
For_Flags :: enum_flags u8 {
    POINTER :: 0x1;
    REVERSE :: 0x2;
}

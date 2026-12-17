// Module parameters whose types are polymorphic patterns: a type variable that an earlier parameter
// declares, a procedure default, and an interface that is a polymorphic struct. A type that is not
// an instance meets that interface by giving the struct's parameters as its own constants.
#import "Basic";

Defaults :: #import "Repeated_Poly_Param";
Doubled :: #import "Repeated_Poly_Param"(s64, double_key);

double_key :: (s: string) -> s64 {
    return s.count * 2;
}

Plain :: #import "Poly_Interface_Param";
Custom :: #import "Poly_Interface_Param"(Backend = Wide);

Wide :: struct {
    Item :: s32;
    Size :: s64;

    measure :: (item: s32) -> s64 {
        return item + 1;
    }
}

main :: () {
    assert(Defaults.key_of("abc") == 3);
    assert(type_of(Defaults.key_of("abc")) == u32);
    assert(Doubled.key_of("abc") == 6);
    assert(type_of(Doubled.key_of("abc")) == s64);

    assert(Plain.item_bytes() == 1);
    assert(Plain.measured(7) == 0);
    assert(Custom.item_bytes() == 4);
    assert(Custom.measured(7) == 8);
}
// Cites: [@jblow-stream-2023-11-01-nightpiler, 1:25:19], [@jblow-stream-2019-01-29-libraries-discussion, 1:48:45]

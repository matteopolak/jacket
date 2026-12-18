// How the derive helpers name a type in a diagnostic. They run at compile time inside Args, Json
// and Toml, where only a rejected field reaches them, so this loads them and names each kind.
#import "Basic";
#import "String";

#load "../../../internal/derive-notes/notes.jai";

Point :: struct {
    x: s64;
}

Shade :: enum {
    DARK;
    LIGHT;
}

label :: ($T: Type) {
    print("%\n", type_label(type_info(T)));
}

main :: () {
    label(s32);
    label(float64);
    label(bool);
    label(string);
    label(*s64);
    label(() -> ());
    label(Point);
    label(Shade);
    label([..] s64);
    label(Any);
    label(Type);
}

//= stdout
//| an integer
//| a float
//| a bool
//| a string
//| a pointer
//| a procedure
//| the struct `Point`
//| the enum `Shade`
//| an array
//| `Any`
//| that type

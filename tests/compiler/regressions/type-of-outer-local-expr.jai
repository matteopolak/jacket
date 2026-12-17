#import "Basic";
#import "Reflection";

Color :: enum {
    RED;
    GREEN;
}

main :: () {
    assert(enum_value_to_name(Color.GREEN) == "GREEN");
    info := type_info(Color);
    #assert type_of(info.*) == Type_Info_Enum;
    print("ok\n");
}
// Cites: [@data-types-variables-2026-11-20-learning-jai-programming-episode-3, 0:19:32], [@jblow-2018-05-27-compiler-refactoring-removing-bad-thing-about, 0:05:30]

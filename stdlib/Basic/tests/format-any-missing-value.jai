// test: should_fail("cannot format an Any without payload storage")
#import "Basic";

main :: () {
    value := Any.{ type = type_info(s64), value_pointer = null };
    assert(value.type != null && value.value_pointer == null);
    print("%", value);
    print("unreachable\n");
}

//= stdout
//= stderr

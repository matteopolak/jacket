#import "Basic";
#load "generated-objc.jai";

original_object :: () -> *void #foreign native;
original_set_value :: (object: *void, value: s32) #foreign native;
original_dispose :: (object: *void) #foreign native;
original_initializations :: () -> s32 #foreign native;

main :: () {
    object := original_object();

    assert(object != null);
    defer original_dispose(object);
    assert(adjust(object, 32) == 42);
    original_set_value(object, 17);
    assert(adjust(object, 25) == 42);
    assert(class_adjust(32) == 42);
    assert(halve(object, 5) == 2.5);
    two := pair(object, 40);

    assert(two.first == 40 && two.second == 41);
    three := triple(object, 40);

    assert(three.first == 40 && three.second == 41 && three.third == 42);
    assert(original_initializations() == 1);
    print("ok\n");
}

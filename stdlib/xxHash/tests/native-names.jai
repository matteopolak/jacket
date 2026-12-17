// native_XXH64 is the library's XXH64 under its Extensions-free name. The check is of the
// declaration, so it needs no xxHash library on the machine.
#import "Basic";
#import "xxHash";

#assert type_of(native_XXH64) == type_of(XXH64);

main :: () {
    print("ok\n");
}

// Ours: the native platform layer and its host calls
//= stdout
//| ok
//= stderr

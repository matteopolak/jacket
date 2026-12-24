// Ours: scan2 reads every value an integer target can hold, and no other.
#import "Basic";
#import "String";

main :: () {
    large: u64;

    assert(scan2("18446744073709551615", "%d", *large) && large == 0xffff_ffff_ffff_ffff);
    assert(!scan2("18446744073709551616", "%", *large));
    assert(!scan2("-1", "%d", *large) && large == 0xffff_ffff_ffff_ffff);

    wide: s128;

    assert(scan2("-170141183460469231731687303715884105728", "%", *wide) && tprint("%", wide) == "-170141183460469231731687303715884105728");
    unsigned: u128;

    assert(scan2("340282366920938463463374607431768211455", "%i", *unsigned) && tprint("%", unsigned) == "340282366920938463463374607431768211455");

    small: s8;

    assert(scan2("-128", "%d", *small) && small == -128);
    assert(!scan2("128", "%d", *small) && small == -128);
    print("ok\n");
}

//= stdout
//| ok

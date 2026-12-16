#import "Basic";
E :: #import,dir "../modules/Export_Pack";

main :: () {
    print("%\n", E.private_in_root);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "has no exported member `private_in_root`"

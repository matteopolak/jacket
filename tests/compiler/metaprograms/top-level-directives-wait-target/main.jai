#import "Basic";
Math :: #import "Math";

#assert LATE_VALUE == 7;
#poke_name Math late_poked;
#run late_run();

independent :: () -> int {
    return 1;
}

main :: () {
    print("%\n", Math.late_poked(2));
}
// Cites: [@onelivesleft/jai-cookbook, compiling/generate_code_for_tags.jai:59], [@jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved, 1:09:30]

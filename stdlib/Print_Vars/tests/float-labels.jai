// Ours: a float written in the call is labelled with that number, not with a padded form of it.
#import "Print_Vars";

main :: () {
    print_vars(1.5);
    print_vars(0.1);
    print_vars(100.0);
}

//= stdout
//| 1.5 = 1.5 (float32)
//| 0.1 = 0.1 (float32)
//| 100.0 = 100 (float32)

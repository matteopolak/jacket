// The value of an enum's member can read the enum. Its description and its `loose` form have
// every member afterwards, also those that were not known yet.
#import "Basic";

Described :: enum {
    ONE;
    TWO :: #run type_info(Described).names.count + 5;
    THREE;
}

Loose :: enum {
    ONE;
    TWO :: #run cast(int) (cast(Loose.loose) 0) + 5;
    THREE;
}

main :: () {
    print("% % %\n", Described.TWO, Described.THREE, type_info(Described).names.count);

    loose: Loose.loose = .THREE;

    print("% % %\n", Loose.THREE, loose, type_info(Loose.loose).names.count);
}

// Ours: jaic's native output
//= stdout
//| TWO THREE 3
//| THREE THREE 3

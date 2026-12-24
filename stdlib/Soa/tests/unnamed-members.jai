// Ours: the members of an unnamed struct or union are stored like any others, the first of those that share bytes
#import "Basic";
#import "Soa";

Item :: struct {
    x: int;
    struct {
        width, height: int;
        struct {
            depth: int;
        }
    }
    union {
        whole: int;
        real: float;
    }
    z: int;
}

main :: () {
    items: Soa(Item, 2);

    for *items {
        it.x = it_index;
        it.width = 10 + it_index;
        it.height = 20 + it_index;
        it.depth = 30 + it_index;
        it.whole = 40 + it_index;
        it.z = 50 + it_index;
    }

    print("% % % % % %\n", items.x, items.width, items.height, items.depth, items.whole, items.z);
    for items print("% % %\n", it.height, it.depth, it.whole);
}

//= stdout
//| [0, 1] [10, 11] [20, 21] [30, 31] [40, 41] [50, 51]
//| 20 30 40
//| 21 31 41

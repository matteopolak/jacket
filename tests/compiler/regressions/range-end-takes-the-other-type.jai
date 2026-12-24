// An end of a `for` range without a type of its own takes the type of the other end, whichever
// side it is on.
#import "Basic";

SMALL :: cast(u8) 3;

main :: () {
    for cast(u16) 3..5 {
        print("%\n", type_of(it));
        break;
    }

    for 3..cast(u16) 5 {
        print("%\n", type_of(it));
        break;
    }

    narrow: u8 = 250;
    count := 0;

    // The last value the type holds does not wrap the loop around.
    for narrow..255 count += 1;

    print("% %\n", count, type_of(narrow));

    for SMALL..5 print("% % %\n", it, type_of(it), it_index);

    signed: s32 = -2;
    for signed..-1 print("% %\n", it, type_of(it));

    for 3..5 {
        print("%\n", type_of(it));
        break;
    }
}

// test.stdout: "u16\nu16\n6 u8\n3 u8 0\n4 u8 1\n5 u8 2\n-2 s32\n-1 s32\ns64\n"
// Ours: what jaic gives an end of a range that has no type

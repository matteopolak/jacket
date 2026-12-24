// Ours: `break` leaves a Bucket_Array loop from any bucket, in every loop direction
#import "Basic";
#import "Bucket_Array";

main :: () {
    values: Bucket_Array(int, 2);
    pointers: Bucket_Array(int, 2, true);

    for 1..6 {
        bucket_array_add(*values, it);
        bucket_array_add(*pointers, it);
    }

    for values {
        print("% ", it);
        if it == 1 break;
    }

    for < values {
        print("% ", it);
        if it == 6 break;
    }

    for *value, index: values {
        if value.* < 3 continue;
        print("%:% ", value.*, index);
        break;
    }

    for pointers {
        print("% ", it.*);
        if it.* == 2 break;
    }

    for < pointers {
        print("% ", it.*);
        if it.* == 5 break;
    }

    // A loop around it keeps running, and can be left by name.
    for outer: 1..3 {
        for values {
            if outer == 2 break outer;
            if it == 3 break;
            print("% ", it);
        }
    }

    for values {
        remove it;
        break;
    }

    print("% left\n", values.count);
    bucket_array_reset(*values);
    bucket_array_reset(*pointers);
}

//= stdout
//| 1 6 3:2 1 2 6 5 1 2 5 left

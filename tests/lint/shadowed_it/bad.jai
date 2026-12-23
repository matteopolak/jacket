#import "Basic";

main :: () {
    rows := int.[1, 2];
    for rows {
        for 0..it print("%", it);
        print(" row %\n", it);
    }

    // The range's counter has a name, so `it_index` was meant for the row.
    for row: rows {
        for column: 0..3 print("% % %", row, column, it_index);
    }
}

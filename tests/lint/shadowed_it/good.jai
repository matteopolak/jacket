#import "Basic";

main :: () {
    rows := int.[1, 2];
    // The inner iterator has a name.
    for rows {
        for cell: 0..it print("%", cell);
        print(" row %\n", it);
    }

    // The outer `it` is copied before the inner loop.
    for rows {
        row := it;
        for 0..row print("%", it);
        print(" row %\n", row);
    }

    // The outer `it` is not needed after the inner loop.
    for rows {
        print("row %:", it);
        for 0..it print(" %", it);
        print("\n");
    }

    // A collection's own index is often what is wanted.
    for row: rows {
        for value: rows print("% % %", row, value, it_index);
    }

    // Only one loop has an index to mean.
    for column: 0..3 print("% %", column, it_index);

    // These indexes differ from the counter, so they are of use themselves.
    for row: rows {
        for column: 1..3 print("% % %", row, column, it_index);
        for < column: 0..3 print("% % %", row, column, it_index);
    }

    // The outer index has a name of its own.
    for row, y: rows {
        for column: 0..3 print("% % %", y, column, it_index);
    }
}

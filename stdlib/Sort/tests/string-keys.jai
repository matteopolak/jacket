// The key form of `quick_sort` orders by a string key, keeping equal keys in their order.
// Ours: found by review of the module.
#import "Basic";
#import "Sort";
#import "Extensions/Testing";

Person :: struct {
    name: string;
    order: int;
}

sorts_by_a_string_key :: () {
    people := Person.[.{ "bo", 0 }, .{ "al", 1 }, .{ "bob", 2 }, .{ "al", 3 }, .{ "", 4 }];

    quick_sort(people, (person: Person) -> string {
        return person.name;
    });

    expect_equal(people[0].order, 4);
    expect_equal(people[1].order, 1);
    expect_equal(people[2].order, 3);
    expect_equal(people[3].order, 0);
    expect_equal(people[4].order, 2);
}

// `array_find` compares with the `==` declared beside `Parcel`, without `#poke_name`.
B :: #import "Basic";

Parcel :: struct {
    value: int;
}

operator == :: (a: Parcel, b: Parcel) -> bool {
    return a.value % 10 == b.value % 10;
}

main :: () {
    items := Parcel.[.{ 12 }];
    found, index := B.array_find(items, Parcel.{ 2 });
    B.assert(found && index == 0);
}

//= exit 0

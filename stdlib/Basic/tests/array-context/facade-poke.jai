// Poking `==` into a facade module does not change which `==` the generic it re-exports finds: the one beside
// `Parcel`.
M :: #import "Facade";

Parcel :: struct {
    value: int;
}

operator == :: (a: Parcel, b: Parcel) -> bool {
    return a.value % 10 == b.value % 10;
}

#poke_name M operator==;

check :: () -> bool {
    return M.equal(Parcel.{ 12 }, Parcel.{ 2 });
}

#assert check();
main :: () {}

//= exit 0

// Ours: a case of another type never matched and said nothing.
X :: 2;

main :: () {
    #if X == {
        case "two"; case;
    }
}

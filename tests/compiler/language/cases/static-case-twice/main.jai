// Ours: the second of two equal cases was dropped in silence.
X :: 2;

main :: () {
    #if X == {
        case 2; case 2;
    }
}

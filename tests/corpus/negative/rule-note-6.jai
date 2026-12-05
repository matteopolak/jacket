// `#must` on one of several results makes discarding the call's results an error.
pick :: () -> int, ok: bool #must {
    return 1, true;
}

main :: () {
    pick();
}

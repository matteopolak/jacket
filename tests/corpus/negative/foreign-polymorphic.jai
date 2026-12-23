// A foreign symbol has one signature.
identity :: (x: $T) -> T #foreign;

main :: () {
    identity(1);
}

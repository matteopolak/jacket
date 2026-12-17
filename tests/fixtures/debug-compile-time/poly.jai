twice :: (value: $T) -> T {
    doubled := value + value;
    return doubled;
}

A :: #run twice(21);
B :: #run twice(1.5);
C :: #run twice(cast(u8) 100);

main :: () {}

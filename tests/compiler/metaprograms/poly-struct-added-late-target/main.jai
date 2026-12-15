#import "Basic";

push :: (stack: *Stack, value: $T) {
    if stack.count < stack.N {
        stack.items[stack.count] = value;
        stack.count += 1;
    }
}

get :: (b: *Box) -> int {
    return b.value;
}

for_expansion :: (stack: Stack, body: Code, flags: For_Flags) #expand {
    for i : 0..stack.count - 1 {
        `it := stack.items[i];
        `it_index := i;
        #insert body;
    }
}

main :: () {
    boxed: Box(int);
    boxed.value = 3;
    print("%\n", get(*boxed));

    stack: Stack(int, 4);
    push(*stack, 5);
    push(*stack, 1);

    for value : stack print("% ", value);
}

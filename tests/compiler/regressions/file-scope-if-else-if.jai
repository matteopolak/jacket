// At file scope a runtime `if` cannot run, so `else if` after a `#if` continues the static chain,
// as `else #if` does. Only the branch that holds is declared. Inside a procedure `else if` stays a
// runtime `if`.
#import "Basic";

FIRST :: false;
SECOND :: true;

#if FIRST {
    picked :: 1;
} else if SECOND {
    picked :: 2;
} else {
    picked :: 3;
    #assert false "the last branch is never compiled";
}

#if FIRST {
    chained :: "first";
} else if !SECOND {
    chained :: "second";
} else if SECOND && picked == 2 {
    chained :: "third";
}

#if FIRST {
    unused :: 1;
} else if !SECOND {
    unused :: 2;
}

runtime_branch :: (n: int) -> int {
    #if FIRST {
        return -1;
    } else if n > 10 {
        return 10;
    }

    return n;
}

main :: () {
    assert(picked == 2);
    assert(chained == "third");
    assert(!#exists(unused));
    assert(runtime_branch(20) == 10);
    assert(runtime_branch(3) == 3);
}

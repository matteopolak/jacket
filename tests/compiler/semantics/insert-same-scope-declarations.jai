#import "Basic";

identity :: (code: Code) -> Code {
    return code;
}

total: int;

main :: () {
    #insert #run identity(#code {
        first := 7;
        second := 9;
        assert(first == 7 && second == 9);
        total += first + second;
    });
    assert(total == 16);
}
// Cites: [@jblow-stream-2021-03-21-lets-essaying-prepare-expand-more-private, 0:21:30], [@jblow-stream-2020-12-04-compiler-attacc-bacc-end-3, 4:09:11]

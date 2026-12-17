#import "Basic";

identity :: (code: Code) -> Code {
    return code;
}

main :: () {
    #insert #run identity(#code {
        first := 1;
        first := 7;
    });
}
// Cites: [@jblow-stream-2021-03-21-lets-essaying-prepare-expand-more-private, 0:21:30], [@jblow-stream-2020-12-04-compiler-attacc-bacc-end-3, 4:09:11]

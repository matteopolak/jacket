// Ours: a struct literal with no type, passed as `Code` and inserted as an argument, takes the type of the parameter it lands in.
#import "Basic";

Config :: struct {
    a: int;
    b: float;
}

total := 0;

Configure :: (config: Config) {
    total += config.a + cast(int) config.b;
}

Open :: (id: int, config_code: Code, body: Code, cc := #caller_code) #expand {
    Configure(#insert,scope(cc) config_code);
    #insert,scope(cc) body;
}

main :: () {
    Open(1, .{ a = 3, b = 2 }, {
        total += 100;
    });
    assert(total == 105);
    print("ok\n");
}

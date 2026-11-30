#import "Basic";

Command :: struct {
    name: string;
    run: () -> ();
}

// The build program writes this list: every procedure marked @command.
#placeholder COMMANDS;

greet :: () {
    print("hello\n");
} @command

count :: () {
    for 1..3 print("% ", it);
    print("\n");
} @command

main :: () {
    for COMMANDS {
        print("%: ", it.name);
        it.run();
    }
}

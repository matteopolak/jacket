// Ours: part of the program `build.jai` builds and reads the notes of.
shapes :: () {
    show_shapes();
} @command @"help: prints the sample shapes"

greet :: (name: string) {
    print("hello %\n", name);
} @command @"help: greets someone"

// No `@command` note, so no command.
internal :: () {
    print("not a command\n");
}

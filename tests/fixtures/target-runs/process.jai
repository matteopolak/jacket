#import "Basic";
#import "Process";

check :: () -> bool {
    result, output := run_command("sh", "-c", "echo hi; exit 3", capture_and_return_output = true);

    assert(result.exit_code == 3, "code %", result.exit_code);
    assert(output == "hi\n", "output '%'", output);
    print("proc ok %\n", OS);

    return true;
}

#run check();

main :: () {
    check();
}

// Args error and help results: the kind, the message, a suggested name, and the help and version text.
#import "Basic";
#import "String";
Args :: #import "Extensions/Args";

Cli :: struct {
    paths: [..] string; @Arg(positional)
    check: bool; @Arg(short="c")
    jobs: int = 4; @Arg(short="j", range(1, 64))
    name: string;
}

HELP :: Args.Help(Cli).{
    about = "Does things.",
    version = "2.1",
    paths = "Files to read",
    check = "Only check",
    jobs = "Parallel jobs",
    name = "A label",
};

run :: (argv: [] string) {
    _, error, set := Args.try_parse(Cli, HELP, argv);
    print("% -> kind=% message=[%] option=[%] value=[%] suggestion=[%] set_jobs=%\n", argv[1], error.kind, error.message, error.option, error.value, error.suggestion, set.jobs);
}

main :: () {
    Args.set_color_mode(.NEVER);

    run(.["tool", "--chek"]);
    run(.["tool", "--jobs"]);
    run(.["tool", "--jobs=100"]);
    run(.["tool", "--jobs=many"]);
    run(.["tool", "--check=yes"]);
    run(.["tool", "-z"]);

    cli, error, set := Args.try_parse(Cli, HELP, .["tool", "--help"]);

    print("help kind=% text_has_about=% text_has_check=%\n", error.kind, contains(error.text, "Does things."), contains(error.text, "--[no-]check"));
    print("%", error.text);
    assert(error.kind == .HELP && contains(error.text, "Does things."));

    cli, error, set = Args.try_parse(Cli, HELP, .["tool", "--version"]);
    print("version kind=% text=%\n", error.kind, error.text);
    print("version text bytes=%\n", error.text.count);
    assert(error.kind == .VERSION && contains(error.text, "tool 2.1"));
    print("ok\n");
}

//= stdout
//| --chek -> kind=UNKNOWN_OPTION message=[unknown option `--chek`] option=[--chek] value=[chek] suggestion=[--check] set_jobs=false
//| --jobs -> kind=MISSING_VALUE message=[option `--jobs` needs a value] option=[--jobs] value=[] suggestion=[] set_jobs=false
//| --jobs=100 -> kind=OUT_OF_RANGE message=[value `100` for `--jobs` is out of range (1..64)] option=[--jobs] value=[100] suggestion=[] set_jobs=false
//| --jobs=many -> kind=INVALID_VALUE message=[invalid value `many` for `--jobs`: expected an integer] option=[--jobs] value=[many] suggestion=[] set_jobs=false
//| --check=yes -> kind=UNEXPECTED_VALUE message=[option `--check` does not take a value] option=[--check] value=[] suggestion=[] set_jobs=false
//| -z -> kind=UNKNOWN_OPTION message=[unknown option `-z`] option=[-z] value=[z] suggestion=[] set_jobs=false
//| help kind=HELP text_has_about=true text_has_check=true
//| Does things.
//|
//| Usage: tool [OPTIONS] [PATHS]...
//|
//| Arguments:
//|   [PATHS]...         Files to read
//|
//| Options:
//|   -c, --[no-]check   Only check
//|   -j, --jobs <JOBS>  Parallel jobs [default: 4] [range: 1..64]
//|       --name <NAME>  A label
//|   -h, --help         Print help
//|   -V, --version      Print version
//| version kind=VERSION text=tool 2.1
//|
//| version text bytes=9
//| ok

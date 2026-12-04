// Reads the program's command line into a struct: [parse_arguments] makes each field an option and
// returns the filled struct, which options were given and the arguments that were not options.
//
// For new code use `Extensions/Args`, which generates its parser at compile time and reports what was
// wrong with the command line. This module only says whether parsing worked.
//
// | Feature | Command_Line | Extensions/Args |
// | --- | --- | --- |
// | Failure | `success = false`; nothing says why | an `Error` with a kind, a message, the usage and the nearest known name |
// | Option names | the field name | the field name, plus `@short` and `@env` |
// | Value checks | the field type | the field type, `@range` and `@required` |
// | Relations between options | none | `@conflicts` and `@requires` |
// | Subcommands | no | `@subcommand` |
// | Help, version and shell completions | a list of the options | `--help`, `--version`, and completions for several shells |

#scope_file
#load "command-line.jai";

// Builds `headless` with the project's scripts: `jaic build_headless.jai` from this folder writes
// `.build/headless` in the project folder. With `- <path>` the program goes there instead.
#import "Basic";
#import "Compiler";
#import,dir "../../../modules/Script_Build";

#run,host {
    set_build_options_dc(.{ do_output = false });

    args := get_build_options().compile_time_command_line;
    output := ifx args.count > 0 then args[0] else tprint("%/../.build/headless", #filepath);

    if !build_with_scripts(.{ root = tprint("%/headless.jai", #filepath), project = tprint("%/..", #filepath), output = output }) exit(1);
}

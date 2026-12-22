// Builds the showcase with its scripts: `jaic build.jai` from this folder writes `showcase`; run it
// from here too. To edit it, run the editor with `--project` set to this folder (the editor opens
// this project when it is started with no arguments).
#import "Basic";
#import "Compiler";
#import,dir "../../modules/Script_Build";

#run,host {
    set_build_options_dc(.{ do_output = false });
    if !build_with_scripts(.{ root = "main.jai", output = "showcase" }) exit(1);
}

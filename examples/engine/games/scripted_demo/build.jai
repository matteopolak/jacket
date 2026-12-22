// Builds the game with its scripts: `jaic build.jai` from this folder writes `scripted_demo`.
#import "Basic";
#import "Compiler";
#import,dir "../../modules/Script_Build";

#run,host {
    set_build_options_dc(.{ do_output = false });
    if !build_with_scripts(.{ root = "main.jai", output = "scripted_demo" }) exit(1);
}

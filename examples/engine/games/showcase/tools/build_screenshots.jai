// Builds `screenshots` with the project's scripts: `jaic build_screenshots.jai` from this folder
// writes `.build/screenshots` in the project folder, which is run from there.
#import "Basic";
#import "Compiler";
#import,dir "../../../modules/Script_Build";

#run,host {
    set_build_options_dc(.{ do_output = false });
    if !build_with_scripts(.{ root = tprint("%/screenshots.jai", #filepath), project = tprint("%/..", #filepath), output = "../.build/screenshots" }) exit(1);
}

// `Build_Options.text_output_flags` is set with `.OUTPUT_LINK_LINE` and `.OUTPUT_TIMING_INFO`, and a
// `Message_Phase` tells how many items still wait to be type checked.
#import "Basic";
#import "Compiler";

main :: () {
    options: Build_Options;

    assert(options.text_output_flags == (.OUTPUT_LINK_LINE | .OUTPUT_TIMING_INFO));

    options.text_output_flags = .OUTPUT_TIMING_INFO;
    assert(options.text_output_flags != .OUTPUT_LINK_LINE);
    options.text_output_flags = 0;

    phase: Message_Phase;

    assert(phase.num_items_waiting_to_typecheck == 0);
    print("ok\n");
}
// Cites: [@gabrielmfern/forbear, build.jai:468], [@jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved, 1:09:30]

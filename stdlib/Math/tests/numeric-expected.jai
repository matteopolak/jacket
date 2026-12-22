// Numeric results checked against libm and exact arithmetic. The program is written by
// tools/numerics/expected.py, which `jacket test` runs into the output directory before building
// this file, and inserted here.
Env_Output :: #import "Extensions/System";
Env_Output_File :: #import "File";

#insert #run,host Env_Output_File.read_entire_file(Env_Output.output_path("math-conformance/numeric.jai"));

main :: () {
    numeric_expected_values();
}

//= stdout
//| numeric expected values ok

// Run by tools/bindings/recipe_tests.py for each tested version of the `cgltf` recipe.

#import "Basic";
#import "Extensions/Bindings/Cgltf";

main :: () {
    text := #string JSON
{"asset":{"version":"2.0"},"nodes":[{"name":"root","translation":[1,2,3]}]}
JSON;

    options: cgltf_options;
    data: *cgltf_data;

    assert(cgltf_parse(*options, text.data, cast(u64) text.count, *data) == .cgltf_result_success);
    defer cgltf_free(data);

    assert(data.nodes_count == 1);
    assert(to_string(data.nodes[0].name) == "root");
    assert(data.nodes[0].translation[2] == 3);

    print("ok\n");
}

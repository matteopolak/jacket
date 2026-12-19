// Building a game's fonts into it (modules/Script_Build/fonts.jai): the faces a scene's `Text` uses are found as
// the game finds them, the game then uses the built-in bytes before any file, and a font whose license forbids
// embedding stops the build with the font's name and the reason.
#import "Basic";
#import "String";
#import "Extensions/Testing";
#import "Extensions/System";
#import,dir "../modules/Engine";
Packaging :: #import,dir "../modules/Script_Build";

// A project folder whose one scene has a `Text` for each of `texts` (JSON objects).
font_project :: (texts: ..string) -> Files.Temp_Dir {
    folder, failure := Files.make_temp_dir("jacket-font-package-");
    if Files.failed(failure) return .{};

    Files.make_dir(Files.join(folder.path, "assets", "fonts"), parents = true);

    scene: String_Builder;

    append(*scene, "{\"format\": \"jacket-scene\", \"version\": 1, \"entities\": [");

    for texts {
        if it_index append(*scene, ", ");
        print_to_builder(*scene, "{\"id\": %, \"components\": {\"Text\": %}}", it_index + 1, it);
    }

    append(*scene, "]}");

    write_entire_file(Files.join(folder.path, "assets", "main.scene.json"), builder_to_string(*scene,, temp));

    return folder;
}

test_font_file :: () -> string {
    source := environment_variable("JAIC_TEST_FONT_PATH");
    if !source.count source = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf";
    return source;
}

packaging_finds_each_face_a_scene_asks_for_once :: () {
    source_folder, family := test_font_folder();
    if !expect(source_folder.count > 0, "no test font") return;

    project := font_project(tprint("{\"text\": \"Bold\", \"font\": \"%\", \"weight\": 700}", family), "{\"text\": \"Default\"}",
        tprint("{\"text\": \"Again\", \"font\": \"%\", \"weight\": 700}", to_upper_copy(family,, temp)));
    if !project.path.count return;

    defer Files.remove_temp_dir(*project);

    faces, error := Packaging.packaged_fonts(project.path);

    expect_equal(error, "");
    expect_equal(faces.count, 2);
    if faces.count != 2 return;

    expect_equal(faces[0].family, family);
    expect_equal(faces[0].weight, 700);
    expect(Files.is_file(faces[0].file));
    expect_equal(faces[1].family, "");
    expect(Files.is_file(faces[1].file));

    code := Packaging.packaged_fonts_code(faces);

    // The generated code spells the path as a string literal, so a Windows path has its backslashes doubled.
    expect(contains(code, tprint("add_packaged_font(*game.fonts, \"%\", 700, false, 0, \"%\", #run packaged_font_bytes(\"%\"));", Packaging.escaped(family), Packaging.escaped(Files.file_name(faces[0].file)), Packaging.escaped(faces[0].file))));
} @test @needs(.TEST_FONT)

packaging_refuses_a_font_whose_license_forbids_embedding :: () {
    source_folder, family := test_font_folder();
    if !expect(source_folder.count > 0, "no test font") return;

    project := font_project(tprint("{\"text\": \"Hi\", \"font\": \"%\"}", family));
    if !project.path.count return;

    defer Files.remove_temp_dir(*project);

    // The project's own copy comes before the installed font, as it would when the game runs.
    expect(write_restricted_font(test_font_file(), Files.join(project.path, "assets", "fonts", "Restricted.ttf")));

    faces, error, file := Packaging.packaged_fonts(project.path);

    expect_equal(faces.count, 0);
    expect(contains(error, tprint("\"%\"", family)));
    expect(contains(error, "Restricted.ttf"));
    expect(contains(error, "must not be embedded"));
    expect(ends_with(file, "main.scene.json"));
} @test @needs(.TEST_FONT)

packaging_finds_nothing_for_a_project_without_text :: () {
    project := font_project();
    if !project.path.count return;

    defer Files.remove_temp_dir(*project);

    faces, error := Packaging.packaged_fonts(project.path);

    expect_equal(error, "");
    expect_equal(faces.count, 0);
} @test

a_built_in_font_comes_before_the_font_files :: () {
    data, ok := read_entire_file(test_font_file());
    if !expect(ok, "no test font") return;

    defer free(data.data);

    fonts := real_fonts("");

    defer free(*fonts);

    add_packaged_font(*fonts, "Built In", 400, false, 0, "Built.ttf", data);

    font := font_for(*fonts, "built in", 400, false);

    expect(font != .SANS);
    expect_equal(fonts.faces[0].file, "Built.ttf");

    // Asking for the same face again, under another slant, loads nothing new.
    add_packaged_font(*fonts, "Built In", 400, true, 0, "Built.ttf", data);
    loaded := fonts.text.fonts.count;

    expect_equal(font_for(*fonts, "Built In", 400, true), font);
    expect_equal(fonts.text.fonts.count, loaded);

    glyph := Font_Module.get_sdf_glyph(*fonts.text, #char "A", font);

    expect(glyph.visible);
} @test @needs(.TEST_FONT)

#if OS != .WASM {
    #import "Basic";
    #import "File";
    #import "Extensions/System";
    #import "Extensions/Testing";
    #import "Extensions/Font";
    Files :: #import "Extensions/File";

    // The font the tests load: `JAIC_TEST_FONT_PATH`, else DejaVu Sans where the system keeps it.
    test_font_path :: () -> string {
        named := environment_variable("JAIC_TEST_FONT_PATH");
        if named.count return named;

        return "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf";
    }

    is_dejavu_sans :: (path: string) -> bool {
        return Files.file_name(path) == "DejaVuSans.ttf";
    }

    // Ours: a table said to be longer than its file is refused before memory is taken for it.
    a_table_longer_than_the_file_takes_no_memory :: () {
        folder, failure := Files.make_temp_dir("jai-fonts-long-");

        require(!Files.failed(failure));

        defer Files.remove_temp_dir(*folder);

        bytes := u8.[
            0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, // a TrueType font with one table:
            0x6E, 0x61, 0x6D, 0x65, 0, 0, 0, 0, 0, 0, 0, 28, 0xFF, 0xFF, 0xFF, 0xF0, // `name`, four gigabytes
            0, 0, 0, 0, 0, 0, 0, 0,
        ];
        path := Files.join(folder.path, "long.ttf");

        expect(write_entire_file(path, bytes.data, bytes.count));
        context.temporary_storage.high_water_mark = 0;

        _, ok := font_info(path);

        expect(!ok);
        expect(context.temporary_storage.high_water_mark < 1_000_000);
    } @test

    a_weight_names_the_heavier_face_of_a_role :: () {
        expect(weighted(.SANS, .REGULAR) == Font_Id.SANS);
        expect(weighted(.SANS, .SEMIBOLD) == Font_Id.SANS_SEMIBOLD);
        expect(weighted(.MONO, .SEMIBOLD) == Font_Id.MONO_SEMIBOLD);

        text: Text_System;

        defer free(*text);

        // With no heavier face loaded, a heavier style draws in the regular font.
        regular := text_width(*text, "Heading", .{ font = .SANS, size = 16 });
        heavy := text_width(*text, "Heading", .{ font = .SANS_SEMIBOLD, size = 16 });

        expect_equal(heavy, regular);
    } @test

    #if OS == .MACOS {
        system_fonts_load_a_heavier_face :: () {
            text: Text_System;

            defer free(*text);

            expect_equal(load_system_fonts(*text), "");

            regular := text_width(*text, "Heading", .{ font = .SANS, size = 16 });
            heavy := text_width(*text, "Heading", .{ font = .SANS_SEMIBOLD, size = 16 });
            code := text_width(*text, "Heading", .{ font = .MONO, size = 16 });
            heavy_code := text_width(*text, "Heading", .{ font = .MONO_SEMIBOLD, size = 16 });

            expect(heavy > regular);
            expect_equal(code, heavy_code); // a monospace face keeps its advance
        } @test
    }

    loading_a_file_twice_gives_one_handle :: (t: *Test) {
        text: Text_System;

        defer free(*text);

        path := test_font_path();
        first, ok := load_font(*text, path);

        expect(ok);
        count := text.fonts.count;

        second, again := load_font(*text, path);

        expect(again);
        expect(second == first);
        expect_equal(text.fonts.count, count);

        data, read := read_entire_file(path);

        expect(read);

        third, from_bytes := load_font_data(*text, data, "same bytes");

        expect(from_bytes);
        expect(third == first);
        expect_equal(text.fonts.count, count);

        // A single-face file has no second face, and a missing file is not a font.
        _, no_face := load_font(*text, path, 1);
        _, no_file := load_font(*text, "/no/such/font.ttf");

        expect(!no_face);
        expect(!no_file);
        expect_equal(text.fonts.count, count);
    } @test @needs(.TEST_FONT)

    // A font already loaded from a path is found again without reading the file: here the file is gone.
    loading_a_path_again_does_not_read_the_file :: (t: *Test) {
        data, read := read_entire_file(test_font_path());

        expect(read);
        defer free(data.data);

        folder, failure := Files.make_temp_dir("jai-fonts-again-");

        expect(!Files.failed(failure));
        defer Files.remove_temp_dir(*folder);

        path := Files.join(folder.path, "copy.ttf");

        expect(write_entire_file(path, data));

        text: Text_System;

        defer free(*text);

        first, ok := load_font(*text, path);

        expect(ok);
        expect(!Files.failed(Files.remove_tree(path)));

        second, again := load_font(*text, path);

        expect(again);
        expect(second == first);
    } @test @needs(.TEST_FONT)

    a_loaded_font_is_named_by_its_handle_and_can_be_a_default :: (t: *Test) {
        text: Text_System;

        defer free(*text);

        font, ok := load_font(*text, test_font_path());

        expect(ok);

        style := Text_Style.{ font = font, size = 20 };

        // Synthetic fonts are 0.6 of the size wide; a real font is not.
        expect(glyph_advance(*text, #char "i", style) != 12.0);
        expect(glyph_advance(*text, #char "i", style) < glyph_advance(*text, #char "m", style));

        set_default_font(*text, .SANS, font);
        expect_equal(text_width(*text, "im", .{ size = 20 }), text_width(*text, "im", style));
    } @test @needs(.TEST_FONT)

    font_info_reads_the_names_weight_and_permission :: (t: *Test) {
        path := test_font_path();
        info, ok := font_info(path);

        expect(ok);
        defer free(*info);

        expect_equal(info.file, path);
        expect_equal(info.face_index, 0);
        expect(info.face_count >= 1);
        expect(info.family.count > 0);
        expect(info.weight >= 100 && info.weight <= 900);

        if is_dejavu_sans(path) {
            expect_equal(info.family, "DejaVu Sans");
            expect_equal(info.style, "Book");
            expect_equal(info.weight, 400);
            expect(!info.italic);
            expect_equal(info.embedding.level, Embedding_Level.INSTALLABLE);
            expect(!info.embedding.bitmap_only);

            allowed, why := may_package(info.embedding);

            expect(allowed);
            expect_equal(why, "");
        }

        data, read := read_entire_file(path);

        expect(read);
        defer free(data.data);

        from_bytes, parsed := font_info_data(data);

        expect(parsed);
        defer free(*from_bytes);

        expect_equal(from_bytes.family, info.family);
        expect_equal(from_bytes.weight, info.weight);
        expect_equal(from_bytes.file, "");

        _, missing := font_info("/no/such/font.ttf");
        _, garbage := font_info_data("not a font");

        expect(!missing);
        expect(!garbage);
    } @test @needs(.TEST_FONT)

    every_fs_type_value_has_one_decision :: (t: *Test) {
        Case :: struct {
            fs_type: u16;
            level: Embedding_Level;
            bitmap_only: bool;
            no_subsetting: bool;
            allowed: bool;
        }

        cases := Case.[
            .{ 0x0000, .INSTALLABLE, false, false, true },
            .{ 0x0008, .EDITABLE, false, false, true },
            .{ 0x0004, .PREVIEW_AND_PRINT, false, false, false },
            .{ 0x0002, .RESTRICTED, false, false, false },
            .{ 0x000C, .EDITABLE, false, false, true }, // several levels: the least restrictive counts
            .{ 0x0006, .PREVIEW_AND_PRINT, false, false, false },
            .{ 0x0100, .INSTALLABLE, false, true, true }, // whole files may still ship
            .{ 0x0200, .INSTALLABLE, true, false, false },
            .{ 0x0308, .EDITABLE, true, true, false },
            .{ 0x0102, .RESTRICTED, false, true, false }
        ];

        for cases {
            embedding := embedding_from_flags(it.fs_type);
            allowed, why := may_package(embedding);

            expect_equal(embedding.level, it.level);
            expect_equal(embedding.bitmap_only, it.bitmap_only);
            expect_equal(embedding.no_subsetting, it.no_subsetting);
            expect_equal(allowed, it.allowed);
            expect_equal(why.count > 0, !it.allowed);
        }

        unknown := Font_Embedding.{ level = .UNKNOWN };
        allowed, why := may_package(unknown);

        expect(!allowed);
        expect(why.count > 0);
    } @test

    a_scan_lists_families_with_their_faces :: (t: *Test) {
        path := test_font_path();
        data, read := read_entire_file(path);

        expect(read);
        defer free(data.data);

        folder, failure := Files.make_temp_dir("jai-fonts-");

        expect(!Files.failed(failure));
        defer Files.remove_temp_dir(*folder);

        nested := Files.join(folder.path, "nested/deeper");

        expect(!Files.failed(Files.make_dir(Files.join(folder.path, "nested"))));
        expect(!Files.failed(Files.make_dir(nested)));
        expect(write_entire_file(Files.join(folder.path, "regular.TTF"), data));
        expect(write_entire_file(Files.join(folder.path, "notes.txt"), "not a font"));
        expect(write_entire_file(Files.join(folder.path, "broken.ttf"), "not a font"));

        bold_expected := false;

        if is_dejavu_sans(path) {
            bold, found := read_entire_file(Files.join(Files.parent(path), "DejaVuSans-Bold.ttf"));

            if found {
                defer free(bold.data);
                expect(write_entire_file(Files.join(nested, "bold.ttf"), bold));
                bold_expected = true;
            }
        }

        catalog := scan_font_folders(.[folder.path, Files.join(folder.path, "missing")]);

        defer free(*catalog);

        expect_equal(catalog.families.count, 1);

        family := catalog.families[0];
        want, _ := font_info_data(data);

        defer free(*want);
        expect_equal(family.name, want.family);
        expect_equal(family.faces.count, ifx bold_expected then 2 else 1);
        expect_equal(family.faces[0].weight, want.weight);
        expect_equal(Files.file_name(family.faces[0].file), "regular.TTF");

        if bold_expected {
            expect_equal(family.faces[1].weight, 700);
            expect_equal(Files.file_name(family.faces[1].file), "bold.ttf");

            picked, found := pick_face(catalog, "dejavu SANS", 600);

            expect(found);
            expect_equal(picked.weight, 700);

            // The picked face loads into a text system.
            text: Text_System;

            defer free(*text);

            _, loaded := load_font(*text, picked.file, picked.face_index);

            expect(loaded);
        }

        empty := scan_font_folders(.["/no/such/folder"]);

        expect_equal(empty.families.count, 0);
        expect(system_font_folders().count > 0);
    } @test @needs(.TEST_FONT)

    add_test_face :: (family: *Font_Family, weight: int, italic: bool) {
        array_add(*family.faces, .{ file = copy_string("a.ttf"), family = copy_string(family.name), style = copy_string("x"), weight = weight, italic = italic });
    }

    picking_a_face_takes_the_nearest_weight_and_slant :: (t: *Test) {
        catalog: Font_Catalog;

        defer free(*catalog);

        family := Font_Family.{ name = copy_string("Test Sans") };

        add_test_face(*family, 300, false);
        add_test_face(*family, 400, false);
        add_test_face(*family, 700, false);
        add_test_face(*family, 700, true);
        array_add(*catalog.families, family);

        only_upright := Font_Family.{ name = copy_string("Upright") };

        add_test_face(*only_upright, 400, false);
        array_add(*catalog.families, only_upright);

        face, found := pick_face(catalog, "Test Sans");

        expect(found);
        expect_equal(face.weight, 400);

        face, found = pick_face(catalog, "test sans", 600);
        expect(found);
        expect_equal(face.weight, 700);
        expect(!face.italic);

        face, found = pick_face(catalog, "Test Sans", 100);
        expect(found);
        expect_equal(face.weight, 300);

        face, found = pick_face(catalog, "Test Sans", 350); // equally near: the lighter
        expect(found);
        expect_equal(face.weight, 300);

        face, found = pick_face(catalog, "Test Sans", 400, true);
        expect(found);
        expect_equal(face.weight, 700);
        expect(face.italic);

        face, found = pick_face(catalog, "Upright", 700, true); // no italic face: the upright one
        expect(found);
        expect_equal(face.weight, 400);
        expect(!face.italic);

        _, missing := pick_face(catalog, "Nothing");

        expect(!missing);
    } @test

    // Where in the atlas a glyph's texels are.
    sdf_texel :: (pixels: [] u8, width: int, glyph: Sdf_Glyph, fx: float, fy: float) -> int {
        x := cast(int) (lerp(glyph.u0, glyph.u1, fx) * width);
        y := cast(int) (lerp(glyph.v0, glyph.v1, fy) * width);

        return pixels[y * width + x];
    }

    lerp :: (a: float, b: float, t: float) -> float {
        return a + (b - a) * t;
    }

    an_sdf_glyph_is_high_inside_and_low_outside :: (t: *Test) {
        text: Text_System;

        defer free(*text);

        font, ok := load_font(*text, test_font_path());

        expect(ok);

        glyph := get_sdf_glyph(*text, #char "I", font);
        kept := text.sdf_glyphs.count; // by character and by glyph number

        expect(glyph.visible);
        expect(glyph.advance > 0 && glyph.width > 0 && glyph.height > 0);
        expect(glyph.top > 0 && glyph.spread > 0);

        pixels, width, _, version := sdf_atlas_image(*text);

        expect(pixels.count > 0);

        outside := sdf_texel(pixels, width, glyph, 0.02, 0.02);
        inside := sdf_texel(pixels, width, glyph, 0.5, 0.5);

        // 128 is the outline.
        expect(inside > 128);
        expect(outside < 128);

        // Along the middle row the distance rises from the corner to the middle of the stem.
        previous := 0;

        for 0..10 {
            value := sdf_texel(pixels, width, glyph, it / 20.0, 0.5);

            expect(value >= previous);
            previous = value;
        }

        // Asking again reads the cache: the atlas does not change.
        again := get_sdf_glyph(*text, #char "I", font);

        expect_equal(again.u0, glyph.u0);
        expect_equal(text.sdf_glyphs.count, kept);
        _, _, _, after := sdf_atlas_image(*text);

        expect_equal(after, version);

        // The size and the scale do not matter: nothing in the key.
        set_scale(*text, 2);
        expect_equal(get_sdf_glyph(*text, #char "I", font).u0, glyph.u0);
        expect_equal(text.sdf_glyphs.count, kept);

        // A space has an advance and nothing to draw.
        space := get_sdf_glyph(*text, #char " ", font);

        expect(!space.visible);
        expect(space.advance > 0);
    } @test @needs(.TEST_FONT)

    // Twenty points at one scale and ten at twice it are the same pixels, but not the same points.
    metrics_follow_the_scale :: (t: *Test) {
        text: Text_System;

        defer free(*text);

        font, ok := load_font(*text, test_font_path());

        expect(ok);

        whole := font_metrics(*text, font, 20);

        set_scale(*text, 2);

        half := font_metrics(*text, font, 10);

        expect_equal(half.line_height, whole.line_height / 2);
    } @test @needs(.TEST_FONT)

    a_missing_glyph_draws_notdef :: (t: *Test) {
        text: Text_System;

        defer free(*text);

        font, ok := load_font(*text, test_font_path());

        expect(ok);

        // Noncharacters are in no font.
        first := get_sdf_glyph(*text, 0x10FFFE, font);
        second := get_sdf_glyph(*text, 0x10FFFF, font);
        real := get_sdf_glyph(*text, #char "I", font);

        expect(first.visible);
        expect_equal(first.width, second.width);
        expect_equal(first.height, second.height);
        expect_equal(first.advance, second.advance);
        expect(first.width != real.width || first.height != real.height);

        // The coverage atlas does the same.
        style := Text_Style.{ font = font, size = 20 };

        expect(glyph_advance(*text, 0x10FFFE, style) > 0);

        // Fallbacks are searched first; adding the font as its own fallback changes nothing.
        add_fallback(*text, font);
        expect_equal(get_sdf_glyph(*text, 0x10FFFE, font).width, first.width);
    } @test @needs(.TEST_FONT)

    a_font_with_no_glyphs_gives_empty_sdf_glyphs :: (t: *Test) {
        text: Text_System;

        defer free(*text);

        glyph := get_sdf_glyph(*text, #char "A");

        expect(!glyph.visible);
        expect_equal(glyph.advance, 0.6);
    } @test

    a_font_id_from_another_text_system_stops :: (t: *Test) {
        text: Text_System;

        defer free(*text);

        glyph := get_sdf_glyph(*text, #char "A", cast(Font_Id) 9);

        expect(!glyph.visible);
    } @test @should_fail(names no font)
}

#if OS != .WASM {
    #import "freetype";

    // Every installed face is described as FreeType describes it once loaded: family, style, weight, slant and
    // license. FreeType shows names that are not ASCII with `?`, so those are compared only where it has none.
    // The first faces in catalog order are compared, so a machine with thousands of fonts takes as long as one with
    // a few; a machine with none compares nothing.
    installed_faces_read_from_their_tables_match_freetype :: () {
        catalog := scan_system_fonts();

        defer free(*catalog);

        library: FT_Library;

        expect_equal(FT_Init_FreeType(*library), 0);
        defer FT_Done_FreeType(library);

        compared := 0;

        for family: catalog.families {
            if compared >= MAX_COMPARED_FACES break;

            for info: family.faces {
                if compared >= MAX_COMPARED_FACES break;

                face: FT_Face;
                if FT_New_Face(library, temp_c_string(info.file), cast(FT_Long) info.face_index, *face) != 0 continue;

                defer FT_Done_Face(face);

                if !face.family_name continue;

                name := to_string(face.family_name);
                style := to_string(face.style_name);

                if !contains(name, "?") expect_equal(info.family, name);
                if !contains(style, "?") expect_equal(info.style, style);

                expect_equal(info.face_count, max(cast(int) face.num_faces, 1));
                expect_equal(info.italic, (face.style_flags & FT_STYLE_FLAG_ITALIC) != 0);

                os2 := cast(*TT_OS2) FT_Get_Sfnt_Table(face, .OS2);

                if os2 && os2.version != 0xFFFF {
                    expect_equal(info.weight, cast(int) os2.usWeightClass);
                    expect_equal(info.embedding, embedding_from_flags(FT_Get_FSType_Flags(face)));
                } else {
                    expect_equal(info.embedding.level, Embedding_Level.UNKNOWN);
                }

                compared += 1;
            }
        }
    } @test

    MAX_COMPARED_FACES :: 200;

    contains :: (text: string, part: string) -> bool {
        if part.count > text.count return false;

        for 0..text.count - part.count {
            if string.{ part.count, text.data + it } == part return true;
        }

        return false;
    }
}

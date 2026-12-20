// A label beside an icon in a centre-aligned row: the middle of its letters, between capital and lowercase height, sits on the middle of the icon.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";
    #import "Extensions/Font";
    #import "Extensions/System";

    Pair :: struct {
        size: float;
    }

    build_pair :: (pair: *Pair) {
        for column(.{ padding = 10 }) {
            for row(.{ gap = 6, align = .CENTER }) {
                icon(.ERROR, .{ size = pair.size });
                label("Hx");
            }
        }
    }

    // The vertical middle of the letters of a label drawn as "Hx": halfway between the top of the capital and the top of
    // the lowercase letter, both standing on one baseline.
    ink_middle :: (node: *Node) -> float {
        capital: Draw_Cmd;
        small: Draw_Cmd;
        seen := 0;

        for node.cmds if it.kind == .GLYPH {
            if seen == 0 capital = it;
            else if seen == 1 small = it;

            seen += 1;
        }

        if seen != 2 return -1;

        baseline := capital.rect.y + capital.rect.h;

        return baseline - (capital.rect.h + small.rect.h) / 4;
    }

    label_ink_is_centred_on_the_icon_beside_it :: () {
        path := environment_variable("JAIC_TEST_FONT_PATH");
        if !path.count path = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf";

        for scale: float.[1, 2, 3] {
            for size: float.[13, 16, 20] {
                ui := headless(.{ width = 200, height = 100, scale = scale });

                defer free(*ui);

                font, ok := load_font(*ui.text, path);

                expect(ok, "the test font loads");
                set_default_font(*ui.text, .SANS, font);

                pair := Pair.{ size = size };

                mount(*ui, *pair, build_pair);
                frame(*ui);

                caption := find_role(*ui, .TEXT);
                badge := find_role(*ui, .ICON);

                require(caption != null && badge != null);

                icon_middle := badge.rect.y + badge.rect.h / 2;
                text_middle := ink_middle(caption);

                // Within one device pixel.
                expect(abs(text_middle - icon_middle) <= 1.0 / scale + 0.01, tprint("scale %, icon %: text middle % against icon middle %", scale, size, text_middle, icon_middle));
            }
        }
    } @test @needs(.TEST_FONT)
}

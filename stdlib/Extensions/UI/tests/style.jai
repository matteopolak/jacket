// The styling layer: shadows, gradients, highlights, focus rings and opacity on nodes.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    kinds_of :: (node: *Node) -> [..] Draw_Kind {
        kinds: [..] Draw_Kind;
        kinds.allocator = temp;
        for node.cmds array_add(*kinds, it.kind);
        return kinds;
    }

    styled_node :: (ui: *UI_State, style: Node_Style) -> *Node {
        ui.* = headless(.{ width = 200, height = 100 });
        mount(ui, *style, (s: *Node_Style) {
            for column(.{ padding = 20, align = .START }) {
                for column(s.*) {
                    label("Hi");
                }
            }
        });
        frame(ui);

        return find_label(ui, "Hi").parent;
    }

    a_shadow_is_drawn_before_the_fill :: () {
        ui: UI_State;
        node := styled_node(*ui, .{ background = rgb(40, 40, 50), radius = 6, padding = 8, shadow = .{ color = rgb(0, 0, 0, 120), blur = 12, offset_y = 4 } });

        defer free(*ui);

        kinds := kinds_of(node);

        expect_equal(kinds.count, 2);
        expect(kinds[0] == .SHADOW && kinds[1] == .RECT);
        expect_equal(node.cmds[0].border, 12.0);
        expect_equal(node.cmds[0].radius, 6.0);
    } @test

    a_gradient_replaces_the_flat_fill :: () {
        ui: UI_State;
        node := styled_node(*ui, .{ background = rgb(80, 84, 92), gradient = rgb(50, 52, 58), radius = 5, padding = 8, border = 1, border_color = rgb(20, 20, 20) });

        defer free(*ui);

        expect_equal(node.cmds.count, 1);
        expect(node.cmds[0].kind == .GRADIENT);
        expect_equal(node.cmds[0].color2, rgb(50, 52, 58));
        expect_equal(node.cmds[0].border, 1.0);
    } @test

    highlights_and_focus_rings_are_extra_commands :: () {
        ui: UI_State;
        node := styled_node(*ui, .{ background = rgb(80, 84, 92), radius = 6, padding = 8, highlight = rgb(255, 255, 255, 30), outline = rgb(90, 140, 255), outline_width = 2, outline_offset = 1 });

        defer free(*ui);

        expect_equal(node.cmds.count, 3);

        line := node.cmds[1];

        expect_equal(line.rect.h, 1.0);
        expect(line.rect.y >= node.rect.y && line.rect.x > node.rect.x);

        ring := node.cmds[2];
        around := pixel_rect(*ui, .{ node.rect.x - 3, node.rect.y - 3, node.rect.w + 6, node.rect.h + 6 });

        expect(ring.rect.x == around.x && ring.rect.w == around.w);
        expect_equal(ring.border, 2.0);
        expect(ring.color.a == 0);
    } @test

    opacity_fades_a_node_and_everything_below_it :: () {
        ui: UI_State;
        node := styled_node(*ui, .{ background = rgb(100, 100, 100), padding = 8, opacity = 0.5 });

        defer free(*ui);

        // The node's own commands are at full strength; the drawn list is faded.
        expect_equal(node.cmds[0].color.a, 1.0);

        faded_rect := false;
        box := pixel_rect(*ui, node.rect);

        for cmd: ui.draw.cmds {
            if cmd.kind == .RECT && cmd.rect.x == box.x && cmd.rect.w == box.w {
                expect_equal(cmd.color.a, 0.5);
                faded_rect = true;
            }
        }

        expect(faded_rect);

        glyph_alphas := 0.0;
        glyphs := 0;

        for cmd: ui.draw.cmds {
            if cmd.kind == .GLYPH {
                glyph_alphas += cmd.color.a;
                glyphs += 1;
            }
        }

        if glyphs expect_equal(glyph_alphas, 0.5 * glyphs);
    } @test

    changing_opacity_redraws_the_children :: () {
        ui: UI_State;
        node := styled_node(*ui, .{ background = rgb(100, 100, 100), padding = 8 });

        defer free(*ui);

        alpha_of :: (ui: *UI_State, node: *Node) -> float {
            box := pixel_rect(ui, node.rect);

            for cmd: ui.draw.cmds {
                if cmd.kind == .RECT && cmd.rect.x == box.x && cmd.rect.w == box.w return cmd.color.a;
            }

            return -1;
        }

        expect_equal(alpha_of(*ui, node), 1.0);

        style := node.style;
        style.opacity = 0.25;
        set_style(node, style);
        frame(*ui);
        expect_equal(alpha_of(*ui, node), 0.25);

        style.opacity = 0;
        set_style(node, style);
        frame(*ui);
        expect_equal(alpha_of(*ui, node), 1.0);
    } @test
}

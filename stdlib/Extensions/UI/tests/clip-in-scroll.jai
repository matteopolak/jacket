// Ours: a clip a node's own drawing pushes stays inside the scroll views around the node, also when
// only that node is drawn again.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    View :: struct {
        blue: *Signal(float);
    }

    red :: (ui: *UI_State, node: *Node) {
        view := cast(*View) node.paint_data;

        push_clip(ui, node.rect);
        color := rgb(255, 0, 0);

        // Read while painting, so that setting it draws this node again and nothing else.
        color.b = get(view.blue);
        draw_rect(ui, node.rect, color);
        pop_clip(ui);
    }

    tallest_clip_over_red :: (ui: *UI_State) -> float {
        clip, tallest: float;

        for ui.draw.cmds {
            if it.kind == .CLIP clip = it.rect.h;
            if it.kind == .RECT && it.color.r == 1 && it.color.g == 0 tallest = max(tallest, clip);
        }

        return tallest;
    }

    a_pushed_clip_stays_inside_a_scroll :: () {
        ui := headless(.{ width = 200, height = 200 });

        defer free(*ui);
        view: View;

        mount(*ui, *view, (view: *View) {
            view.blue = signal(0.0);

            for column(.{ grow = 1 }) {
                for scroll(.{ height = 50 }) {
                    leaf := widget(.LEAF, .GROUP, .{ height = 200 });

                    leaf.paint_data = view;
                    leaf.paint = red;
                }
            }
        });
        frame(*ui);
        expect_equal(tallest_clip_over_red(*ui), 50.0);

        set(view.blue, 1);
        frame(*ui);
        expect_equal(tallest_clip_over_red(*ui), 50.0);
    } @test
}

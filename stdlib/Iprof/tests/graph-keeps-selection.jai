// test: skip_on(.WASM, reason = "Iprof has no clock for it")
// Ours: drawing the graph with the mouse elsewhere keeps the zone whose call graph is open.
#import "Basic";
I :: #import "Iprof"(IMPORT_MODE = .CLIENT, MANUAL_MODE = true);

main :: () {
    I.zones[0].name = "outer";
    I.zones[1].name = "inner";
    for 0..1 I.zones[it].initted = true;

    for 1..8 {
        // Both zones take time a coarse clock measures, so the report puts `outer` first.
        I.zone_begin(0);
        sleep_milliseconds(1);
        I.zone_begin(1);
        sleep_milliseconds(1);
        I.zone_end();
        I.zone_end();
        I.update(true);
    }

    config: I.Config;
    config.draw_text = (x: float, y: float, text: string, color: type_of(config.title_text_color)) {};
    config.text_width = (text: string) -> float {
        return cast(float) text.count;
    };

    config.draw_rectangle = (x0: float, y0: float, x1: float, y1: float, color: type_of(config.title_text_color)) {};
    config.draw_line = (p0: M.Vector2, p1: M.Vector2, p2: M.Vector2, p3: M.Vector2, color: M.Vector4) {};
    config.graph_begin = (x: float, y: float, width: float, height: float) {};
    config.graph_end = (x: float, y: float, width: float, height: float) {};

    // The mouse is over the report's second row, away from the graph.
    I.set_report_mode(.HIERARCHICAL_TIME);
    I.create_report();
    I.move_cursor(1);
    I.create_report();
    I.select();
    selected := I.zone_under_cursor;

    assert(selected == *I.zones[1]);

    for 1..3 {
        I.draw_graph(0, 500, 600, 300, *config);
        assert(I.zone_under_cursor == selected);
    }

    I.set_cursor_screen_coordinates(10, 10);
    I.draw_graph(0, 500, 600, 300, *config);
    assert(I.zone_under_cursor == selected);
    print("ok\n");
}

#scope_file
M :: #import "Math";

//= stdout
//| ok

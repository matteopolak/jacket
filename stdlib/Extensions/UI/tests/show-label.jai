// A label built by a `show` branch inside a row gets the room its text needs from the first frame.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    Show_Probe :: struct {
        shown: *Signal(bool);
        text: *Signal(string);
    }

    a_label_in_a_show_branch_is_not_elided :: () {
        ui := headless(.{ width = 600, height = 100, system_fonts = true });

        defer free(*ui);

        probe: Show_Probe;

        mount(*ui, *probe, (p: *Show_Probe) {
            p.shown = signal(true);
            p.text = signal("Ln 12, Col 34");

            for column(.{ grow = 1 }) {
                show(p, (p: *Show_Probe) -> bool {
                    return false;
                }, (p: *Show_Probe) {
                    label("prompt");
                });

                for column(.{ grow = 1 }) {
                    label("body");
                }

                for row(.{ height = 24, gap = 10, padding_x = 10, align = .CENTER }) {
                    label("left", .{ grow = 1 });

                    show(p, (p: *Show_Probe) -> bool {
                        return get(p.shown);
                    }, (p: *Show_Probe) {
                        show(p, (p: *Show_Probe) -> bool {
                            return false;
                        }, (p: *Show_Probe) {
                            label("never");
                        });

                        label(p, (p: *Show_Probe) -> string {
                            return get(p.text);
                        }, .{ muted = true, size = 12 });
                        label("second");
                    });
                }
            }
        });
        frame(*ui);

        node := find_label(*ui, "Ln 12, Col 34");

        expect(node != null);
        expect(node.rect.w >= node.natural.x - 0.5);
        expect(node.natural.x > 20);

        // It is drawn whole, not cut to an ellipsis by a parent that has no rectangle.
        expect_equal(fit_text(*ui, node, node.text), "Ln 12, Col 34");

        // The text changes later: the label grows to it.
        set(probe.text, "Ln 1234, Col 5678, Selection 99");
        frame(*ui);

        node = find_label(*ui, "Ln 1234, Col 5678, Selection 99");

        expect(node != null);
        expect(node.rect.w >= node.natural.x - 0.5);
        expect_equal(fit_text(*ui, node, node.text), "Ln 1234, Col 5678, Selection 99");
    } @test
}

// A text field takes its grow from the caller.
// The widgets need Window_Type, which has no wasm target.
#if OS != .WASM {
    #import "Basic";
    #import "Input";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    Field_App :: struct {
        edit: Text_Edit;
        grow: float;
    }

    field_row :: (app: *Field_App) {
        for row() {
            text_field(*app.edit, .{ grow = app.grow });
            label("after");
        }
    }

    a_field_takes_the_callers_grow :: () {
        grown: Field_App;
        grown.grow = 1;
        natural: Field_App;
        ui := headless(.{ width = 600, height = 100 });
        other := headless(.{ width = 600, height = 100 });

        defer {
            free(*ui);
            free(*other);
            free(*grown.edit);
            free(*natural.edit);
        }

        mount(*ui, *grown, field_row);
        frame(*ui);
        mount(*other, *natural, field_row);
        frame(*other);

        expect(find_role(*ui, .TEXT_FIELD).rect.w > 400);
        expect_near(find_role(*other, .TEXT_FIELD).rect.w, 120.0, 0.01);
    } @test
}

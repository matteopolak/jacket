// Run by tools/bindings/recipe_tests.py for each tested version of the `sokol` recipe. It needs no window,
// GPU or audio device, so it covers the headers that work without one: file loading, shape generation,
// arguments, letterboxing and time. Window, graphics and audio are only linked.

#import "Basic";
#import "File";
#import "Extensions/Bindings/Sokol";

CONTENT :: "loaded by sokol_fetch\n";

fetched: bool;

on_response :: (response: *sfetch_response_t) #c_call {
    new_context: Context;
    push_context new_context {
        assert(!response.failed, "error %", response.error_code);

        if response.fetched {
            data: string;
            data.data = response.data.ptr;
            data.count = xx response.data.size;
            assert(data == CONTENT, "%", data);
            fetched = true;
        }
    }
}

fetch :: () {
    assert(write_entire_file("sokol_fetch.txt", CONTENT));

    desc: sfetch_desc_t;

    sfetch_setup(*desc);
    defer sfetch_shutdown();

    buffer: [256] u8;
    request: sfetch_request_t;
    request.path = "sokol_fetch.txt";
    request.callback = on_response;
    request.buffer = .{ buffer.data, buffer.count };
    assert(sfetch_handle_valid(sfetch_send(*request)));

    // The file is read on a thread; `sfetch_dowork` runs the callback when it is done.
    for 1..500 {
        sfetch_dowork();
        if fetched break;
        sleep_milliseconds(10);
    }

    assert(fetched);
}

shape :: () {
    vertices: [64 * 1024] u8;
    indices: [1024] u16;

    state: sshape_state_t;
    state.vertices.buffer = .{ vertices.data, vertices.count };
    state.indices.buffer = .{ indices.data, size_of(type_of(indices)) };

    box: sshape_box_t;
    box.width = 2;
    sshape_build_box(*state, *box);

    // Six faces of two triangles, their corners 2 apart along x.
    assert(state.valid);
    assert(sshape_element_range(*state).num_elements == 36);
    for 0..35 assert(indices[it] < 24);

    corner := cast(*float32) vertices.data;

    assert(abs(corner[0]) == 1);
}

arguments :: () {
    argv := (*u8).["test".data, "mode=fast".data, "verbose".data];
    desc: sargs_desc;
    desc.argc = argv.count;
    desc.argv = argv.data;
    sargs_setup(*desc);
    defer sargs_shutdown();

    assert(sargs_equals("mode", "fast"));
    assert(sargs_exists("verbose"));
    assert(!sargs_exists("quiet"));
}

letterbox :: () {
    // A square picture in a wide window is centered, as tall as the window.
    desc: slbx_letterbox_desc;
    desc.content_aspect_ratio = 1;
    view := slbx_letterbox(1600, 900, *desc);

    assert(view.x == 350 && view.y == 0 && view.width == 900 && view.height == 900);
}

time :: () {
    stm_setup();
    start := stm_now();
    sleep_milliseconds(20);
    assert(stm_ms(stm_since(start)) >= 15);
}

main :: () {
    fetch();
    shape();
    arguments();
    letterbox();
    time();
    print("ok\n");
}

#import "Math";

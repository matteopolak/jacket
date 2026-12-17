// `set_initial_data` points a `Temporary_Storage` at memory the program owns, which a program without the standard
// startup (a plugin, a kernel, a wasm module) does before it allocates.
#import "Basic";

SIZE :: 256;
backing: [SIZE] u8;

main :: () {
    storage: Temporary_Storage;

    set_initial_data(*storage, SIZE, backing.data);
    assert(storage.data == backing.data && storage.size == SIZE && storage.total_bytes_occupied == 0);

    push_context {
        context.temporary_storage = *storage;

        first := cast(*u8) talloc(40);

        assert(first >= backing.data && first + 40 <= backing.data + SIZE);
        assert(storage.total_bytes_occupied >= 40);

        text := tprint("%-%", "inside", 7);

        assert(text == "inside-7" && cast(*u8) text.data >= backing.data && cast(*u8) text.data < backing.data + SIZE);

        // More than the storage holds goes to an overflow page, which a reset gives back.
        big := cast(*u8) talloc(SIZE * 4);

        assert(big != null && (big < backing.data || big >= backing.data + SIZE));

        reset_temporary_storage();
        assert(storage.data == backing.data && storage.size == SIZE && storage.total_bytes_occupied == 0);

        again := cast(*u8) talloc(40);

        assert(again == first);
    }

    print("ok\n");
}

// Cites: [@ninadsachania/elementary-cellular-automaton, modules/raylib/extra.jai:13], [@chowdhury-dsp/wdf_compiler, compiler/modules/wdf_compile.jai:67]
//= stdout
//| ok

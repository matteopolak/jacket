// Ours: a program that points its temporary storage at its own buffer still exits cleanly.
#import "Basic";

buffer: [1 << 16] u8;

main :: () {
    set_initial_data(context.temporary_storage, buffer.count, buffer.data);
    text := tprint("hello %", 1);
    assert(text.data >= buffer.data && text.data < buffer.data + buffer.count);
    print("%\n", text);
}

//= stdout
//| hello 1

// Intel HEX, UF2, ELF parsing, binary images and linker scripts: the cases output-formats.jai does
// not reach. The expected values are published examples (cited where used) or were computed
// independently of this code.
// They run on the machine building them: the formats are written in the metaprogram, which a board
// build of this folder does not have.

#if OS != .NONE {
    #import "Basic";
    #import "String";
    #import "Extensions/Testing";
    Images :: #import "Extensions/Embedded";

    put :: (bytes: [] u8, offset: s64, value: u64, size: s64) {
        for 0..size - 1 bytes[offset + it] = cast,no_check(u8) (value >> cast(u64) (8 * it));
    }

    read_u32 :: (bytes: [] u8, offset: s64) -> u32 {
        return cast(u32) Images.read_le(bytes, offset, 4);
    }

    count_of :: (text: string, needle: string) -> s64 {
        return split(text, needle,, temp).count - 1;
    }

    copy_of :: (bytes: [] u8) -> [] u8 {
        copy := NewArray(bytes.count, u8,, temp);
        for 0..bytes.count - 1 copy[it] = bytes[it];
        return copy;
    }

    // A little-endian ELF32 file with one program header of `type` mapping `data` (virtual address
    // `vaddr`, physical address `paddr`).
    make_elf32 :: (type: u32, vaddr: u32, paddr: u32, data: [] u8) -> [] u8 {
        elf := NewArray(52 + 32 + data.count, u8,, temp);
        elf[0] = 0x7f;
        elf[1] = #char "E";
        elf[2] = #char "L";
        elf[3] = #char "F";
        elf[4] = 1;
        elf[5] = 1;
        put(elf, 24, 0x0800_0101, 4); // entry
        put(elf, 28, 52, 4); // program headers
        put(elf, 42, 32, 2);
        put(elf, 44, 1, 2);

        put(elf, 52, type, 4);
        put(elf, 56, 84, 4); // offset
        put(elf, 60, vaddr, 4);
        put(elf, 64, paddr, 4);
        put(elf, 68, cast(u64) data.count, 4); // file size

        for 0..data.count - 1 elf[84 + it] = data[it];

        return elf;
    }

    // The records of `hex` as lines, and whether each one's bytes sum to zero modulo 256, as the
    // Intel HEX specification defines the checksum.
    records_sum_to_zero :: (hex: string) -> bool {
        for line: split(hex, "\n",, temp) {
            if !line.count continue;
            if line[0] != #char ":" return false;

            sum: u32;

            for index: 0..(line.count - 1) / 2 - 1 {
                sum += nibble(line[1 + 2 * index]) * 16 + nibble(line[2 + 2 * index]);
            }

            if sum & 0xff != 0 return false;
        }

        return true;
    }

    nibble :: (c: u8) -> u32 {
        if c >= #char "A" return cast(u32) (c - #char "A") + 10;
        return cast(u32) (c - #char "0");
    }

    // The byte spelled by the hex digits at `at` in `line`.
    pair :: (line: string, at: s64) -> u32 {
        return nibble(line[at]) * 16 + nibble(line[at + 1]);
    }

    // Reads Intel HEX data records back into a flat image starting at `base`, `size` bytes long.
    hex_to_image :: (hex: string, base: u64, size: s64) -> [] u8 {
        image := NewArray(size, u8,, temp);
        upper: u64;

        for line: split(hex, "\n",, temp) {
            if !line.count continue;

            length := cast(s64) pair(line, 1);
            offset := cast(u64) pair(line, 3) * 256 + cast(u64) pair(line, 5);
            type := pair(line, 7);

            if type == 4 upper = cast(u64) pair(line, 9) * 256 + cast(u64) pair(line, 11);
            if type != 0 continue;

            for index: 0..length - 1 image[cast(s64) ((upper << 16 | offset) - base) + index] = cast(u8) pair(line, 9 + 2 * index);
        }

        return image;
    }

    intel_hex_specification_example_record :: (t: *Test) {
        // The data record from the Intel HEX specification's (and Wikipedia's) worked example.
        data: [16] u8 = .[0x21, 0x46, 0x01, 0x36, 0x01, 0x21, 0x47, 0x01, 0x36, 0x00, 0x7E, 0xFE, 0x09, 0xD2, 0x19, 0x01];
        segments: [1] Images.Segment;
        segments[0] = .{ 0x100, .{ 16, data.data } };

        hex := Images.intel_hex(segments, 0,, temp);

        expect(contains(hex, ":10010000214601360121470136007EFE09D2190140\n"));
    } @test

    intel_hex_splits_long_segments_into_sixteen_byte_records :: (t: *Test) {
        data: [40] u8;
        for 0..39 data[it] = cast(u8) (0x30 + it);

        segments: [1] Images.Segment;
        segments[0] = .{ 0, .{ 40, data.data } };

        hex := Images.intel_hex(segments, 0,, temp);

        // Checksums computed independently in Python.
        expect(starts_with(hex, ":020000040000FA\n:10000000303132333435363738393A3B3C3D3E3F78\n:10001000404142434445464748494A4B4C4D4E4F68\n:0800200050515253545556573C\n"));
        expect(records_sum_to_zero(hex));
    } @test

    intel_hex_starts_a_new_extended_address_at_each_64_kib_window :: (t: *Test) {
        data: [16] u8;
        for 0..15 data[it] = cast(u8) (1 + it);

        segments: [1] Images.Segment;
        segments[0] = .{ 0xFFF8, .{ 16, data.data } };

        hex := Images.intel_hex(segments, 0,, temp);

        expect_equal(hex, ":020000040000FA\n:08FFF8000102030405060708DD\n:020000040001F9\n:08000000090A0B0C0D0E0F1094\n:0400000500000000F7\n:00000001FF\n");
    } @test

    intel_hex_extended_address_of_the_top_window :: (t: *Test) {
        data: [1] u8 = .[0xAA];
        segments: [1] Images.Segment;
        segments[0] = .{ 0xFFFF_0000, .{ 1, data.data } };

        hex := Images.intel_hex(segments, 0xDEADBEEF,, temp);

        expect(starts_with(hex, ":02000004FFFFFC\n:01000000AA55\n"));
        expect(contains(hex, ":04000005DEADBEEFBF\n:00000001FF\n"));
    } @test

    intel_hex_of_nothing_is_the_start_and_end_records :: (t: *Test) {
        none: [] Images.Segment;

        expect_equal(Images.intel_hex(none, 0x1234,, temp), ":0400000500001234B1\n:00000001FF\n");
    } @test

    intel_hex_round_trips_through_a_reader :: (t: *Test) {
        data: [100] u8;
        for 0..99 data[it] = cast,no_check(u8) (it * 7 + 3);

        segments: [1] Images.Segment;
        segments[0] = .{ 0x0801_FFD0, .{ 100, data.data } }; // crosses a 64 KiB boundary

        hex := Images.intel_hex(segments, 0,, temp);
        back := hex_to_image(hex, 0x0801_FFD0, 100);

        expect(records_sum_to_zero(hex));
        expect_equal(back.count, 100);
        for 0..99 if back[it] != data[it] expect(false, tprint("byte % differs", it));
    } @test

    uf2_spreads_a_segment_over_blocks :: (t: *Test) {
        // Constants and layout from the UF2 specification (github.com/microsoft/uf2): magic words
        // 0x0A324655 and 0x9E5D5157, final magic 0x0AB16F30, 256 bytes of payload in a 512-byte block.
        data: [600] u8;
        for 0..599 data[it] = cast(u8) (it % 251 + 1);

        segments: [1] Images.Segment;
        segments[0] = .{ 0x1000_0000, .{ 600, data.data } };

        image := Images.uf2_image(segments, 0xe48bff56,, temp);

        require_equal(image.count, 3 * 512);

        for 0..2 {
            block := it * 512;

            expect_equal(read_u32(image, block), 0x0a324655);
            expect_equal(read_u32(image, block + 4), 0x9e5d5157);
            expect_equal(read_u32(image, block + 8), 0x2000);
            expect_equal(read_u32(image, block + 12), cast(u32) (0x1000_0000 + it * 256));
            expect_equal(read_u32(image, block + 16), 256);
            expect_equal(read_u32(image, block + 20), cast(u32) it);
            expect_equal(read_u32(image, block + 24), 3);
            expect_equal(read_u32(image, block + 28), 0xe48bff56);
            expect_equal(read_u32(image, block + 508), 0x0ab16f30);
        }

        expect_equal(image[32], data[0]);
        expect_equal(image[512 + 32 + 255], data[511]);
        expect_equal(image[1024 + 32], data[512]);
        expect_equal(image[1024 + 32 + 87], data[599]);
        // The last block is padded with zeros after its 88 bytes, up to the end magic.
        expect_equal(image[1024 + 32 + 88], 0);
        expect_equal(image[1024 + 507], 0);
    } @test

    uf2_numbers_blocks_across_segments :: (t: *Test) {
        a: [300] u8;
        b: [10] u8;

        for 0..299 a[it] = 1;
        for 0..9 b[it] = 2;

        segments: [2] Images.Segment;
        segments[0] = .{ 0x2000, .{ 300, a.data } };
        segments[1] = .{ 0x9000_0000, .{ 10, b.data } };

        image := Images.uf2_image(segments, 0,, temp);

        require_equal(image.count, 3 * 512);
        expect_equal(read_u32(image, 512 + 12), 0x2100);
        expect_equal(read_u32(image, 1024 + 12), 0x9000_0000);
        expect_equal(read_u32(image, 1024 + 20), 2);
        expect_equal(read_u32(image, 1024 + 24), 3);
        expect_equal(read_u32(image, 8), 0);
        expect_equal(image[512 + 32 + 43], 1);
        expect_equal(image[512 + 32 + 44], 0);
        expect_equal(image[1024 + 32 + 9], 2);
    } @test

    uf2_of_nothing_is_empty :: (t: *Test) {
        none: [] Images.Segment;

        expect_equal(Images.uf2_image(none, 0xe48bff56,, temp).count, 0);
    } @test

    elf32_segments_use_the_physical_address :: (t: *Test) {
        data: [4] u8 = .[1, 2, 3, 4];
        segments, entry, reason := Images.elf_segments(make_elf32(1, 0x2000_0000, 0x0800_0000, data),, temp);

        expect_equal(reason, "");
        require_equal(segments.count, 1);
        expect_equal(segments[0].address, 0x0800_0000);
        expect_equal(segments[0].bytes.count, 4);
        expect_equal(segments[0].bytes[3], 4);
        expect_equal(entry, 0x0800_0101);
    } @test

    elf_segments_skip_headers_that_are_not_loadable :: (t: *Test) {
        data: [4] u8 = .[1, 2, 3, 4];
        segments, _, reason := Images.elf_segments(make_elf32(2, 0, 0x100, data),, temp); // PT_DYNAMIC

        expect_equal(reason, "");
        expect_equal(segments.count, 0);
    } @test

    elf_segments_refuse_malformed_files :: (t: *Test) {
        data: [4] u8 = .[1, 2, 3, 4];
        good := make_elf32(1, 0, 0x100, data);

        _, _, reason := Images.elf_segments(.{ 51, good.data },, temp);

        expect_equal(reason, "not an ELF file");

        bad_magic := copy_of(good);
        bad_magic[3] = #char "G";
        _, _, reason = Images.elf_segments(bad_magic,, temp);
        expect_equal(reason, "not an ELF file");

        bad_class := copy_of(good);
        bad_class[4] = 3;
        _, _, reason = Images.elf_segments(bad_class,, temp);
        expect(contains(reason, "32-bit or 64-bit"));

        cut_table := copy_of(good);
        cut_table.count = 60;
        _, _, reason = Images.elf_segments(cut_table,, temp);
        expect(contains(reason, "cut off"));

        cut_segment := copy_of(good);
        cut_segment.count = 87; // one byte short
        _, _, reason = Images.elf_segments(cut_segment,, temp);
        expect(contains(reason, "past the end"));

    } @test

    binary_image_orders_segments_by_address :: (t: *Test) {
        low: [2] u8 = .[0x11, 0x22];
        high: [1] u8 = .[0x33];
        segments: [2] Images.Segment;
        segments[0] = .{ 0x2010, .{ 1, high.data } };
        segments[1] = .{ 0x2000, .{ 2, low.data } };

        image := Images.binary_image(segments,, temp);

        require_equal(image.count, 0x11);
        expect_equal(image[0], 0x11);
        expect_equal(image[1], 0x22);
        expect_equal(image[2], 0);
        expect_equal(image[0x0f], 0);
        expect_equal(image[0x10], 0x33);
    } @test

    binary_image_of_nothing_is_empty :: (t: *Test) {
        none: [] Images.Segment;

        expect_equal(Images.binary_image(none,, temp).count, 0);
    } @test

    linker_script_puts_everything_in_ram_without_flash :: (t: *Test) {
        script := Images.linker_script(.{ ram = .{ 0x100, 0x200 } },, temp);

        expect(contains(script, "ENTRY(_start)"));
        expect(contains(script, "  .text : {\n    KEEP(*(.vector_table))\n    *(.text.boot)\n    *(.text .text.*)\n  } > RAM\n"));
        expect(contains(script, "  .rodata : { *(.rodata .rodata.*) } > RAM\n"));
        expect(contains(script, "__data_end = .; } > RAM\n"));
        expect(contains(script, "LENGTH = 0x200"));
        expect(contains(script, "ORIGIN = 0x100"));
        expect(contains(script, "__heap_end = __stack_top - 0x2000;"));
        expect_equal(count_of(script, "FLASH"), 0);
    } @test

    linker_script_with_flash_keeps_code_and_constants_there :: (t: *Test) {
        script := Images.linker_script(.{ flash = .{ 0x0, 0x8000 }, ram = .{ 0x800100, 0x800 }, stack_size = 0x100 },, temp);

        expect(contains(script, "    *(.text .text.*)\n  } > FLASH\n"));
        expect(contains(script, "  .rodata : { *(.rodata .rodata.*) } > FLASH\n"));
        expect(contains(script, "FLASH (rx) : ORIGIN = 0x0, LENGTH = 0x8000"));
        expect(contains(script, "} > RAM AT > FLASH\n"));
        expect(contains(script, "__heap_end = __stack_top - 0x100;"));
        expect(contains(script, "  .bss (NOLOAD) : { __bss_start = .; *(.bss .bss.* COMMON) __bss_end = .; } > RAM\n"));
        expect(contains(script, "/DISCARD/"));
    } @test

    linker_script_can_put_constants_in_ram_with_the_data :: (t: *Test) {
        // AVR: the flash is another address space, so constants are copied to RAM at startup.
        with_flash := Images.linker_script(.{ flash = .{ 0x0, 0x8000 }, ram = .{ 0x800100, 0x800 }, rodata_in_ram = true },, temp);

        expect_equal(count_of(with_flash, "*(.rodata "), 1);
        expect(contains(with_flash, ".data : { __data_start = .; *(.rodata .rodata.*) *(.data .data.*) __data_end = .; } > RAM AT > FLASH"));
        expect(!contains(with_flash, "  .rodata :"));

        without_flash := Images.linker_script(.{ ram = .{ 0x100, 0x200 }, rodata_in_ram = true },, temp);

        expect(contains(without_flash, ".data : { __data_start = .; *(.rodata .rodata.*) *(.data .data.*) __data_end = .; } > RAM\n"));
        expect(!contains(without_flash, "  .rodata :"));
    } @test

    linker_script_names_the_symbols_the_runtime_reads :: (t: *Test) {
        script := Images.linker_script(.{ ram = .{ 0x100, 0x200 } },, temp);

        for string.["__data_start", "__data_end", "__data_load", "__bss_start", "__bss_end", "__heap_start", "__heap_end", "__stack_top"] {
            expect(contains(script, tprint("% =", it)), tprint("% is defined", it));
        }
    } @test

    append_hex_writes_upper_case_digits_with_leading_zeros :: (t: *Test) {
        builder: String_Builder;

        Images.append_hex(*builder, 0xBEEF, 4);
        Images.append_hex(*builder, 0x0a, 4);
        Images.append_hex(*builder, 0x1ff, 2); // only the low digits fit
        Images.append_hex(*builder, 0xDEADBEEFCAFEF00D, 16);
        Images.append_hex(*builder, 0xabc, 0); // no digits, nothing written

        expect_equal(builder_to_string(*builder,, temp), "BEEF000AFFDEADBEEFCAFEF00D");
    } @test

    put_le_writes_four_bytes_little_endian_and_nothing_else :: (t: *Test) {
        bytes: [8] u8;
        for 0..7 bytes[it] = 0xaa;

        Images.put_le(bytes, 2, 0x04030201);

        expected := u8.[0xaa, 0xaa, 0x01, 0x02, 0x03, 0x04, 0xaa, 0xaa];
        for 0..7 expect_equal(bytes[it], expected[it]);

        Images.put_le(bytes, 0, 0xfffffffe);
        expect_equal(read_u32(bytes, 0), 0xfffffffe);

        // The u32 maximum and zero survive a round trip through `read_le`.
        Images.put_le(bytes, 4, 0xffffffff);
        expect_equal(read_u32(bytes, 4), 0xffffffff);
        Images.put_le(bytes, 4, 0);
        expect_equal(read_u32(bytes, 4), 0);
    } @test
}

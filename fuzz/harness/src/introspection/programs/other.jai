for_numbers :: 1;
each_other :: (numbers: *[4] int, body: Code, flags: For_Flags) #expand {
    for `it, `it_index: numbers.* {
        #insert body;
    }
}

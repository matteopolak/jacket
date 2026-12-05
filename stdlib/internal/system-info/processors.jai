// Which processors a count covers: physical cores or logical threads, all of them or only the performance ones on hybrid chips.
Processor_Kind :: enum u8 {
    ALL_PHYSICAL :: 0;
    ALL_LOGICAL :: 1;
    PERFORMANCE_PHYSICAL :: 2;
    PERFORMANCE_LOGICAL :: 3;
}

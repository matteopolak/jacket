Record :: struct {
    value: int;
}

main :: () {
    record: Record;
    invalid := record.missing;
    _valid := record.value;
}

#if #exists(added_on_import) {
    seen :: true;
} else {
    seen :: false;
}

detect :: () -> bool {
    #if #exists(added_on_import) {
        return true;
    } else {
        return false;
    }
}

#if #exists(added_on_import) {
    DEFINED :: 1;
}

check_in_struct :: struct {
    #if #exists(added_on_import) {
        field: int;
    }
}

#import "Basic";

Node :: struct {
    value: int;
    next: *Node;
}

report :: (node: *Node) {
    print("node %\n", node.value);
}

// Not a plain variable: the call frees something the variable holds.
free_next :: (node: *Node) {
    free(node.next);
    node.next = null;
}

Holder :: struct {
    name: string;
}

// Releases what the holder owns; the holder itself stays valid.
release_holder :: (holder: *Holder) {
    free(holder.name);
}

Registry :: struct {
    label: string;
    count: int;
}

drop_label :: (registry: *Registry) {
    free(registry.label);
}

// Frees the label and gives the field a new value, so the registry is reusable.
reset_label :: (registry: *Registry) {
    free(registry.label);
    registry.label = "";
}

// Frees only a copy of its own.
drop_scratch :: (registry: *Registry) {
    scratch := copy_string("scratch");
    free(scratch);
}

// Frees only on one path.
drop_sometimes :: (registry: *Registry, really: bool) {
    if really free(registry.label);
}

Tree :: struct {
    child: *Tree;
    routes: [..] int;
}

// Frees everything below the node, recursively, but not the node's own members.
free_below :: (node: *Tree) {
    if node.child {
        free_below(node.child);
        array_reset(*node.child.routes);
        free(node.child);
    }
}

tidy_child :: (node: *Tree) {
    if node.child {
        free_below(node.child);
        array_reset(*node.child.routes);
    }
}

other_field_after_drop :: () {
    registry := New(Registry);
    registry.label = copy_string("gone");
    registry.count = 3;

    drop_label(registry);
    print("%\n", registry.count);
}

reused_after_reset :: () {
    registry := New(Registry);
    registry.label = copy_string("gone");

    reset_label(registry);
    print("%\n", registry.label);
}

after_scratch_drop :: () {
    registry := New(Registry);
    registry.label = copy_string("kept");

    drop_scratch(registry);
    print("%\n", registry.label);
}

after_conditional_drop :: (really: bool) {
    registry := New(Registry);
    registry.label = copy_string("maybe");

    drop_sometimes(registry, really);
    print("%\n", registry.label);
}

restart :: (holder: *Holder) {
    release_holder(holder);
    holder.* = .{};
    free(holder);
}

Inner :: struct {
    data: *s32;
    scroll: s32;
}

Outer :: struct {
    id: s64;
    inner: Inner;
}

drop_inner_data :: (inner: *Inner) {
    free(inner.data);
}

// Frees the storage one level further down: the other members of `inner` stay usable.
drop_outer_data :: (outer: *Outer) {
    drop_inner_data(*outer.inner);
}

nested_member_after_drop :: () {
    outer := New(Outer);
    outer.inner.scroll = 3;

    drop_outer_data(outer);
    outer.inner.scroll = 4;
    print("%\n", outer.inner.scroll);
}

Linked :: struct {
    inner: *Inner;
}

drop_linked_data :: (linked: *Linked) {
    free(linked.inner.data);
}

// The freed storage is behind the `inner` pointer: its other members stay usable.
member_behind_pointer_after_drop :: () {
    linked := New(Linked);
    linked.inner = New(Inner);
    linked.inner.data = New(s32);

    drop_linked_data(linked);
    print("%\n", linked.inner.scroll);
    show_scroll(linked.inner);
}

show_scroll :: (inner: *Inner) {
    print("%\n", inner.scroll);
}

Session :: struct {
    socket: s32;
    name: string;
    buffer: *s32;
    timer: s32;
}

reset_session :: (using session: *Session) {
    free(buffer);
    socket = 0;
}

// Reads only members that `reset_session` leaves alone.
watch_session :: (session: *Session) {
    if session.socket > 0 {
        print("%\n", session.name);
    }

    session.timer = 4;
}

callee_reads_kept_members :: (session: *Session) {
    if session.timer == 0 return;

    reset_session(session);
    watch_session(session);
}

main :: () {
    // A new value ends the freed one.
    node := New(Node);

    free(node);
    node = New(Node);
    report(node);

    // Cleared right after the free, and compared with `null`.
    other := New(Node);

    free(other);
    if other == null print("gone\n");

    other = null;

    // The branch that frees leaves before the later use.
    third := New(Node);
    if third.value == 0 {
        free(third);
        return;
    }

    report(third);

    // A pointer to the variable may change it behind the scan's back.
    fourth := New(Node);
    slot := *fourth;

    free(fourth);
    slot.* = New(Node);
    report(fourth);

    // Freed at the end of the scope: never read afterwards.
    fifth := New(Node);

    defer free(fifth);
    report(fifth);
}

Slot :: struct {
    p: *int;
}

swap_in :: (h: *Slot) {
    free(h.p);
    h.p = New(int);
}

// The field holds the new allocation after the call, and the old one is not used again.
swapped_in_value :: () {
    h: Slot;
    h.p = New(int);

    swap_in(*h);
    h.p.* = 1;
    free(h.p);
}

// A call that stores first and frees afterwards frees what it stored, not what the field held.
reset_then_free :: (h: *Slot) {
    h.* = .{};
    free(h);
}

clear_holder :: () {
    h := New(Slot);

    h.p = New(int);
    reset_then_free(h);
}

Cell :: struct {
    storage: *int;
}

forget :: (cell: *Cell) {
    cell.storage = null;
}

install_and_forget :: (cell: *Cell, value: *int) {
    cell.storage = value;
    forget(cell);
    free(cell.storage);
}

// The call between emptied the field, so nothing was freed through it.
installed_then_forgotten :: () {
    value := New(int);
    cell: Cell;

    install_and_forget(*cell, value);
    print("%\n", value.*);
    free(value);
}

Pair :: struct {
    names: [] string;
    extra: *int;
}

drop_extra :: (pair: *Pair) {
    free(pair.extra);
}

// Only `extra` was freed; the member read on the next line is another one.
other_member :: (pair: *Pair) -> *string {
    drop_extra(pair);

    return pair
        .names.data;
}

// The array is empty again, or has new storage, when its data is read.
data_read_after_reset :: () {
    values: [..] int;
    array_add(*values, 1);

    array_reset(*values);

    if values.data print("%\n", values.data.*);
}

data_read_after_new_storage :: () {
    values: [..] int;

    array_add(*values, 1);

    array_free(values);
    values = [..] int.{};
    array_add(*values, 2);
    print("%\n", values.data.*);
}

data_read_after_assignment :: () {
    values: [..] int;

    array_add(*values, 1);

    free(values.data);
    values.data = New(int);
    print("%\n", values.data.*);
}

discard :: (values: *[..] int) {
    array_free(values.*);
    values.data = null;
    values.count = 0;
    values.allocated = 0;
}

data_read_after_discard :: () {
    values: [..] int;
    array_add(*values, 1);

    discard(*values);

    if values.data print("%\n", values.data.*);
}

// Each element's array is another one.
each_array_freed :: (lists: [][..] int) {
    for list: lists {
        if list.count print("%\n", list.data.*);

        array_free(list);
    }
}

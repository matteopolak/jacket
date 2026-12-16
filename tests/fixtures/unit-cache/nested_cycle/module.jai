Outer :: struct {
    Inner :: struct {
        next: *Inner;
        owner: *Outer;
    }

    first: Inner;
}

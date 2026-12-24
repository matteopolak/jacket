// A slim reader/writer lock is not recursive, and a name stands for one event or semaphore.
#import "Basic";
#import "Windows";

failures: s64;

expect :: (what: string, got: s64, want: s64) {
    if got == want return;
    failures += 1;
    print("%: % instead of %\n", what, got, want);
}

locks :: () {
    lock: SRWLOCK;

    InitializeSRWLock(*lock);
    AcquireSRWLockExclusive(*lock);
    expect("exclusive over exclusive", xx TryAcquireSRWLockExclusive(*lock), 0);
    expect("shared over exclusive", xx TryAcquireSRWLockShared(*lock), 0);
    ReleaseSRWLockExclusive(*lock);

    expect("exclusive once released", xx TryAcquireSRWLockExclusive(*lock), 1);
    ReleaseSRWLockExclusive(*lock);

    AcquireSRWLockShared(*lock);
    expect("exclusive over shared", xx TryAcquireSRWLockExclusive(*lock), 0);
    expect("shared over shared", xx TryAcquireSRWLockShared(*lock), 1);
    ReleaseSRWLockShared(*lock);
    ReleaseSRWLockShared(*lock);
    expect("exclusive once both are released", xx TryAcquireSRWLockExclusive(*lock), 1);
    ReleaseSRWLockExclusive(*lock);

    // A critical section is recursive.
    section: CRITICAL_SECTION;

    InitializeCriticalSection(*section);
    EnterCriticalSection(*section);
    expect("a critical section again", xx (TryEnterCriticalSection(*section) != 0), 1);
    LeaveCriticalSection(*section);
    LeaveCriticalSection(*section);
}

events :: () {
    name := u16.[#char "j", #char "a", #char "i", #char "c", #char "-", #char "e", 0];
    other := u16.[#char "j", #char "a", #char "i", #char "c", #char "-", #char "f", 0];

    SetLastError(1);
    first := CreateEventW(null, 1, 0, name.data);

    expect("a new name", xx GetLastError(), 0);
    second := CreateEventW(null, 0, 1, name.data);

    expect("a name in use", xx GetLastError(), ERROR_ALREADY_EXISTS);
    expect("two handles", xx (first != second), 1);
    unrelated := CreateEventW(null, 1, 0, other.data);

    expect("another name", xx GetLastError(), 0);

    // The second call's own flags are ignored: the event stays reset, and manual.
    expect("before it is set", WaitForSingleObject(second, 0), WAIT_TIMEOUT);
    SetEvent(first);
    expect("set through the other handle", WaitForSingleObject(second, 0), WAIT_OBJECT_0);
    expect("and still set", WaitForSingleObject(first, 0), WAIT_OBJECT_0);
    expect("the unrelated event", WaitForSingleObject(unrelated, 0), WAIT_TIMEOUT);

    // The event lives until its last handle is closed.
    CloseHandle(first);
    expect("one handle left", WaitForSingleObject(second, 0), WAIT_OBJECT_0);
    third := CreateEventW(null, 1, 0, name.data);

    expect("a name still in use", xx GetLastError(), ERROR_ALREADY_EXISTS);
    CloseHandle(second);
    CloseHandle(third);
    fourth := CreateEventW(null, 1, 0, name.data);

    expect("a name free again", xx GetLastError(), 0);
    expect("a new event", WaitForSingleObject(fourth, 0), WAIT_TIMEOUT);
    CloseHandle(fourth);
    CloseHandle(unrelated);
}

semaphores :: () {
    name := u16.[#char "j", #char "a", #char "i", #char "c", #char "-", #char "s", 0];
    first := CreateSemaphoreW(null, 0, 2, name.data);

    expect("a new semaphore", xx GetLastError(), 0);
    second := CreateSemaphoreW(null, 0, 2, name.data);

    expect("a semaphore's name in use", xx GetLastError(), ERROR_ALREADY_EXISTS);
    ReleaseSemaphore(first, 1, null);
    expect("released through the other handle", WaitForSingleObject(second, 0), WAIT_OBJECT_0);
    expect("and taken once", WaitForSingleObject(first, 0), WAIT_TIMEOUT);

    // Events and semaphores share one set of names.
    expect("an event of that name", xx CreateEventW(null, 1, 0, name.data), 0);
    expect("its error", xx GetLastError(), ERROR_INVALID_HANDLE);
    CloseHandle(first);
    CloseHandle(second);
}

#run {
    locks();
    events();
    semaphores();
    assert(failures == 0, "% differ", failures);
}

main :: () {}

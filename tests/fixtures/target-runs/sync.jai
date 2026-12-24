#import "Basic";
#import "POSIX";

check :: () -> bool {
    // macOS has no unnamed POSIX semaphores.
    #if OS != .MACOS {
        sem: sem_t;

        assert(sem_init(*sem, 0, 1) == 0, "sem_init");
        assert(sem_trywait(*sem) == 0, "sem_trywait");
        assert(sem_trywait(*sem) == -1 && errno() == EAGAIN, "an empty semaphore");
        deadline: timespec;

        assert(clock_gettime(cast(clockid_t) CLOCK_REALTIME, *deadline) == 0, "clock");
        assert(sem_timedwait(*sem, *deadline) == -1 && errno() == ETIMEDOUT, "sem_timedwait");
        assert(sem_post(*sem) == 0 && sem_wait(*sem) == 0, "post and wait");
        assert(sem_destroy(*sem) == 0, "sem_destroy");
    }

    attribute: pthread_mutexattr_t;

    assert(pthread_mutexattr_init(*attribute) == 0, "mutexattr init");
    assert(pthread_mutexattr_destroy(*attribute) == 0, "mutexattr destroy");

    lock: pthread_rwlock_t;

    assert(pthread_rwlock_init(*lock, null) == 0, "rwlock init");
    assert(pthread_rwlock_rdlock(*lock) == 0 && pthread_rwlock_tryrdlock(*lock) == 0, "two readers");
    assert(pthread_rwlock_trywrlock(*lock) == EBUSY, "a writer beside readers");
    assert(pthread_rwlock_unlock(*lock) == 0 && pthread_rwlock_unlock(*lock) == 0, "unlock");
    assert(pthread_rwlock_wrlock(*lock) == 0 && pthread_rwlock_unlock(*lock) == 0, "writer");

    key: pthread_key_t;
    value := 7;

    assert(pthread_key_create(*key, null) == 0, "key create");
    assert(pthread_setspecific(key, *value) == 0, "setspecific");
    assert(pthread_getspecific(key) == cast(*void) *value, "getspecific");
    assert(pthread_key_delete(key) == 0, "key delete");
    print("sync ok %\n", OS);

    return true;
}

#run check();

main :: () {
    check();
}

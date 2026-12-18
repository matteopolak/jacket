// Jobs: run a loop's iterations on every core.
//
// `parallel_for(jobs, count, batch, data, work)` splits `0..count` into batches and lets the worker
// threads and the calling thread claim them from one atomic counter until none are left; it
// returns when every batch is done. Each batch must touch only its own items, so the result does
// not depend on which thread ran it, and engine systems stay deterministic when threaded. With no
// workers (one core, wasm, or tests that ask for it) the loop runs inline, in order.

// What a job does with a batch: items `first` to `first + count - 1`.
Job_Proc :: #type (data: *void, first: s64, count: s64);

// Whether this target has threads: the browser build runs every job inline.
HAS_THREADS :: OS != .WASM;

// A pool of worker threads.
Jobs :: struct {
    #if HAS_THREADS {
        workers: [] Thread.Thread;
        wake: Thread.Semaphore;
    }
    started: bool;

    // The job being run; written before workers are woken.
    work: Job_Proc;
    data: *void;
    total: s64;
    batch: s64;

    next: s64;
    finished: s64;
    exited: s64;
    quit: bool;

    stats: Job_Stats;
}

// Counters for tests and the profiler.
Job_Stats :: struct {
    jobs: s64; // parallel_for calls
    batches: s64; // batches run, on any thread
    inline_jobs: s64; // calls that ran on the caller alone
}

// Starts `count` workers (-1: one per core but one). With 0 every job runs on the caller.
//
// ```jai
// jobs: Jobs;
// start(*jobs, 0);
// defer close(*jobs);
// sum: [100] s64;
// parallel_for(*jobs, 100, 10, sum.data, (data: *void, first: s64, count: s64) {
//     out := cast(*s64) data;
//     for first..first + count - 1 out[it] = it * 2;
// });
// assert(sum[99] == 198);
// ```
start :: (jobs: *Jobs, count: s64 = -1) -> bool {
    jobs.started = true;

    #if HAS_THREADS {
        workers := ifx count < 0 then max(get_number_of_processors() - 1, 0) else count;

        Thread.init(*jobs.wake, 0);
        jobs.workers = NewArray(workers, Thread.Thread);

        for *worker: jobs.workers {
            worker.data = jobs;

            if !Thread.thread_init(worker, worker_main, name = "engine worker") {
                jobs.workers.count = it_index;
                close(jobs);
                return false;
            }

            Thread.thread_start(worker);
        }
    }

    return true;
}

// Stops and joins the workers.
close :: (jobs: *Jobs) {
    if !jobs.started return;

    jobs.started = false;

    #if HAS_THREADS {
        jobs.quit = true;
        for jobs.workers Thread.signal(*jobs.wake);

        for *worker: jobs.workers {
            Thread.thread_is_done(worker, -1);
            Thread.thread_deinit(worker);
        }

        array_free(jobs.workers);
        jobs.workers = .[];
        Thread.destroy(*jobs.wake);
    }
}

// How many threads take part in a job, the caller included.
thread_count :: (jobs: *Jobs) -> s64 {
    return worker_count(jobs) + 1;
}

// Runs `work` over `0..count` in batches of at most `batch` items, on every thread, and waits.
parallel_for :: (jobs: *Jobs, count: s64, batch: s64, data: *void, work: Job_Proc) {
    if count <= 0 return;

    jobs.stats.jobs += 1;
    size := max(batch, 1);

    if !worker_count(jobs) || count <= size {
        jobs.stats.inline_jobs += 1;
        jobs.stats.batches += (count + size - 1) / size;

        first := 0;
        while first < count {
            n := min(size, count - first);
            work(data, first, n);
            first += n;
        }

        return;
    }

    #if HAS_THREADS run_on_workers(jobs, count, size, data, work);
}

#scope_file

worker_count :: (jobs: *Jobs) -> s64 {
    #if HAS_THREADS return jobs.workers.count;
    else return 0;
}

#if HAS_THREADS {
    Thread :: #import "Thread";

    run_on_workers :: (jobs: *Jobs, count: s64, size: s64, data: *void, work: Job_Proc) {
        jobs.work = work;
        jobs.data = data;
        jobs.total = count;
        jobs.batch = size;
        atomic_write(*jobs.next, 0);
        atomic_write(*jobs.finished, 0);
        atomic_write(*jobs.exited, 0);

        for jobs.workers Thread.signal(*jobs.wake);

        claim(jobs);

        while atomic_read(*jobs.finished) < count || atomic_read(*jobs.exited) < jobs.workers.count {
            sleep_milliseconds(0);
        }

        jobs.stats.batches += (count + size - 1) / size;
    }

}

#scope_export

// `parallel_for` for a procedure that takes one item at a time with typed data.
//
// ```jai
// jobs: Jobs;
// start(*jobs, 2);
// defer close(*jobs);
// values := int.[1, 2, 3, 4];
// for_each_parallel(*jobs, values, (v: *int) {
//     v.* *= 10;
// });
// assert(values[3] == 40);
// ```
for_each_parallel :: (jobs: *Jobs, items: [] $T, work: (item: *T), batch: s64 = 64) {
    Pack :: struct {
        items: [] T;
        work: (item: *T);
    }

    pack := Pack.{ items, work };

    parallel_for(jobs, items.count, batch, *pack, (data: *void, first: s64, count: s64) {
        p := cast(*Pack) data;
        for first..first + count - 1 p.work(*p.items[it]);
    });
}

#scope_file

#if HAS_THREADS {
    claim :: (jobs: *Jobs) {
        while true {
            first := atomic_add(*jobs.next, jobs.batch);
            if first >= jobs.total break;

            count := min(jobs.batch, jobs.total - first);

            jobs.work(jobs.data, first, count);
            atomic_add(*jobs.finished, count);
        }
    }

    worker_main :: (thread: *Thread.Thread) -> s64 {
        jobs := cast(*Jobs) thread.data;

        while true {
            Thread.wait_for(*jobs.wake, -1);
            if jobs.quit break;

            claim(jobs);
            atomic_add(*jobs.exited, 1);
        }

        return 0;
    }

}

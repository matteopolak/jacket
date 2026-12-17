// test: only(.WINDOWS, reason = "the Windows API")
#import "Basic";
W :: #import "Windows";

// The class of information a job object call reads or sets is an enum: its values are written `.ExtendedLimitInformation`.
main :: () {
    job := W.CreateJobObjectA(null, null);

    assert(job != null);
    defer W.CloseHandle(job);

    limits: W.JOBOBJECT_EXTENDED_LIMIT_INFORMATION;
    limits.BasicLimitInformation.LimitFlags = W.JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    assert(W.SetInformationJobObject(job, .ExtendedLimitInformation, *limits, size_of(type_of(limits))) != 0);

    queried: W.JOBOBJECT_EXTENDED_LIMIT_INFORMATION;

    assert(W.QueryInformationJobObject(job, .ExtendedLimitInformation, *queried, size_of(type_of(queried)), null) != 0);
    print("flags %\n", queried.BasicLimitInformation.LimitFlags);
    assert(queried.BasicLimitInformation.LimitFlags == W.JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE);
    assert(W.JobObjectExtendedLimitInformation == W.JOBOBJECTINFOCLASS.ExtendedLimitInformation);
}

// Ours: Windows binding generated from the headers and metadata
//= exit 0

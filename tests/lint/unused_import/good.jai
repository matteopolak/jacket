#import "Basic";
#import "Math";
Strings :: #import "String";
#import "Hash_Table";
#import "Thread";
#import,file "context_member.jai";
#import,file "runs_at_compile_time.jai";

// Used only by a context member.
#add_context lock: Mutex;

main :: () {
    context.log_depth += 1;

    table: Table(string, int);

    table_set(*table, "one", 1);
    print("% %\n", sqrt(2.0), Strings.trim("  x  "));

    // Only used in code for another platform: still counted.
    #if OS == .WINDOWS {
        print("%\n", Strings.to_upper_copy("windows"));
    }
}

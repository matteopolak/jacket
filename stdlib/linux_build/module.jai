#scope_file
WINDOWS_HOST :: #run,host -> bool {
    return OS == .WINDOWS;
};

#assert WINDOWS_HOST;

#load "linux-link.jai";

// The module declares nothing: the registry functions and constants are the `Windows` module's.
#import "Basic";
R :: #import "Windows_Registry";

#assert !#exists(R.RegOpenKeyExA) && !#exists(R.RegOpenKeyExW) && !#exists(R.RegGetValueA);
#assert !#exists(R.KEY_READ) && !#exists(R.REGSAM) && !#exists(R.LSTATUS) && !#exists(R.HKEY_CURRENT_USER);

main :: () {
    print("ok\n");
}

// Ours: Windows registry binding
//= stdout
//| ok
//= stderr

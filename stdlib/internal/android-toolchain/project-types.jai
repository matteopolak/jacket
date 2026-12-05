#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// The `android:screenOrientation` of the activity. Each value is the attribute's own number plus one, so
// that zero means unspecified.
Tc_Android_Screen_Orientation :: enum s32 {
    UNSPECIFIED :: 0;
    LANDSCAPE :: 1;
    PORTRAIT :: 2;
    USER :: 3;
    BEHIND :: 4;
    SENSOR :: 5;
    NOSENSOR :: 6;
    SENSOR_LANDSCAPE :: 7;
    SENSOR_PORTRAIT :: 8;
    REVERSE_LANDSCAPE :: 9;
    REVERSE_PORTRAIT :: 10;
    FULL_SENSOR :: 11;
    USER_LANDSCAPE :: 12;
    USER_PORTRAIT :: 13;
    FULL_USER :: 14;
    LOCKED :: 15;
}

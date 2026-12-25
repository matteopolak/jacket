/* A stream's hold on COM leaves the apartment of the thread that gives it back alone, and lasts after
   the thread that took it has ended. No audio device is involved. */
#include "../../../internal/audio/native/output.c"

#define CHECK(condition) do { if (!(condition)) { fprintf(stderr, "COM check failed at line %d\n", __LINE__); return 1; } } while (0)

static CO_MTA_USAGE_COOKIE usage;

static DWORD WINAPI open_thread(LPVOID unused) {
    (void)unused;
    return com_hold(&usage) ? 1 : 0;
}

/* A thread of the program with an apartment of its own, on which the stream is closed. */
static DWORD WINAPI close_thread(LPVOID unused) {
    (void)unused;
    CHECK(CoInitializeEx(NULL, COINIT_APARTMENTTHREADED) == S_OK);
    com_release(usage);
    CHECK(CoInitializeEx(NULL, COINIT_APARTMENTTHREADED) == S_FALSE);
    CoUninitialize();
    CoUninitialize();
    return 0;
}

/* The test above holds nothing when this is called; a thread that never set COM up can use it. */
static DWORD WINAPI plain_thread(LPVOID unused) {
    (void)unused;
    IMMDeviceEnumerator *enumerator = NULL;
    CHECK(SUCCEEDED(CoCreateInstance(&audio_clsid_enumerator, NULL, CLSCTX_ALL, &audio_iid_enumerator, (void **)&enumerator)));
    IMMDeviceEnumerator_Release(enumerator);
    return 0;
}

static int on_a_thread(LPTHREAD_START_ROUTINE routine) {
    DWORD code = 1;
    HANDLE thread = CreateThread(NULL, 0, routine, NULL, 0, NULL);
    CHECK(thread);
    CHECK(WaitForSingleObject(thread, 10000) == WAIT_OBJECT_0);
    CHECK(GetExitCodeThread(thread, &code));
    CloseHandle(thread);
    return (int)code;
}

int main(void) {
    CHECK(!on_a_thread(open_thread));
    CHECK(!on_a_thread(plain_thread));
    CHECK(!on_a_thread(close_thread));
    puts("ok");
    return 0;
}

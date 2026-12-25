/* Independently authored output ownership adapter against public OS audio SDKs.
 * No Jai callback enters a native audio thread. The producer is serialized by
 * Sound_Player; OS callbacks only publish slot availability and byte counts.
 *
 * Backends: WASAPI on Windows, an AudioQueue on macOS, and on Linux PulseAudio (which PipeWire
 * also serves) when its client library loads and a server answers, else ALSA. */
#define _POSIX_C_SOURCE 200809L
/* CoIncrementMTAUsage is Windows 8's, and llvm-mingw's headers declare Windows 7 unless told. */
#if defined(_WIN32) && (!defined(_WIN32_WINNT) || _WIN32_WINNT < 0x0602)
#undef _WIN32_WINNT
#define _WIN32_WINNT 0x0602
#endif
#include <stdint.h>
#include <time.h>
#include <stdlib.h>
#include <string.h>
#include <stdatomic.h>
#include <stddef.h>
#include <stdio.h>
#define JAI_AUDIO_BUILD 1
#include "output.h"
#include "routing.h"

#if defined(__ANDROID__)
#error Android requires a distinct AAudio backend; it is not an ALSA target
#elif !defined(_WIN32) && !defined(__APPLE__) && !defined(__linux__)
#error Unsupported native audio SDK target
#endif

#if defined(_WIN32)
#define COBJMACROS
#include <windows.h>
#include <mmsystem.h>
#include <mmreg.h>
#include <mmdeviceapi.h>
#include <audioclient.h>
#include <propsys.h>
#include <combaseapi.h>
#elif defined(__APPLE__)
#include <AudioToolbox/AudioToolbox.h>
#include <CoreAudio/CoreAudio.h>
#else
#include <alsa/asoundlib.h>
#include <errno.h>
#include <dlfcn.h>
#include <pthread.h>
#include <pulse/pulseaudio.h>
#endif

enum { SLOT_COUNT = 8, SLOT_BYTES = 96000 };

#if defined(_WIN32)
/* The public interface and class identifiers, spelled out so the file builds against either the
   Windows SDK or MinGW-w64 without one translation unit owning their definitions. */
static const GUID audio_clsid_enumerator = {0xbcde0395, 0xe52f, 0x467c, {0x8e, 0x3d, 0xc4, 0x57, 0x92, 0x91, 0x69, 0x2e}};
static const GUID audio_iid_enumerator = {0xa95664d2, 0x9614, 0x4f35, {0xa7, 0x46, 0xde, 0x8d, 0xb6, 0x36, 0x17, 0xe6}};
static const GUID audio_iid_client = {0x1cb9ad4c, 0xdbfa, 0x4c32, {0xb1, 0x78, 0xc2, 0xf5, 0x68, 0xa7, 0x03, 0xb2}};
static const GUID audio_iid_render = {0xf294acfc, 0x3146, 0x4483, {0xa7, 0xbf, 0xad, 0xdc, 0xa7, 0xc2, 0x60, 0xe2}};
static const GUID audio_subtype_pcm = {0x00000001, 0x0000, 0x0010, {0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71}};
static const PROPERTYKEY audio_friendly_name = {{0xa45c254e, 0xdf1c, 0x4efd, {0x80, 0x20, 0x67, 0xd1, 0x46, 0xa8, 0x50, 0xe0}}, 14};
#ifndef AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
#define AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM 0x80000000
#endif
#ifndef AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY
#define AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY 0x08000000
#endif
/* The shared-mode buffer asked for, in 100-nanosecond units: one second. */
enum { WASAPI_BUFFER_DURATION = 10000000 };
#elif !defined(__APPLE__)
/* A PulseAudio playback stream and the threaded main loop that services it. */
typedef struct Pulse {
    pa_threaded_mainloop *loop;
    pa_context *context;
    pa_stream *stream;
    uint32_t target_bytes;
    /* While corked the server's clock stands still but its reports keep moving: what was queued
       when the cork took effect, reported until playback resumes. */
    int frozen;
    int64_t frozen_bytes;
    int channels, rate;
} Pulse;
#endif

struct AudioOutput {
    int rate, channels, started, paused, last_error;
    _Atomic int64_t queued;
    unsigned channel_order[8];
#if defined(_WIN32)
    IAudioClient *client;
    IAudioRenderClient *render;
    UINT32 buffer_frames;
    /* The default endpoint the stream opened on; a different default means the device changed. */
    WCHAR *endpoint;
    /* Keeps the multithreaded apartment alive while the stream is open; null when none was taken. */
    CO_MTA_USAGE_COOKIE com_usage;
    /* The timer period begun at open, so the producer's short sleeps are short; 0 for none. */
    UINT timer_period;
#elif defined(__APPLE__)
    AudioQueueRef queue;
    AudioQueueBufferRef buffers[SLOT_COUNT];
    _Atomic int occupied[SLOT_COUNT];
    AudioDeviceID default_device;
    /* Frames submitted since the device opened, and the queue time (in frames) at which all
       frames before the latest empty-queue submit had been played: what is left to play is
       the submitted total less the queue time since that point. Producer thread only. */
    int64_t submitted_frames, played_origin;
#else
    Pulse *pulse; /* set when PulseAudio plays the stream; `pcm` is null then */
    snd_pcm_t *pcm;
    uint8_t mapped[SLOT_BYTES];
#endif
};

#if defined(__APPLE__)
extern int audio_output_process_active(void);
#elif defined(_WIN32)
static BOOL CALLBACK visible_process_window(HWND window, LPARAM opaque) {
    DWORD process = 0;
    GetWindowThreadProcessId(window, &process);
    if (process == GetCurrentProcessId() && IsWindowVisible(window) && !GetWindow(window, GW_OWNER)) {
        *(int *)opaque = 1;
        return FALSE;
    }
    return TRUE;
}
JAI_AUDIO_API int audio_output_process_active(void) {
    static _Atomic int has_owned_window;
    int owns_window = 0;
    EnumWindows(visible_process_window, (LPARAM)&owns_window);
    if (owns_window) atomic_store(&has_owned_window, 1);
    if (!atomic_load(&has_owned_window)) return 1; /* CLI/headless process has no window focus. */
    DWORD process = 0;
    HWND window = GetForegroundWindow();
    if (window) GetWindowThreadProcessId(window, &process);
    return process == GetCurrentProcessId();
}
#else
JAI_AUDIO_API int audio_output_process_active(void) { return 1; } /* Linux audio has no window API. */
#endif

#if defined(_WIN32)
/* Joins this thread to COM for the calls that follow. Returns 1 when the caller must undo it with
   CoUninitialize, 0 when COM was already set up another way, and -1 on failure. */
static int com_enter(void) {
    HRESULT result = CoInitializeEx(NULL, COINIT_MULTITHREADED);
    if (result == S_OK || result == S_FALSE) return 1;
    return result == RPC_E_CHANGED_MODE ? 0 : -1;
}

/* COM for as long as a stream is open. CoInitialize counts per thread, and a stream is opened, polled
   and closed on whichever thread is producing then, so the stream holds the process's multithreaded
   apartment instead, which any thread may give back. Returns -1 on failure. */
static int com_hold(CO_MTA_USAGE_COOKIE *usage) {
    *usage = NULL;
    return FAILED(CoIncrementMTAUsage(usage)) ? -1 : 0;
}

static void com_release(CO_MTA_USAGE_COOKIE usage) {
    if (usage) CoDecrementMTAUsage(usage);
}

/* The default render endpoint, or null with `*error` set. Windows keeps a default per role; a machine
   whose only active output is the communications default (a headset, a virtual device) has none for
   the console and multimedia roles, so each role is tried in turn and the first that has one wins. */
static IMMDevice *default_endpoint(int *error) {
    IMMDeviceEnumerator *enumerator = NULL;
    IMMDevice *device = NULL;
    HRESULT result = CoCreateInstance(&audio_clsid_enumerator, NULL, CLSCTX_ALL, &audio_iid_enumerator, (void **)&enumerator);
    static const ERole roles[] = {eConsole, eMultimedia, eCommunications};
    if (SUCCEEDED(result)) {
        for (int i = 0; i < 3; ++i) {
            result = IMMDeviceEnumerator_GetDefaultAudioEndpoint(enumerator, eRender, roles[i], &device);
            if (SUCCEEDED(result) || result != HRESULT_FROM_WIN32(ERROR_NOT_FOUND)) break;
        }
    }
    if (enumerator) IMMDeviceEnumerator_Release(enumerator);
    *error = SUCCEEDED(result) ? 0 : (int)result;
    return SUCCEEDED(result) ? device : NULL;
}

/* Whether the default render endpoint is still the one `output` opened on. */
static int same_endpoint(AudioOutput *output) {
    int error = 0;
    IMMDevice *device = default_endpoint(&error);
    if (!device) return 0;
    WCHAR *id = NULL;
    int same = SUCCEEDED(IMMDevice_GetId(device, &id)) && output->endpoint && !wcscmp(id, output->endpoint);
    if (id) CoTaskMemFree(id);
    IMMDevice_Release(device);
    return same;
}
#elif !defined(__APPLE__)
/* The PulseAudio client calls, loaded at run time so machines without the library still play
   through ALSA. */
static struct {
    int loaded;
    __typeof__(pa_threaded_mainloop_new) *threaded_mainloop_new;
    __typeof__(pa_threaded_mainloop_free) *threaded_mainloop_free;
    __typeof__(pa_threaded_mainloop_start) *threaded_mainloop_start;
    __typeof__(pa_threaded_mainloop_stop) *threaded_mainloop_stop;
    __typeof__(pa_threaded_mainloop_lock) *threaded_mainloop_lock;
    __typeof__(pa_threaded_mainloop_unlock) *threaded_mainloop_unlock;
    __typeof__(pa_threaded_mainloop_wait) *threaded_mainloop_wait;
    __typeof__(pa_threaded_mainloop_signal) *threaded_mainloop_signal;
    __typeof__(pa_threaded_mainloop_get_api) *threaded_mainloop_get_api;
    __typeof__(pa_context_new) *context_new;
    __typeof__(pa_context_unref) *context_unref;
    __typeof__(pa_context_connect) *context_connect;
    __typeof__(pa_context_disconnect) *context_disconnect;
    __typeof__(pa_context_get_state) *context_get_state;
    __typeof__(pa_context_set_state_callback) *context_set_state_callback;
    __typeof__(pa_stream_new) *stream_new;
    __typeof__(pa_stream_unref) *stream_unref;
    __typeof__(pa_stream_connect_playback) *stream_connect_playback;
    __typeof__(pa_stream_disconnect) *stream_disconnect;
    __typeof__(pa_stream_get_state) *stream_get_state;
    __typeof__(pa_stream_set_state_callback) *stream_set_state_callback;
    __typeof__(pa_stream_write) *stream_write;
    __typeof__(pa_stream_get_latency) *stream_get_latency;
    __typeof__(pa_stream_get_timing_info) *stream_get_timing_info;
    __typeof__(pa_stream_cork) *stream_cork;
    __typeof__(pa_stream_flush) *stream_flush;
    __typeof__(pa_stream_get_buffer_attr) *stream_get_buffer_attr;
    __typeof__(pa_stream_update_timing_info) *stream_update_timing_info;
    __typeof__(pa_operation_get_state) *operation_get_state;
    __typeof__(pa_operation_unref) *operation_unref;
} pa;
static pthread_once_t pulse_once = PTHREAD_ONCE_INIT;

static void pulse_load(void) {
    void *library = dlopen("libpulse.so.0", RTLD_NOW | RTLD_LOCAL);
    if (!library) return;
    int missing = 0;
#define PULSE_SYMBOL(field, symbol) \
    do { void *found = dlsym(library, #symbol); memcpy(&pa.field, &found, sizeof(found)); missing |= found == NULL; } while (0)
    PULSE_SYMBOL(threaded_mainloop_new, pa_threaded_mainloop_new);
    PULSE_SYMBOL(threaded_mainloop_free, pa_threaded_mainloop_free);
    PULSE_SYMBOL(threaded_mainloop_start, pa_threaded_mainloop_start);
    PULSE_SYMBOL(threaded_mainloop_stop, pa_threaded_mainloop_stop);
    PULSE_SYMBOL(threaded_mainloop_lock, pa_threaded_mainloop_lock);
    PULSE_SYMBOL(threaded_mainloop_unlock, pa_threaded_mainloop_unlock);
    PULSE_SYMBOL(threaded_mainloop_wait, pa_threaded_mainloop_wait);
    PULSE_SYMBOL(threaded_mainloop_signal, pa_threaded_mainloop_signal);
    PULSE_SYMBOL(threaded_mainloop_get_api, pa_threaded_mainloop_get_api);
    PULSE_SYMBOL(context_new, pa_context_new);
    PULSE_SYMBOL(context_unref, pa_context_unref);
    PULSE_SYMBOL(context_connect, pa_context_connect);
    PULSE_SYMBOL(context_disconnect, pa_context_disconnect);
    PULSE_SYMBOL(context_get_state, pa_context_get_state);
    PULSE_SYMBOL(context_set_state_callback, pa_context_set_state_callback);
    PULSE_SYMBOL(stream_new, pa_stream_new);
    PULSE_SYMBOL(stream_unref, pa_stream_unref);
    PULSE_SYMBOL(stream_connect_playback, pa_stream_connect_playback);
    PULSE_SYMBOL(stream_disconnect, pa_stream_disconnect);
    PULSE_SYMBOL(stream_get_state, pa_stream_get_state);
    PULSE_SYMBOL(stream_set_state_callback, pa_stream_set_state_callback);
    PULSE_SYMBOL(stream_write, pa_stream_write);
    PULSE_SYMBOL(stream_get_latency, pa_stream_get_latency);
    PULSE_SYMBOL(stream_get_timing_info, pa_stream_get_timing_info);
    PULSE_SYMBOL(stream_cork, pa_stream_cork);
    PULSE_SYMBOL(stream_flush, pa_stream_flush);
    PULSE_SYMBOL(stream_get_buffer_attr, pa_stream_get_buffer_attr);
    PULSE_SYMBOL(stream_update_timing_info, pa_stream_update_timing_info);
    PULSE_SYMBOL(operation_get_state, pa_operation_get_state);
    PULSE_SYMBOL(operation_unref, pa_operation_unref);
#undef PULSE_SYMBOL
    if (missing) dlclose(library);
    else pa.loaded = 1;
}

static void pulse_context_changed(pa_context *context, void *loop) {
    (void)context;
    pa.threaded_mainloop_signal(loop, 0);
}

static void pulse_stream_changed(pa_stream *stream, void *loop) {
    (void)stream;
    pa.threaded_mainloop_signal(loop, 0);
}

static void pulse_operation_done(pa_stream *stream, int success, void *loop) {
    (void)stream;
    (void)success;
    pa.threaded_mainloop_signal(loop, 0);
}

static int pulse_ready(Pulse *pulse) {
    return pa.context_get_state(pulse->context) == PA_CONTEXT_READY &&
           pa.stream_get_state(pulse->stream) == PA_STREAM_READY;
}

/* Waits, with the loop locked, until the server has carried out `operation`. */
static int pulse_finish(Pulse *pulse, pa_operation *operation) {
    if (!operation) return -EIO;
    while (pa.operation_get_state(operation) == PA_OPERATION_RUNNING && pulse_ready(pulse))
        pa.threaded_mainloop_wait(pulse->loop);
    int done = pa.operation_get_state(operation) == PA_OPERATION_DONE;
    pa.operation_unref(operation);
    return done ? 0 : -EIO;
}

/* Bytes written that the server has not yet handed to the device, with the loop locked. The
   device's own latency is left out: a sink with a long one (Bluetooth) would otherwise always look
   full. */
static int64_t pulse_queued(Pulse *pulse) {
    if (pulse->frozen) return pulse->frozen_bytes;
    if (!pulse_ready(pulse)) return -ENODEV;
    pa_usec_t latency = 0;
    int negative = 0;
    if (pa.stream_get_latency(pulse->stream, &latency, &negative) != 0 || negative) return 0;
    const pa_timing_info *timing = pa.stream_get_timing_info(pulse->stream);
    pa_usec_t device = timing ? timing->sink_usec : 0;
    pa_usec_t queued = latency > device ? latency - device : 0;
    return (int64_t)(queued * (pa_usec_t)pulse->rate / 1000000) * pulse->channels * 2;
}

static int pulse_cork(Pulse *pulse, int cork) {
    pa.threaded_mainloop_lock(pulse->loop);
    if (!cork) pulse->frozen = 0;
    int result = pulse_finish(pulse, pa.stream_cork(pulse->stream, cork, pulse_operation_done, pulse->loop));
    if (!result && cork) {
        /* Read the queue once the server's report reflects the cork, then hold it. */
        result = pulse_finish(pulse, pa.stream_update_timing_info(pulse->stream, pulse_operation_done, pulse->loop));
        int64_t queued = pulse_queued(pulse);
        if (!result && queued >= 0) {
            pulse->frozen_bytes = queued;
            pulse->frozen = 1;
        }
    }
    pa.threaded_mainloop_unlock(pulse->loop);
    return result;
}

static void pulse_close(Pulse *pulse) {
    if (pulse->loop) pa.threaded_mainloop_stop(pulse->loop);
    if (pulse->stream) {
        pa.stream_disconnect(pulse->stream);
        pa.stream_unref(pulse->stream);
    }
    if (pulse->context) {
        pa.context_disconnect(pulse->context);
        pa.context_unref(pulse->context);
    }
    if (pulse->loop) pa.threaded_mainloop_free(pulse->loop);
    free(pulse);
}

/* Opens a corked playback stream on the default PulseAudio server, or returns null. Channels are
   placed in the logical order Sound_Player writes, so nothing is reordered. */
static Pulse *pulse_open(int rate, int channels) {
    pthread_once(&pulse_once, pulse_load);
    if (!pa.loaded) return NULL;
    Pulse *pulse = calloc(1, sizeof(*pulse));
    if (!pulse) return NULL;
    pulse->rate = rate;
    pulse->channels = channels;
    pulse->loop = pa.threaded_mainloop_new();
    if (!pulse->loop) { pulse_close(pulse); return NULL; }
    pulse->context = pa.context_new(pa.threaded_mainloop_get_api(pulse->loop), "Jai audio");
    if (!pulse->context) { pulse_close(pulse); return NULL; }
    pa.context_set_state_callback(pulse->context, pulse_context_changed, pulse->loop);
    if (pa.context_connect(pulse->context, NULL, PA_CONTEXT_NOAUTOSPAWN, NULL) < 0 ||
        pa.threaded_mainloop_start(pulse->loop) < 0) {
        pulse_close(pulse);
        return NULL;
    }

    pa.threaded_mainloop_lock(pulse->loop);
    pa_context_state_t state;
    while ((state = pa.context_get_state(pulse->context)) != PA_CONTEXT_READY && PA_CONTEXT_IS_GOOD(state))
        pa.threaded_mainloop_wait(pulse->loop);

    int ok = state == PA_CONTEXT_READY;
    if (ok) {
        const pa_channel_position_t positions[8] = {
            PA_CHANNEL_POSITION_FRONT_LEFT, PA_CHANNEL_POSITION_FRONT_RIGHT,
            PA_CHANNEL_POSITION_FRONT_CENTER, PA_CHANNEL_POSITION_LFE,
            PA_CHANNEL_POSITION_REAR_LEFT, PA_CHANNEL_POSITION_REAR_RIGHT,
            PA_CHANNEL_POSITION_SIDE_LEFT, PA_CHANNEL_POSITION_SIDE_RIGHT};
        pa_sample_spec spec = {PA_SAMPLE_S16LE, (uint32_t)rate, (uint8_t)channels};
        pa_channel_map map;
        memset(&map, 0, sizeof(map));
        map.channels = (uint8_t)channels;
        if (channels == 1) map.map[0] = PA_CHANNEL_POSITION_MONO;
        else for (int c = 0; c < channels; ++c) map.map[c] = positions[c];
        pulse->stream = pa.stream_new(pulse->context, "Jai audio", &spec, &map);
        ok = pulse->stream != NULL;
    }
    if (ok) {
        /* A tenth of a second of stream buffer, refilled in hundredths; the server adapts the
           device's own latency to it. Playback starts with the first write, never after a
           prebuffer, so a short sound is heard at once. */
        uint32_t frame = (uint32_t)channels * 2;
        pa_buffer_attr attributes;
        attributes.maxlength = (uint32_t)-1;
        attributes.tlength = (uint32_t)rate / 10 * frame;
        attributes.prebuf = 0;
        attributes.minreq = (uint32_t)rate / 100 * frame;
        attributes.fragsize = (uint32_t)-1;
        pa.stream_set_state_callback(pulse->stream, pulse_stream_changed, pulse->loop);
        pa_stream_flags_t flags = PA_STREAM_START_CORKED | PA_STREAM_INTERPOLATE_TIMING |
                                  PA_STREAM_AUTO_TIMING_UPDATE | PA_STREAM_ADJUST_LATENCY;
        ok = pa.stream_connect_playback(pulse->stream, NULL, &attributes, flags, NULL, NULL) == 0;
    }
    if (ok) {
        pa_stream_state_t stream_state;
        while ((stream_state = pa.stream_get_state(pulse->stream)) != PA_STREAM_READY && PA_STREAM_IS_GOOD(stream_state))
            pa.threaded_mainloop_wait(pulse->loop);
        ok = stream_state == PA_STREAM_READY;
    }
    if (ok) {
        const pa_buffer_attr *granted = pa.stream_get_buffer_attr(pulse->stream);
        pulse->target_bytes = granted ? granted->tlength : 0;
        ok = pulse->target_bytes > 0;
    }
    pa.threaded_mainloop_unlock(pulse->loop);
    if (!ok) { pulse_close(pulse); return NULL; }
    return pulse;
}

static int64_t pulse_buffered(Pulse *pulse) {
    pa.threaded_mainloop_lock(pulse->loop);
    int64_t bytes = pulse_queued(pulse);
    pa.threaded_mainloop_unlock(pulse->loop);
    return bytes;
}
#endif

JAI_AUDIO_API int audio_output_last_error(AudioOutput *output) { return output ? output->last_error : -1; }

JAI_AUDIO_API int audio_output_set_active(AudioOutput *output, int active) {
    if (!output) return -1;
    int paused = !active;
    if (output->paused == paused) return 0;
    int result = 0;
#if defined(__APPLE__)
    result = (int)(paused ? AudioQueuePause(output->queue) : AudioQueueStart(output->queue, NULL));
#elif defined(_WIN32)
    if (paused) result = (int)IAudioClient_Stop(output->client);
    else if (output->started) result = (int)IAudioClient_Start(output->client);
    if (result == (int)S_FALSE || result == (int)AUDCLNT_E_NOT_STOPPED) result = 0;
#else
    if (output->pulse) {
        if (paused || output->started) result = pulse_cork(output->pulse, paused);
    } else if (snd_pcm_state(output->pcm) != SND_PCM_STATE_PREPARED) {
        /* A prepared stream has nothing playing to pause; the next submit starts it if active. */
        result = snd_pcm_pause(output->pcm, paused);
    }
#endif
    if (!result) output->paused = paused;
    else output->last_error = result;
    return result;
}

/* 0 ready, 1 intentionally paused/retry later, 2 device needs reopening.
 * Called by the serialized producer, never by an OS callback. */
JAI_AUDIO_API int audio_output_poll(AudioOutput *output, int allow_background) {
    if (!output) return 2;
    if (audio_output_set_active(output, allow_background || audio_output_process_active())) return 2;
#if defined(__APPLE__)
    AudioObjectPropertyAddress address = {kAudioHardwarePropertyDefaultOutputDevice,
                                         kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain};
    AudioDeviceID device = kAudioObjectUnknown;
    UInt32 size = sizeof(device);
    int result = (int)AudioObjectGetPropertyData(kAudioObjectSystemObject, &address, 0, NULL, &size, &device);
    if (result || device == kAudioObjectUnknown || device != output->default_device) {
        output->last_error = result ? result : -3;
        return 2;
    }
    if (output->started && !output->paused && atomic_load(&output->queued) > 0) {
        UInt32 running = 0;
        size = sizeof(running);
        result = (int)AudioQueueGetProperty(output->queue, kAudioQueueProperty_IsRunning, &running, &size);
        if (!result && !running) result = (int)AudioQueueStart(output->queue, NULL);
        if (result) { output->last_error = result; return 2; }
    }
#elif defined(_WIN32)
    UINT32 padding = 0;
    HRESULT result = IAudioClient_GetCurrentPadding(output->client, &padding);
    if (FAILED(result)) { output->last_error = (int)result; return 2; }
    if (!same_endpoint(output)) { output->last_error = -3; return 2; }
#else
    if (output->pulse) {
        pa.threaded_mainloop_lock(output->pulse->loop);
        int ready = pulse_ready(output->pulse);
        pa.threaded_mainloop_unlock(output->pulse->loop);
        if (!ready) { output->last_error = -ENODEV; return 2; }
        return output->paused ? 1 : 0;
    }
    snd_pcm_state_t state = snd_pcm_state(output->pcm);
    int result = 0;
    if (state == SND_PCM_STATE_DISCONNECTED) { output->last_error = -ENODEV; return 2; }
    if (state == SND_PCM_STATE_SUSPENDED) {
        result = snd_pcm_resume(output->pcm);
        if (result == -EAGAIN) return 1;
        if (result < 0) result = snd_pcm_prepare(output->pcm);
    } else if (state == SND_PCM_STATE_XRUN) result = snd_pcm_prepare(output->pcm);
    if (result < 0) { output->last_error = result; return 2; }
#endif
    return output->paused ? 1 : 0;
}

JAI_AUDIO_API int audio_output_rate(AudioOutput *output) { return output ? output->rate : 0; }
JAI_AUDIO_API int audio_output_channels(AudioOutput *output) { return output ? output->channels : 0; }
JAI_AUDIO_API int64_t audio_output_capacity(AudioOutput *output) {
    if (!output) return -1;
#if defined(_WIN32)
    return (int64_t)output->buffer_frames * output->channels * 2;
#elif defined(__APPLE__)
    return (int64_t)SLOT_COUNT * SLOT_BYTES;
#else
    if (output->pulse) return output->pulse->target_bytes;
    snd_pcm_uframes_t frames = 0, period = 0;
    int result = snd_pcm_get_params(output->pcm, &frames, &period);
    return result < 0 ? result : (int64_t)frames * output->channels * 2;
#endif
}

JAI_AUDIO_API int audio_output_preferred_channels(void) {
#if defined(_WIN32)
    /* UCRT supplies a private copy. An acquisition error must not silently
       select the default device configuration. */
    char *requested = NULL;
    if (_dupenv_s(&requested, NULL, "JAI_AUDIO_CHANNELS")) return -1;
#else
    const char *requested = getenv("JAI_AUDIO_CHANNELS");
#endif
    int channels_requested = 0;
    if (requested && *requested) {
        channels_requested = !strcmp(requested, "2") ? 2 :
                             !strcmp(requested, "6") ? 6 :
                             !strcmp(requested, "8") ? 8 : -1;
    }
#if defined(_WIN32)
    free(requested);
#endif
    if (channels_requested) return channels_requested;
#if defined(__APPLE__)
    AudioObjectPropertyAddress address = {kAudioHardwarePropertyDefaultOutputDevice,
                                         kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain};
    AudioDeviceID device = kAudioObjectUnknown;
    UInt32 size = sizeof(device);
    if (AudioObjectGetPropertyData(kAudioObjectSystemObject, &address, 0, NULL, &size, &device)) return 2;
    address = (AudioObjectPropertyAddress){kAudioDevicePropertyStreamConfiguration,
                                          kAudioDevicePropertyScopeOutput, kAudioObjectPropertyElementMain};
    if (AudioObjectGetPropertyDataSize(device, &address, 0, NULL, &size)) return 2;
    AudioBufferList *buffers = malloc(size ? size : 1);
    if (!buffers) return -1;
    int channels = 0;
    if (!AudioObjectGetPropertyData(device, &address, 0, NULL, &size, buffers))
        for (UInt32 i = 0; i < buffers->mNumberBuffers; ++i) channels += (int)buffers->mBuffers[i].mNumberChannels;
    free(buffers);
    if (channels == 6 || channels == 8) return channels;
#elif defined(_WIN32)
    int com = com_enter();
    if (com < 0) return 2;
    int error = 0, channels = 2;
    IMMDevice *device = default_endpoint(&error);
    IAudioClient *client = NULL;
    if (device && SUCCEEDED(IMMDevice_Activate(device, &audio_iid_client, CLSCTX_ALL, NULL, (void **)&client))) {
        WAVEFORMATEX *mix = NULL;
        if (SUCCEEDED(IAudioClient_GetMixFormat(client, &mix)) && mix) {
            if (mix->nChannels == 6 || mix->nChannels == 8) channels = mix->nChannels;
            CoTaskMemFree(mix);
        }
        IAudioClient_Release(client);
    }
    if (device) IMMDevice_Release(device);
    if (com > 0) CoUninitialize();
    return channels;
#endif
    return 2;
}

JAI_AUDIO_API double audio_output_clock(void) {
#if defined(_WIN32)
    LARGE_INTEGER ticks, frequency;
    if (!QueryPerformanceFrequency(&frequency) || !QueryPerformanceCounter(&ticks)) return -1;
    return (double)ticks.QuadPart / (double)frequency.QuadPart;
#else
    struct timespec time;
    if (clock_gettime(CLOCK_MONOTONIC, &time)) return -1;
    return (double)time.tv_sec + (double)time.tv_nsec / 1000000000.0;
#endif
}

#if defined(__APPLE__)
static void completed(void *opaque, AudioQueueRef queue, AudioQueueBufferRef buffer) {
    (void)queue;
    AudioOutput *output = opaque;
    for (int i = 0; i < SLOT_COUNT; ++i) {
        if (output->buffers[i] == buffer) {
            atomic_fetch_sub(&output->queued, buffer->mAudioDataByteSize);
            atomic_store(&output->occupied[i], 0);
            return;
        }
    }
}
#endif

JAI_AUDIO_API int audio_output_close(AudioOutput *output) {
    if (!output) return 0;
    int error = 0;
#if defined(_WIN32)
    /* Releasing the interfaces stops the stream; none of it can fail or keep our memory. */
    if (output->client) IAudioClient_Stop(output->client);
    if (output->render) IAudioRenderClient_Release(output->render);
    if (output->client) IAudioClient_Release(output->client);
    if (output->endpoint) CoTaskMemFree(output->endpoint);
    com_release(output->com_usage);
    if (output->timer_period) timeEndPeriod(output->timer_period);
#elif defined(__APPLE__)
    if (output->queue) error = (int)AudioQueueDispose(output->queue, true);
    if (error) return error; /* Do not free callback state after failed disposal. */
#else
    if (output->pulse) {
        pulse_close(output->pulse);
        output->pulse = NULL;
    }
    if (output->pcm) {
        error = snd_pcm_close(output->pcm);
        /* ALSA consumes the PCM even when cleanup reports an error. Retain
           only our wrapper for retry; never reuse a consumed PCM pointer. */
        output->pcm = NULL;
    }
    if (error) return error;
#endif
    free(output);
    return error;
}

JAI_AUDIO_API AudioOutput *audio_output_open(int rate, int channels, int *error) {
    *error = 0;
    if (rate <= 0 || channels <= 0 || channels > 8) { *error = -1; return NULL; }
    AudioOutput *output = calloc(1, sizeof(*output));
    if (!output) { *error = -2; return NULL; }
    output->rate = rate;
    output->channels = channels;
    atomic_init(&output->queued, 0);
    for (int c = 0; c < channels; ++c) output->channel_order[c] = (unsigned)c;
#if defined(__APPLE__)
    for (int i = 0; i < SLOT_COUNT; ++i) atomic_init(&output->occupied[i], 0);
#endif
#if defined(_WIN32)
    if (com_hold(&output->com_usage)) *error = -4;
    IMMDevice *device = *error ? NULL : default_endpoint(error);
    if (device && FAILED(IMMDevice_GetId(device, &output->endpoint))) output->endpoint = NULL;
    if (device) {
        HRESULT result = IMMDevice_Activate(device, &audio_iid_client, CLSCTX_ALL, NULL, (void **)&output->client);
        IMMDevice_Release(device);
        if (FAILED(result)) *error = (int)result;
    }
    if (!*error) {
        /* The shared engine converts this to its mix format, rate included. */
        WAVEFORMATEXTENSIBLE format;
        memset(&format, 0, sizeof(format));
        format.Format.wFormatTag = WAVE_FORMAT_EXTENSIBLE;
        format.Format.nChannels = (WORD)channels;
        format.Format.nSamplesPerSec = (DWORD)rate;
        format.Format.wBitsPerSample = 16;
        format.Format.nBlockAlign = (WORD)(channels * 2);
        format.Format.nAvgBytesPerSec = (DWORD)(rate * channels * 2);
        format.Format.cbSize = 22;
        format.Samples.wValidBitsPerSample = 16;
        format.dwChannelMask = channels == 1 ? 0x4 : channels == 6 ? 0x3f : channels == 8 ? 0x63f : 0x3;
        format.SubFormat = audio_subtype_pcm;
        HRESULT result = IAudioClient_Initialize(output->client, AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            WASAPI_BUFFER_DURATION, 0, &format.Format, NULL);
        if (SUCCEEDED(result)) result = IAudioClient_GetBufferSize(output->client, &output->buffer_frames);
        if (SUCCEEDED(result)) result = IAudioClient_GetService(output->client, &audio_iid_render, (void **)&output->render);
        if (FAILED(result)) *error = (int)result;
    }
    /* Sleep rounds up to the timer period (15.6 ms by default), longer than the
       few milliseconds of audio queued ahead. Ask for the finest period the
       system supports while the device is open. */
    TIMECAPS timer;
    if (!*error && timeGetDevCaps(&timer, sizeof(timer)) == TIMERR_NOERROR &&
        timeBeginPeriod(timer.wPeriodMin) == TIMERR_NOERROR)
        output->timer_period = timer.wPeriodMin;
#elif defined(__APPLE__)
    AudioObjectPropertyAddress address = {kAudioHardwarePropertyDefaultOutputDevice,
                                         kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain};
    AudioDeviceID device = kAudioObjectUnknown;
    UInt32 size = sizeof(device);
    *error = (int)AudioObjectGetPropertyData(kAudioObjectSystemObject, &address, 0, NULL, &size, &device);
    if (!*error && device == kAudioObjectUnknown) *error = -3;
    output->default_device = device;
    AudioStreamBasicDescription format = {0};
    format.mSampleRate = rate;
    format.mFormatID = kAudioFormatLinearPCM;
    format.mFormatFlags = kLinearPCMFormatFlagIsSignedInteger | kLinearPCMFormatFlagIsPacked;
    format.mBytesPerPacket = (UInt32)(channels * 2);
    format.mFramesPerPacket = 1;
    format.mBytesPerFrame = (UInt32)(channels * 2);
    format.mChannelsPerFrame = (UInt32)channels;
    format.mBitsPerChannel = 16;
    if (!*error) *error = (int)AudioQueueNewOutput(&format, completed, output, NULL, NULL, 0, &output->queue);
    if (!*error && channels > 2) {
        UInt32 layout_size = (UInt32)(offsetof(AudioChannelLayout, mChannelDescriptions)
                                     + (size_t)channels * sizeof(AudioChannelDescription));
        AudioChannelLayout *layout = calloc(1, layout_size);
        if (!layout) *error = -2;
        else {
            const AudioChannelLabel labels[8] = {kAudioChannelLabel_Left, kAudioChannelLabel_Right,
                kAudioChannelLabel_Center, kAudioChannelLabel_LFEScreen,
                channels == 8 ? kAudioChannelLabel_RearSurroundLeft : kAudioChannelLabel_LeftSurround,
                channels == 8 ? kAudioChannelLabel_RearSurroundRight : kAudioChannelLabel_RightSurround,
                kAudioChannelLabel_LeftSurround, kAudioChannelLabel_RightSurround};
            layout->mChannelLayoutTag = kAudioChannelLayoutTag_UseChannelDescriptions;
            layout->mNumberChannelDescriptions = (UInt32)channels;
            for (int i = 0; i < channels; ++i) layout->mChannelDescriptions[i].mChannelLabel = labels[i];
            *error = (int)AudioQueueSetProperty(output->queue, kAudioQueueProperty_ChannelLayout, layout, layout_size);
            free(layout);
        }
    }
    for (int i = 0; !*error && i < SLOT_COUNT; ++i)
        *error = (int)AudioQueueAllocateBuffer(output->queue, SLOT_BYTES, &output->buffers[i]);
    /* A default device with no hardware behind it accepts the queue and fails only when it
       starts. Start it here and hold it paused until the first frames arrive. */
    if (!*error) *error = (int)AudioQueueStart(output->queue, NULL);
    if (!*error) *error = (int)AudioQueuePause(output->queue);
#else
    /* An ALSA device named in the environment is used as asked; otherwise PulseAudio first. */
    const char *device = getenv("JAI_AUDIO_ALSA_DEVICE");
    if (!device || !*device) {
        output->pulse = pulse_open(rate, channels);
        if (output->pulse) return output;
        device = "default";
    }
    *error = snd_pcm_open(&output->pcm, device, SND_PCM_STREAM_PLAYBACK, SND_PCM_NONBLOCK);
    if (!*error) *error = snd_pcm_set_params(output->pcm, SND_PCM_FORMAT_S16_LE,
                                            SND_PCM_ACCESS_RW_INTERLEAVED, (unsigned)channels,
                                            (unsigned)rate, 1, 100000);
    if (!*error) {
        snd_pcm_hw_params_t *parameters = NULL;
        unsigned actual_rate = 0, actual_channels = 0;
        int direction = 0;
        *error = snd_pcm_hw_params_malloc(&parameters);
        if (!*error) *error = snd_pcm_hw_params_current(output->pcm, parameters);
        if (!*error) *error = snd_pcm_hw_params_get_rate(parameters, &actual_rate, &direction);
        if (!*error) *error = snd_pcm_hw_params_get_channels(parameters, &actual_channels);
        if (!*error && (!actual_rate || actual_rate > INT32_MAX || actual_channels != (unsigned)channels)) *error = -EINVAL;
        if (!*error) output->rate = (int)actual_rate;
        if (parameters) snd_pcm_hw_params_free(parameters);
    }
    if (!*error) {
        snd_pcm_chmap_t *map = snd_pcm_get_chmap(output->pcm);
        if (!map) {
            /* A multichannel order must be known, never guessed from count. */
            if (channels > 2) *error = -ENOTSUP;
        } else {
            if (map->channels != (unsigned)channels) *error = -EINVAL;
            for (int c = 0; !*error && c < channels; ++c) {
                unsigned logical;
                switch (map->pos[c]) {
                    case SND_CHMAP_FL: logical = 0; break;
                    case SND_CHMAP_FR: logical = 1; break;
                    case SND_CHMAP_FC: logical = 2; break;
                    case SND_CHMAP_LFE: logical = 3; break;
                    case SND_CHMAP_RL: logical = 4; break;
                    case SND_CHMAP_RR: logical = 5; break;
                    case SND_CHMAP_SL: logical = channels == 8 ? 6 : 4; break;
                    case SND_CHMAP_SR: logical = channels == 8 ? 7 : 5; break;
                    default: *error = -ENOTSUP; logical = 0; break;
                }
                output->channel_order[c] = logical;
            }
            if (!*error && !audio_valid_channel_order(output->channel_order, channels)) *error = -EINVAL;
            free(map);
        }
    }
#endif
    if (*error) {
        int cleanup = audio_output_close(output);
        if (cleanup) {
            *error = cleanup;
            fprintf(stderr, "Sound_Player: native initialization cleanup failed (%d)\n", cleanup);
            abort(); /* Cannot abandon state that a native callback may retain. */
        }
        return NULL;
    }
    return output;
}

JAI_AUDIO_API int64_t audio_output_buffered(AudioOutput *output) {
    if (!output) return -1;
#if defined(_WIN32)
    UINT32 padding = 0;
    HRESULT result = IAudioClient_GetCurrentPadding(output->client, &padding);
    if (FAILED(result)) return (int64_t)result;
    return (int64_t)padding * output->channels * 2;
#elif defined(__APPLE__)
    /* The queue holds a buffer until its last byte plays, so `queued` counts a half-played
       one whole. The queue's own clock says how much of the queue is left. A queue that is
       not running has played nothing since it started, and the count stays whole. */
    int64_t bytes = atomic_load(&output->queued);
    AudioTimeStamp now;
    if (bytes > 0 && !AudioQueueGetCurrentTime(output->queue, NULL, &now, NULL) && (now.mFlags & kAudioTimeStampSampleTimeValid)) {
        int64_t unplayed = (output->submitted_frames - ((int64_t)now.mSampleTime - output->played_origin)) * output->channels * 2;
        if (unplayed < bytes) bytes = unplayed > 0 ? unplayed : 0;
    }
    return bytes;
#else
    if (output->pulse) return pulse_buffered(output->pulse);
    snd_pcm_sframes_t frames = 0;
    int result = snd_pcm_delay(output->pcm, &frames);
    /* A device that ran dry or was suspended has nothing left to play, and the next submit starts it again. */
    if (result == -EPIPE || result == -ESTRPIPE) return 0;
    if (result < 0) return result;
    return frames > 0 ? frames * output->channels * 2 : 0;
#endif
}

JAI_AUDIO_API int audio_output_free_slots(AudioOutput *output) {
    if (!output) return -1;
    int free_slots = 0;
#if defined(_WIN32)
    /* One buffer the engine reads from; a submit fits while it has room. */
    UINT32 padding = 0;
    if (FAILED(IAudioClient_GetCurrentPadding(output->client, &padding))) return 0;
    free_slots = padding < output->buffer_frames ? SLOT_COUNT : 0;
#elif defined(__APPLE__)
    for (int i = 0; i < SLOT_COUNT; ++i) free_slots += !atomic_load(&output->occupied[i]);
#else
    free_slots = SLOT_COUNT; /* ALSA and PulseAudio copy each write into their own buffers. */
#endif
    return free_slots;
}

JAI_AUDIO_API int audio_output_submit(AudioOutput *output, const void *bytes, int count) {
    if (!output || !bytes || count <= 0 || count > SLOT_BYTES || count % (output->channels * 2)) return -1;
#if defined(_WIN32)
    UINT32 frames = (UINT32)(count / (output->channels * 2)), padding = 0;
    HRESULT result = IAudioClient_GetCurrentPadding(output->client, &padding);
    if (FAILED(result)) return (int)result;
    if (frames > output->buffer_frames - padding) return -2;
    BYTE *data = NULL;
    result = IAudioRenderClient_GetBuffer(output->render, frames, &data);
    if (FAILED(result)) return (int)result;
    memcpy(data, bytes, (size_t)count);
    return (int)IAudioRenderClient_ReleaseBuffer(output->render, frames, 0);
#elif defined(__APPLE__)
    for (int i = 0; i < SLOT_COUNT; ++i) {
        if (atomic_exchange(&output->occupied[i], 1)) continue;
        AudioQueueBufferRef buffer = output->buffers[i];
        memcpy(buffer->mAudioData, bytes, (size_t)count);
        buffer->mAudioDataByteSize = (UInt32)count;
        /* With nothing queued, every earlier frame has played (or was missed in an underrun,
           while the clock kept running): count from here. */
        AudioTimeStamp now;
        if (!atomic_load(&output->queued) && !AudioQueueGetCurrentTime(output->queue, NULL, &now, NULL) && (now.mFlags & kAudioTimeStampSampleTimeValid))
            output->played_origin = (int64_t)now.mSampleTime - output->submitted_frames;
        atomic_fetch_add(&output->queued, count);
        int result = (int)AudioQueueEnqueueBuffer(output->queue, buffer, 0, NULL);
        if (result) {
            atomic_fetch_sub(&output->queued, count);
            atomic_store(&output->occupied[i], 0);
        } else output->submitted_frames += count / (output->channels * 2);
        return result;
    }
    return -2;
#else
    if (output->pulse) {
        Pulse *pulse = output->pulse;
        pa.threaded_mainloop_lock(pulse->loop);
        int result = pulse_ready(pulse) ? pa.stream_write(pulse->stream, bytes, (size_t)count, NULL, 0, PA_SEEK_RELATIVE) : -ENODEV;
        if (!result && pulse->frozen) pulse->frozen_bytes += count;
        pa.threaded_mainloop_unlock(pulse->loop);
        return result < 0 ? (result == -ENODEV ? result : -EIO) : 0;
    }
    const uint8_t *cursor = bytes;
    int reordered = 0;
    for (int c = 0; c < output->channels; ++c)
        if (output->channel_order[c] != (unsigned)c) reordered = 1;
    if (reordered) {
        audio_copy_channels(output->mapped, bytes, (size_t)count, output->channels, output->channel_order);
        cursor = output->mapped;
    }
    snd_pcm_sframes_t remaining = count / (output->channels * 2);
    int retries = 0;
    while (remaining > 0) {
        snd_pcm_sframes_t written = snd_pcm_writei(output->pcm, cursor, (snd_pcm_uframes_t)remaining);
        if (written < 0) {
            if (++retries > 8) return (int)written;
            if (written == -EINTR) continue;
            if (written != -EPIPE && written != -ESTRPIPE) return (int)written;
            // Resume is nonblocking: a suspended device can report EAGAIN and
            // enter the producer's bounded reopen path, never a sleep loop.
            int recovery = written == -EPIPE ? snd_pcm_prepare(output->pcm) : snd_pcm_resume(output->pcm);
            if (recovery < 0) return recovery;
            continue;
        }
        if (!written) return -EAGAIN;
        cursor += written * output->channels * 2;
        remaining -= written;
    }
    if (output->started && !output->paused && snd_pcm_state(output->pcm) == SND_PCM_STATE_PREPARED)
        return snd_pcm_start(output->pcm);
    return 0;
#endif
}

JAI_AUDIO_API int audio_output_play(AudioOutput *output) {
    if (!output) return -1;
    if (output->started) return 0;
    if (output->paused) { output->started = 1; return 0; }
    int result = 0;
#if defined(__APPLE__)
    result = (int)AudioQueueStart(output->queue, NULL);
#elif defined(_WIN32)
    result = (int)IAudioClient_Start(output->client);
    if (result == (int)AUDCLNT_E_NOT_STOPPED) result = 0;
#else
    if (output->pulse) result = pulse_cork(output->pulse, 0);
    else if (snd_pcm_state(output->pcm) != SND_PCM_STATE_RUNNING) result = snd_pcm_start(output->pcm);
#endif
    if (!result) output->started = 1;
    return result;
}

JAI_AUDIO_API int audio_output_clear(AudioOutput *output) {
    if (!output) return -1;
    int result = 0;
#if defined(_WIN32)
    /* A stream resets only while stopped. */
    result = (int)IAudioClient_Stop(output->client);
    if (result == (int)S_FALSE) result = 0;
    if (!result) result = (int)IAudioClient_Reset(output->client);
    if (!result && output->started && !output->paused) result = (int)IAudioClient_Start(output->client);
#elif defined(__APPLE__)
    /* The queue hands every buffer back through `completed` before this returns. */
    result = (int)AudioQueueReset(output->queue);
#else
    if (output->pulse) {
        Pulse *pulse = output->pulse;
        pa.threaded_mainloop_lock(pulse->loop);
        result = pulse_finish(pulse, pa.stream_flush(pulse->stream, pulse_operation_done, pulse->loop));
        if (!result) pulse->frozen_bytes = 0;
        pa.threaded_mainloop_unlock(pulse->loop);
    } else {
        /* Dropping leaves the stream set up but not prepared; the next submit starts it again. */
        result = snd_pcm_drop(output->pcm);
        if (!result) result = snd_pcm_prepare(output->pcm);
    }
#endif
    if (result) output->last_error = result;
    return result;
}

/* Returns real device names, or zero at end. No invented fallback device. */
JAI_AUDIO_API int audio_output_device(int index, char *name, int capacity) {
    if (index < 0 || capacity < 2) return -1;
    name[0] = 0;
#if defined(_WIN32)
    int com = com_enter();
    if (com < 0) return -1;
    IMMDeviceEnumerator *enumerator = NULL;
    IMMDeviceCollection *devices = NULL;
    IMMDevice *device = NULL;
    IPropertyStore *properties = NULL;
    UINT count = 0;
    int result = -1;
    PROPVARIANT label;
    PropVariantInit(&label);
    if (SUCCEEDED(CoCreateInstance(&audio_clsid_enumerator, NULL, CLSCTX_ALL, &audio_iid_enumerator, (void **)&enumerator)) &&
        SUCCEEDED(IMMDeviceEnumerator_EnumAudioEndpoints(enumerator, eRender, DEVICE_STATE_ACTIVE, &devices)) &&
        SUCCEEDED(IMMDeviceCollection_GetCount(devices, &count))) {
        if ((UINT)index >= count) result = 0;
        else if (SUCCEEDED(IMMDeviceCollection_Item(devices, (UINT)index, &device)) &&
                 SUCCEEDED(IMMDevice_OpenPropertyStore(device, STGM_READ, &properties)) &&
                 SUCCEEDED(IPropertyStore_GetValue(properties, &audio_friendly_name, &label)) &&
                 label.vt == VT_LPWSTR) {
            int converted = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, label.pwszVal, -1,
                                                name, capacity, NULL, NULL);
            result = converted > 0 ? 1 : -1;
        }
    }
    PropVariantClear(&label);
    if (properties) IPropertyStore_Release(properties);
    if (device) IMMDevice_Release(device);
    if (devices) IMMDeviceCollection_Release(devices);
    if (enumerator) IMMDeviceEnumerator_Release(enumerator);
    if (com > 0) CoUninitialize();
    return result;
#elif defined(__APPLE__)
    AudioObjectPropertyAddress address = {kAudioHardwarePropertyDevices,
                                         kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain};
    UInt32 size = 0;
    if (AudioObjectGetPropertyDataSize(kAudioObjectSystemObject, &address, 0, NULL, &size)) return -1;
    AudioDeviceID *devices = malloc(size ? size : 1);
    if (!devices) return -1;
    if (AudioObjectGetPropertyData(kAudioObjectSystemObject, &address, 0, NULL, &size, devices)) { free(devices); return -1; }
    int selected = 0;
    for (UInt32 i = 0; i < size / sizeof(*devices); ++i) {
        AudioObjectPropertyAddress streams = {kAudioDevicePropertyStreams, kAudioDevicePropertyScopeOutput, kAudioObjectPropertyElementMain};
        UInt32 stream_size = 0;
        if (AudioObjectGetPropertyDataSize(devices[i], &streams, 0, NULL, &stream_size) || !stream_size) continue;
        if (selected++ != index) continue;
        AudioObjectPropertyAddress property = {kAudioObjectPropertyName, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain};
        CFStringRef label = NULL;
        UInt32 label_size = sizeof(label);
        OSStatus result = AudioObjectGetPropertyData(devices[i], &property, 0, NULL, &label_size, &label);
        free(devices);
        if (result || !label) return -1;
        Boolean copied = CFStringGetCString(label, name, capacity, kCFStringEncodingUTF8);
        CFRelease(label);
        return copied ? 1 : -1;
    }
    free(devices);
    return 0;
#else
    void **hints = NULL;
    if (snd_device_name_hint(-1, "pcm", &hints) < 0) return -1;
    int selected = 0, result = 0;
    for (void **hint = hints; *hint; ++hint) {
        char *io = snd_device_name_get_hint(*hint, "IOID");
        int input_only = io && !strcmp(io, "Input");
        free(io);
        if (input_only || selected++ != index) continue;
        char *label = snd_device_name_get_hint(*hint, "NAME");
        if (!label) { result = -1; break; }
        size_t length = strlen(label);
        if (length >= (size_t)capacity) result = -1;
        else { memcpy(name, label, length + 1); result = 1; }
        free(label);
        break;
    }
    int cleanup = snd_device_name_free_hint(hints);
    return cleanup < 0 ? cleanup : result;
#endif
}

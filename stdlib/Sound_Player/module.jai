// Plays sounds: it mixes streams of WAV (PCM or ADPCM) and Ogg Vorbis audio and sends the result
// to the system's audio output.
//
// Load a sound with `load_audio_file` or `load_audio_data`, start the player with `sound_player_init`,
// then make a stream with `make_stream`, set it up and `start_playing` it. Streams with a position
// are panned and softened by distance from the listener (`update_listener`). Call `update` once per
// frame; `sound_player_shutdown` ends it all.
//
// ```jai,no_run,skip_on(wasm)
// #import "Sound_Player";
//
// sound := load_audio_file("jump.wav");
// assert(sound.loaded);
// assert(sound_player_init(.{}));
//
// stream := make_stream(*sound, .GENERAL_SFX);
// start_playing(stream);
//
// while true {
//     update();
//     // ... run a frame ...
// }
// ```

#module_parameters (
    // How many categories streams can be sorted into.
    MAX_SOUND_CATEGORIES := DEFAULT_MAX_SOUND_CATEGORIES,
    // Logs when the audio output cannot be opened or started.
    VERBOSE := false
) {
    // How many sound categories there are unless `MAX_SOUND_CATEGORIES` says otherwise.
    DEFAULT_MAX_SOUND_CATEGORIES :: 64;
}

#load "records.jai";
#load "samples.jai";
#load "topology.jai";

#load "mixer.jai";
#load "panning.jai";
#load "cache.jai";
#load "adpcm.jai";
#load "decode-queue.jai";
#load "vorbis.jai";
#load "loading.jai";
#load "backend.jai";
#load "history.jai";
#load "player.jai";
#if OS == .WINDOWS #load "windows-abi.jai";

#scope_module
#import "Basic";
#import "Math";
#import "Thread";
V :: #import "stb_vorbis";
A :: #import "Adpcm";
F :: #import "File";
Wav :: #import "Wav_File";

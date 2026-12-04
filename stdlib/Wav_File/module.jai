// Reads the format and sample data of a WAV file held in memory: [get_wav_header] accepts PCM and IMA
// ADPCM and returns `success = false` for anything else.
//
// For a recording too large to load whole, or one that needs seeking, use `Extensions/Audio_Stream`. It
// reads WAV (this module reads its headers) and Ogg Vorbis from a file in blocks, with memory bounded
// whatever the file size, and decodes to interleaved `s16` frames.

#scope_file
#load "wav.jai";

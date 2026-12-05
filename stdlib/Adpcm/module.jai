// Decodes IMA (DVI) ADPCM audio to 16-bit PCM.
//
// [IMA_ADPCM_decode] decodes a buffer of whole blocks described by an [Adpcm_Info]; [IMA_ADPCM_nibble] is
// the per-code step it is built from. Output is interleaved
// little-endian 16-bit samples.

#scope_file
#load "adpcm.jai";

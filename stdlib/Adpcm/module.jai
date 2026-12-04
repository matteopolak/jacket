// Decodes IMA (DVI) ADPCM audio to 16-bit PCM.
//
// [IMA_ADPCM_decode] decodes a buffer of whole blocks described by an [Adpcm_Info]; [IMA_ADPCM_nibble] and
// [Fill_IMA_ADPCM_block] are the per-code and per-group steps it is built from. Output is interleaved
// little-endian 16-bit samples.

#scope_file
#load "adpcm.jai";

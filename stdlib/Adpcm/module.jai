// Decodes IMA (DVI) ADPCM audio to 16-bit PCM.
//
// [IMA_ADPCM_decode] decodes a buffer of whole blocks described by an [Adpcm_Info]; [IMA_ADPCM_nibble] and
// [Fill_IMA_ADPCM_block] are the per-code and per-group steps it is built from. Output is interleaved
// little-endian 16-bit samples.

ADPCM_CHANNELS_MAX :: Impl.ADPCM_CHANNELS_MAX;
Adpcm_Info :: Impl.Adpcm_Info;
ADPCM_State :: Impl.ADPCM_State;
IMA_ADPCM_decode :: Impl.IMA_ADPCM_decode;
step_table :: Impl.step_table;
index_table :: Impl.index_table;
IMA_ADPCM_nibble :: Impl.IMA_ADPCM_nibble;
Fill_IMA_ADPCM_block :: Impl.Fill_IMA_ADPCM_block;

#scope_file
Impl :: #import "internal/codecs/adpcm";

// Reads the format and sample data of WAV files held in memory with [get_wav_header].

Waveformatex :: Impl.Waveformatex;
Wave_Extra_Info :: Impl.Wave_Extra_Info;
get_wav_header :: Impl.get_wav_header;
WAVE_FORMAT_PCM :: Impl.WAVE_FORMAT_PCM;
WAVE_FORMAT_DVI_ADPCM :: Impl.WAVE_FORMAT_DVI_ADPCM;

#scope_file
Impl :: #import "internal/audio/wav";

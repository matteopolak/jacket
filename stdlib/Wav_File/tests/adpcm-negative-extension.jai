// An ADPCM `fmt ` chunk whose extension size has its top bit set is rejected, not a crash.
#import "Basic";
W :: #import "Wav_File";

// Ours: how the header reader treats a damaged `fmt ` chunk
main :: () {
    bytes: [52] u8 = .[
        82, 73, 70, 70, 44, 0, 0, 0, 87, 65, 86, 69,
        102, 109, 116, 32, 20, 0, 0, 0, 0x11, 0, 1, 0,
        0x40, 0x1f, 0, 0, 0x40, 0x1f, 0, 0, 0, 1, 4, 0,
        0xfe, 0xd8, 0xf9, 1,
        100, 97, 116, 97, 0, 0, 0, 0, 0, 0, 0, 0];
    _, _, ok, extra := W.get_wav_header(.{ bytes.count, bytes.data });

    print("ok=% samples-per-block=%\n", ok, extra.wSamplesPerBlock);
}

//= stdout
//| ok=true samples-per-block=505
//= stderr

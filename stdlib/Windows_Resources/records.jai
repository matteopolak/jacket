// The header of an `.ico` file.
ICONDIR :: struct {
    Reserved1: Windows_Api.WORD;
    ResourceType: Windows_Api.WORD;
    ImageCount: Windows_Api.WORD;
}

// One image entry that follows the [ICONDIR] header in an `.ico` file.
// Sources: [@jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer, 2:21:48], [@jblow-stream-2019-09-04-compiler-programming-this-going-be-stand, 3:47:31]
ICONDIRENTRY :: struct {
    Width: u8;
    Height: u8;
    Colors: u8;
    Reserved2: u8;
    Planes: Windows_Api.WORD;
    BitsPerPixel: Windows_Api.WORD;
    dwBytesInResource: Windows_Api.DWORD;
    dwImageOffset: Windows_Api.DWORD;
}

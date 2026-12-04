// The header of an `.ico` file.
ICONDIR :: struct {
    Reserved1: W.WORD;
    ResourceType: W.WORD;
    ImageCount: W.WORD;
}

// One image entry that follows the [ICONDIR] header in an `.ico` file.
ICONDIRENTRY :: struct {
    Width: u8;
    Height: u8;
    Colors: u8;
    Reserved2: u8;
    Planes: W.WORD;
    BitsPerPixel: W.WORD;
    dwBytesInResource: W.DWORD;
    dwImageOffset: W.DWORD;
}

// The highest code point Unicode defines, U+10FFFF.
MAX_CODE_POINT :: 0x0010ffff;

// The bits of a UTF-8 lead byte that carry code point bits, indexed by the number of continuation bytes that follow (0 to 5).
LEAD_BYTE_PAYLOAD_MASKS :: u8.[0x7f, 0x1f, 0x0f, 0x07, 0x03, 0x01];

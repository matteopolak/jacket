# Crc

## Public declaration inventory

- `crc64 :: (s: string) -> u64`

## Public type members

## Behavioral contract and constraints

`crc64` processes string bytes in order with the 64-bit ECMA polynomial `0x42F0E1EBA9EA3693`, a non-reflected (MSB-first) update, initial register `0xFFFFFFFFFFFFFFFF`, and final XOR `0xFFFFFFFFFFFFFFFF`. The result is `u64`; the empty string returns the final-XOR of the initial register, zero.
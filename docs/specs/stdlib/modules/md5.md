# md5

## Public declaration inventory

- `md5 :: (input: string) -> string`

## Public type members

## Behavioral contract and constraints

The module exposes MD5 digest operations over byte data. It is suitable only for compatibility/checksum uses, not collision-resistant security. Input is processed as bytes. The returned `string` is 32 hexadecimal ASCII characters representing the 16-byte MD5 digest; it is not the raw 16-byte binary digest. The module does not provide a cryptographic security guarantee.

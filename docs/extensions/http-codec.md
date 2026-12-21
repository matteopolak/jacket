# Http codec

A sans-IO HTTP/1.0 and 1.1 codec: an incremental, strict parser for requests and responses, plus writers for heads and chunked bodies. It works on byte buffers only, so the [server](http-server.md) and [client](http-client.md) sit on top of it, tests drive it directly, and it builds for wasm. Framing follows RFC 9112 strictly, and ambiguous messages are refused, which stops request smuggling.

```jai
parser: Parser;
init(*parser, .REQUEST);

while true {
    bytes := read_from_socket();                    // any size, down to one byte
    used, event := parse(*parser, bytes);
    if event.kind == {
        case .HEAD;      print("% %\n", parser.head.method_text, parser.head.target);
        case .BODY;      collect(event.data);       // a slice of `bytes`, not copied
        case .END;       respond(*parser.head);
        case .NEED_MORE; // read more
        case .ERROR;     reply_error(error_status(parser.error.kind)); break;
    }
}
```

## Parsing

`parse(*parser, data) -> consumed, event`. After `HEAD`, `BODY` and `END`, call it again with the rest of the data, and stop at `NEED_MORE`. `HEAD` and `END` can consume zero bytes, so loop on the event.

- The head is copied into a parser-owned buffer and stays valid until the next message's first byte. Body bytes are never copied.
- Framing follows RFC 9112 6.3. Set `parser.response_to` to the request method when parsing the answer to a HEAD or CONNECT request.
- `Transfer-Encoding` is read as a list of codings, in the order the sender applied them, in `head.codings`: `.CHUNKED`, `.DEFLATE` (zlib), `.GZIP` (also `x-gzip`) and `.OTHER`. The last coding frames the body. See [Transfer codings](#transfer-codings).
- After a `keep_alive = false` message, the parser takes no more bytes.
- Each refusal has a `Parse_Error_Kind`. `error_status(kind)` gives the status to send: 400, 413, 414, 431, 417, 501 or 505.
- `Limits`, passed to `init`, cap line, head, header count, trailer, chunk extension and body sizes. The body default is 16 MiB.
- Known headers are a `Header_Name` enum: `find_header(head.headers, .CONTENT_TYPE)`.
- Lines are found with a vector scan for CR and LF (`scan.jai`, with scalar twins; `Limits.scalar_scan` switches between them), so one-byte feeds cost the same as whole feeds.

## Transfer codings

The parser frames a body by its last transfer coding (RFC 9112 6.3). It never decodes `deflate` or `gzip`: `BODY` events carry the bytes with those codings still applied, and `head.codings` says what to undo, last first. The [server](http-server.md#request-bodies) does so for a handler, and the [client](http-client.md) for a response.

| Message | Last coding | Result |
| --- | --- | --- |
| request | `chunked`, with `deflate` or `gzip` before it | framed by chunks; `codings` lists the rest |
| request | `chunked`, with another coding before it | 501 (RFC 9112 6.1), before the body |
| request | anything but `chunked`, or `chunked` followed by another coding | 400 |
| response | `chunked` | framed by chunks, whatever precedes it |
| response | another coding, known or not, or `chunked` followed by another | the body runs to the end of the connection; the [client](http-client.md) decodes what it can |

A name that only contains `chunked`, such as `chunkedchunked`, is refused with 400 in both directions, as is `chunked` twice, an empty list element and more than 16 codings. A 1xx or 204 response and a response to HEAD have no body, and a 101 is an upgrade, whatever framing headers it carries (RFC 9112 6.3, RFC 9110 15.2). A `Connection` value that is not a token list but holds the word `close` still closes the connection.

## Writing

Writers append to a caller-owned `[..] u8`: `write_response_head`, `write_request_head`, `write_chunk`, `write_last_chunk` and `write_continue`.

A CR or LF in a header value, or a hand-set `Content-Length` or `Transfer-Encoding`, returns `ok = false` with nothing written. `http_date_now` needs a clock that wasm lacks, so portable code passes explicit seconds.

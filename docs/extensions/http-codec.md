# Http codec

`Extensions/Http` has a sans-IO HTTP/1.0 and 1.1 codec under the [server](http-server.md) and [client](http-client.md): an incremental, strict parser for requests and responses and writers for heads and chunked bodies. It works on byte buffers only, so tests drive it directly and it builds for wasm. Framing follows RFC 9112 strictly and ambiguous messages are refused, which is what stops request smuggling.

```jai
#import "Basic";
#import "Extensions/Http";

main :: () {
    parser: Parser;
    init(*parser, .REQUEST);
    defer free(*parser);

    feed :: (parser: *Parser, text: string) {
        rest := cast([] u8) text;
        while true {
            used, event := parse(parser, rest);
            rest = .{ rest.count - used, rest.data + used };
            if event.kind == {
                case .HEAD; print("head: % %\n", parser.head.method_text, parser.head.target);
                case .BODY; print("body: %\n", cast(string) event.data);
                case .END;  print("end\n");
                case .ERROR; print("error % %\n", parser.error.kind, error_status(parser.error.kind)); return;
                case .NEED_MORE; return;
            }
        }
    }

    feed(*parser, "POST /items HTTP/1.1\r\nHost: x\r\nContent-Le");
    feed(*parser, "ngth: 5\r\n\r\nhel");
    feed(*parser, "lo");

    strict: Parser;
    init(*strict, .REQUEST);
    defer free(*strict);
    feed(*strict, "GET / HTTP/1.1\r\nContent-Length: 1\r\nTransfer-Encoding: chunked\r\n\r\n");
}
```

```text
head: POST /items
body: hel
body: lo
end
error CONTENT_LENGTH_WITH_TRANSFER_ENCODING 400
```

## Parsing

`parse(*parser, data)` returns how much it consumed and an event. After `HEAD`, `BODY` and `END` call it again with the rest, and stop at `NEED_MORE`; `HEAD` and `END` can consume nothing, so loop on the event. The head is copied into a buffer the parser owns and stays valid until the next message's first byte, while body bytes are slices of your input, never copied.

Set `parser.response_to` to the request's method when parsing the answer to a HEAD or CONNECT. After a message with `keep_alive = false` the parser takes no more bytes. Every refusal has a `Parse_Error_Kind`, which `error_status` turns into 400, 413, 414, 431, 417, 501 or 505, and `Limits`, passed to `init`, cap the line, head, header count, trailer, chunk extension and body, the body defaulting to 16 MiB. Known headers are a `Header_Name` enum, as in `find_header(head.headers, .CONTENT_TYPE)`. Lines are found with a vector scan for CR and LF (`scan.jai`, with scalar twins that `Limits.scalar_scan` selects), so feeding one byte at a time costs the same as whole messages.

## Transfer codings

`Transfer-Encoding` is read as a list of codings in the order applied, in `head.codings` (`.CHUNKED`, `.DEFLATE` for zlib, `.GZIP`, also `x-gzip`, and `.OTHER`), and the last one frames the body (RFC 9112 6.3). The parser never decodes `deflate` or `gzip`, so `BODY` events carry them still applied and `head.codings` says what to undo, last first, which the [server](http-server.md#request-bodies) does for a handler and the [client](http-client.md) for a response.

| Message | Last coding | Result |
| --- | --- | --- |
| request | `chunked`, after `deflate` or `gzip` | framed by chunks, `codings` listing the rest |
| request | `chunked`, after another coding | 501 (RFC 9112 6.1), before the body |
| request | anything but `chunked`, or `chunked` followed by another | 400 |
| response | `chunked` | framed by chunks, whatever precedes it |
| response | another coding, or `chunked` followed by another | the body runs to the end of the connection, and the client decodes what it can |

A name that only contains `chunked`, such as `chunkedchunked`, is refused with 400 in both directions, as are `chunked` twice, an empty list element and more than 16 codings. A 1xx or 204 response and a response to HEAD have no body, and a 101 is an upgrade whatever framing headers it carries. A `Connection` value that isn't a token list but holds the word `close` still closes.

## Writing

`write_response_head`, `write_request_head`, `write_chunk`, `write_last_chunk` and `write_continue` append to a `[..] u8` you own. A CR or LF in a header value, or a `Content-Length` or `Transfer-Encoding` set by hand, returns `ok = false` with nothing written. `http_date_now` needs a clock that wasm lacks, so portable code passes the seconds.

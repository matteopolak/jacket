//! DAP framing: `Content-Length: N`, a blank line, then N bytes of JSON.
use std::io::{self, BufRead, Write};

use serde_json::Value;

/// The next message, or `None` at the end of the stream.
pub fn read_message(reader: &mut impl BufRead) -> io::Result<Option<Value>> {
    let mut length = None;

    loop {
        let mut line = String::new();

        if reader.read_line(&mut line)? == 0 {
            return Ok(None);
        }

        let line = line.trim_end();

        if line.is_empty() {
            if length.is_some() {
                break;
            }

            continue;
        }

        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = Some(value.trim().parse::<usize>().map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidData, "bad Content-Length header")
            })?);
        }
    }

    let mut body = vec![0u8; length.unwrap_or(0)];

    reader.read_exact(&mut body)?;

    serde_json::from_slice(&body)
        .map(Some)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Write `message` with its header and flush.
pub fn write_message(writer: &mut impl Write, message: &Value) -> io::Result<()> {
    let body = serde_json::to_vec(message).map_err(io::Error::other)?;

    write!(writer, "Content-Length: {}\r\n\r\n", body.len())?;
    writer.write_all(&body)?;
    writer.flush()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn messages_round_trip_and_the_stream_ends_cleanly() {
        let mut bytes = Vec::new();

        write_message(&mut bytes, &json!({"seq": 1, "text": "héllo"})).unwrap();
        write_message(&mut bytes, &json!({"seq": 2})).unwrap();

        let mut reader = io::BufReader::new(&bytes[..]);

        assert_eq!(
            read_message(&mut reader).unwrap(),
            Some(json!({"seq": 1, "text": "héllo"}))
        );
        assert_eq!(read_message(&mut reader).unwrap(), Some(json!({"seq": 2})));
        assert_eq!(read_message(&mut reader).unwrap(), None);
    }

    #[test]
    fn a_header_in_any_case_and_extra_headers_are_accepted() {
        let text = "Other: x\r\ncontent-length: 2\r\n\r\n{}";
        let mut reader = io::BufReader::new(text.as_bytes());

        assert_eq!(read_message(&mut reader).unwrap(), Some(json!({})));
    }

    #[test]
    fn a_bad_length_is_an_error() {
        let mut reader = io::BufReader::new("Content-Length: x\r\n\r\n".as_bytes());

        assert!(read_message(&mut reader).is_err());
    }
}

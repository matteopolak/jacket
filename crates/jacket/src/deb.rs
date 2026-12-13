//! Reading a Debian package (`jacket toolchain add` unpacks the sysroot's packages): the `ar`
//! archive around its files, which arrive from a pinned download but are read before `tar` sees
//! them, so the reader takes any bytes without panicking (the `deb` fuzz target).

/// The contents of the member `data.tar.*` of a Debian package (an `ar` archive), with its
/// file name (`data.tar.xz`). GNU `tar` cannot read `ar`, so the package is read here.
///
/// # Errors
/// When `deb` is not an `ar` archive, a member's header is damaged or cut short, or no member is
/// a `data.tar`.
pub fn deb_data(deb: &[u8]) -> Result<(String, &[u8]), String> {
    const MAGIC: &[u8] = b"!<arch>\n";
    let mut rest = deb
        .strip_prefix(MAGIC)
        .ok_or("not a Debian package: no `ar` header")?;

    while rest.len() >= 60 {
        let (header, body) = rest.split_at(60);
        let name = String::from_utf8_lossy(&header[..16])
            .trim_end()
            .to_string();
        let size: usize = String::from_utf8_lossy(&header[48..58])
            .trim()
            .parse()
            .map_err(|_| "not a Debian package: bad member size")?;

        if body.len() < size {
            return Err("not a Debian package: truncated".into());
        }

        let name = name.trim_end_matches('/').to_string();

        if name.starts_with("data.tar") {
            return Ok((name, &body[..size]));
        }

        // Members are padded to an even length.
        let skip = (size + size % 2).min(body.len());

        rest = &body[skip..];
    }

    Err("not a Debian package: it has no data.tar member".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(name: &str, body: &[u8]) -> Vec<u8> {
        let mut out = format!(
            "{name:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n",
            0,
            0,
            0,
            100_644,
            body.len()
        )
        .into_bytes();

        out.extend_from_slice(body);

        if body.len() % 2 == 1 {
            out.push(b'\n');
        }

        out
    }

    fn package(members: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = b"!<arch>\n".to_vec();

        for (name, body) in members {
            out.extend(member(name, body));
        }

        out
    }

    #[test]
    fn the_data_member_is_found_after_odd_sized_members() {
        let deb = package(&[
            ("debian-binary", b"2.0\n"),
            ("control.tar.xz", b"abc"),
            ("data.tar.xz", b"payload"),
        ]);
        let (name, data) = deb_data(&deb).unwrap();

        assert_eq!(name, "data.tar.xz");
        assert_eq!(data, b"payload");
    }

    #[test]
    fn a_file_that_is_not_a_package_is_refused() {
        assert!(deb_data(b"hello").unwrap_err().contains("no `ar` header"));
        assert!(
            deb_data(&package(&[("debian-binary", b"2.0\n")]))
                .unwrap_err()
                .contains("no data.tar")
        );
        let mut truncated = package(&[("data.tar.xz", b"payload")]);

        truncated.truncate(truncated.len() - 3);
        assert!(deb_data(&truncated).unwrap_err().contains("truncated"));
    }
}

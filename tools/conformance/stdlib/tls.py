#!/usr/bin/env python3
"""Write the expected values for the Extensions/Tls host name tests, computed without the module.

    python3 tools/conformance/stdlib/tls.py [--output FILE]

Makes certificates whose subject alternative names (and common names) are chosen to probe the rules
of RFC 9525 section 6 (RFC 6125 before it): a wildcard is the whole left-most label and stands for
exactly one non-empty label, matching ignores ASCII case, an IP address is matched only against the
iPAddress entries and a DNS name only against the dNSName entries, and the common name is never
used. Each certificate carries the committed test key of `server.pem` and is signed by the test CA in
`stdlib/Extensions/Tls/tests/fixtures`, so a client that trusts that CA accepts the chain and only the
name decides. The expected answer for every (certificate, host name) pair is worked out here, from the
RFC rules, by `matches`. Host names come from a fixed seed plus a list of edge cases.

`jacket test` runs it before building the tests when one reads `tls-conformance/`, and the file goes
to `target/tls-conformance/expected.jai` (the output directory) unless `--output` says otherwise.
Nothing it writes is committed. It needs only the Python standard library: the certificates are
encoded as DER here (a small ASN.1 writer) and signed with ECDSA P-256 and SHA-256, the test CA's
algorithm, in pure Python with RFC 6979 nonces, so the output is the same on every run. The
signatures are real because the TLS client verifies the chain.
"""

import argparse
import base64
import hashlib
import hmac
import ipaddress
import random
from pathlib import Path

import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from repo_output import output_dir
from toolkit.repo import ROOT

FIXTURES = ROOT / "stdlib" / "Extensions" / "Tls" / "tests" / "fixtures"

# (id, dNSName entries, iPAddress entries, common name or None, has a subject alternative name
# extension). The ids are used as Jai names, so they stay in step with the test file's comments.
CERTIFICATES = [
    ("exact", ["example.com"], [], "example.com", True),
    ("mixed_case", ["WWW.Example.COM"], [], "other.test", True),
    ("wildcard", ["*.example.com"], [], "other.test", True),
    ("wildcard_and_apex", ["*.example.com", "example.com"], [], "other.test", True),
    ("partial_wildcards", ["w*.example.com", "*w.example.com", "w*w.example.net", "*", "**.example.org"], [], "other.test", True),
    ("wildcard_not_leftmost", ["www.*.example.com", "a.*.example.net", "*.*.example.org"], [], "other.test", True),
    ("wildcard_in_a_label", ["xn--*.example.com", "*.xn--bcher-kva.example", "xn--b*.example.net"], [], "other.test", True),
    ("addresses", [], ["127.0.0.1", "::1", "2001:db8::1", "10.1.2.3"], "other.test", True),
    ("numbers_as_names", ["127.0.0.1", "10.1.2.3", "::1"], [], "other.test", True),
    ("names_and_addresses", ["host.test", "*.wild.test"], ["192.0.2.7", "2001:db8::7"], "other.test", True),
    ("common_name_only", [], [], "example.com", False),
    ("common_name_and_names", ["only.test"], [], "example.com", True),
    ("deep_names", ["a.b.example.com", "x.y.z.test"], [], "other.test", True),
]

# Host names every certificate is tried with.
EDGE_HOSTS = [
    "example.com", "EXAMPLE.COM", "Example.Com", "www.example.com", "WWW.EXAMPLE.COM", "www.Example.com",
    "a.example.com", "a.b.example.com", ".example.com", "a..example.com", "com", "example", "example.org",
    "example.com.evil.test", "xexample.com", "ww.example.com", "wxw.example.com", "w.example.net",
    "wow.example.net", "star.example.org", "*.example.com", "a.xn--bcher-kva.example", "xn--bcher-kva.example",
    "xn--b.example.net", "xn--bcd.example.net", "xn--x.example.com", "only.test", "other.test", "host.test",
    "any.wild.test", "wild.test", "a.b.wild.test", "x.y.z.test", "y.z.test", "a.b.example.com",
    "example.com.", "WWW.EXAMPLE.COM.", "a.example.com.", "example.com..", ".", "www.example.com..", "any.wild.test.",
    "127.0.0.1", "10.1.2.3", "::1", "0:0:0:0:0:0:0:1", "2001:db8::1", "2001:DB8::1", "2001:db8:0:0:0:0:0:1",
    "2001:db8::7", "192.0.2.7", "192.0.2.8", "127.0.0.2", "[::1]", "127.1", "1.2.3", "1.2.3.4.5",
]


def labels_of(rng, count):
    alphabet = "abcdefghijklmnopqrstuvwxyz0123456789"
    return [
        "".join(rng.choice(alphabet) for _ in range(rng.randint(1, 8)))
        for _ in range(count)
    ]


def derived_hosts(rng, certificate):
    """Names close to the certificate's own, so the near misses are tried too."""
    _, dns, _, common, _ = certificate
    out = []
    for name in dns:
        base = name.lower().replace("*", labels_of(rng, 1)[0])
        out.append(base)
        out.append(base.upper())
        out.append(labels_of(rng, 1)[0] + "." + base)
        out.append(base.split(".", 1)[-1])
        out.append(labels_of(rng, 1)[0] + "." + base.split(".", 1)[-1])
        out.append(base + "." + labels_of(rng, 1)[0])
        out.append(base[:-1] + ("x" if base[-1] != "x" else "y"))
    if common:
        out.append(common)
    return out


def is_ip(host):
    try:
        ipaddress.ip_address(host)
        return True
    except ValueError:
        return False


def matches(certificate, host):
    """RFC 9525 section 6.3 and 6.4, for a reference identity `host` against the certificate's names."""
    _, dns, addresses, _, _ = certificate
    if is_ip(host):
        wanted = ipaddress.ip_address(host)
        return any(ipaddress.ip_address(a) == wanted for a in addresses)
    # A fully qualified name's final dot names the root and is not part of the host (RFC 6066 section 3).
    if host.endswith(".") and len(host) > 1:
        host = host[:-1]
    host_labels = host.lower().split(".")
    if "" in host_labels:
        return False
    for presented in dns:
        labels = presented.lower().split(".")
        if "*" not in presented:
            if labels == host_labels:
                return True
            continue
        # Only the whole left-most label may be a wildcard, and it stands for one label.
        if labels[0] != "*" or any("*" in label for label in labels[1:]) or len(labels) < 3:
            continue
        if len(host_labels) == len(labels) and host_labels[1:] == labels[1:]:
            return True
    return False


def jai_string(text):
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n") + '"'


# --- ASN.1 DER ---------------------------------------------------------------------------------


def der(tag, body):
    n = len(body)
    if n < 0x80:
        length = bytes([n])
    else:
        raw = n.to_bytes((n.bit_length() + 7) // 8, "big")
        length = bytes([0x80 | len(raw)]) + raw
    return bytes([tag]) + length + body


def der_sequence(*items):
    return der(0x30, b"".join(items))


def der_set(*items):
    return der(0x31, b"".join(items))


def der_integer(value):
    return der(0x02, value.to_bytes(value.bit_length() // 8 + 1, "big"))


def der_oid(dotted):
    parts = [int(p) for p in dotted.split(".")]
    out = bytearray([parts[0] * 40 + parts[1]])
    for part in parts[2:]:
        chunk = [part & 0x7F]
        part >>= 7
        while part:
            chunk.append(0x80 | (part & 0x7F))
            part >>= 7
        out += bytes(reversed(chunk))
    return der(0x06, bytes(out))


def der_bit_string(data):
    return der(0x03, b"\0" + data)


def der_read(data, at=0):
    """(tag, body start, body end) of the element at `at`."""
    tag = data[at]
    length = data[at + 1]
    at += 2
    if length & 0x80:
        count = length & 0x7F
        length = int.from_bytes(data[at:at + count], "big")
        at += count
    return tag, at, at + length


def der_children(data, start, end):
    """(tag, element start, body start, element end) of each element inside [start, end)."""
    out = []
    at = start
    while at < end:
        tag, body, stop = der_read(data, at)
        out.append((tag, at, body, stop))
        at = stop
    return out


def pem_der(path):
    lines = [line for line in path.read_text(encoding="utf-8").splitlines() if line and not line.startswith("-----")]
    return base64.b64decode("".join(lines))


# --- ECDSA P-256 with SHA-256 (FIPS 186-4, RFC 6979) -----------------------------------------------

P = 0xFFFFFFFF00000001000000000000000000000000FFFFFFFFFFFFFFFFFFFFFFFF
N = 0xFFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551
A = P - 3
G = (
    0x6B17D1F2E12C4247F8BCE6E563A440F277037D812DEB33A0F4A13945D898C296,
    0x4FE342E2FE1A7F9B8EE7EB4A7C0F9E162BCE33576B315ECECBB6406837BF51F5,
)


def point_add(p, q):
    if p is None:
        return q
    if q is None:
        return p
    if p[0] == q[0] and (p[1] + q[1]) % P == 0:
        return None
    if p == q:
        slope = (3 * p[0] * p[0] + A) * pow(2 * p[1], -1, P) % P
    else:
        slope = (q[1] - p[1]) * pow(q[0] - p[0], -1, P) % P
    x = (slope * slope - p[0] - q[0]) % P
    return x, (slope * (p[0] - x) - p[1]) % P


def point_mul(k, point):
    result = None
    for bit in range(k.bit_length()):
        if (k >> bit) & 1:
            result = point_add(result, point)
        point = point_add(point, point)
    return result


def rfc6979_nonce(secret, digest):
    """The deterministic nonce of RFC 6979 section 3.2 for SHA-256 and a 256-bit group order."""
    x = secret.to_bytes(32, "big")
    h = (int.from_bytes(digest, "big") % N).to_bytes(32, "big")
    v = b"\x01" * 32
    k = b"\x00" * 32
    k = hmac.new(k, v + b"\x00" + x + h, hashlib.sha256).digest()
    v = hmac.new(k, v, hashlib.sha256).digest()
    k = hmac.new(k, v + b"\x01" + x + h, hashlib.sha256).digest()
    v = hmac.new(k, v, hashlib.sha256).digest()
    while True:
        v = hmac.new(k, v, hashlib.sha256).digest()
        candidate = int.from_bytes(v, "big")
        if 1 <= candidate < N:
            return candidate
        k = hmac.new(k, v + b"\x00", hashlib.sha256).digest()
        v = hmac.new(k, v, hashlib.sha256).digest()


def ecdsa_sign(secret, message):
    """The DER `Ecdsa-Sig-Value` of `message`."""
    digest = hashlib.sha256(message).digest()
    z = int.from_bytes(digest, "big")
    k = rfc6979_nonce(secret, digest)
    r = point_mul(k, G)[0] % N
    s = pow(k, -1, N) * (z + r * secret) % N
    if s > N // 2:
        s = N - s
    return der_sequence(der_integer(r), der_integer(s))


def ec_private_scalar(path):
    """The private scalar of a SEC1 `EC PRIVATE KEY` file."""
    data = pem_der(path)
    _, body, end = der_read(data)
    key = der_children(data, body, end)[1]
    assert key[0] == 0x04
    return int.from_bytes(data[key[2]:key[3]], "big")


def certificate_parts(path):
    """(subject Name, SubjectPublicKeyInfo) of a certificate, as DER."""
    data = pem_der(path)
    _, body, end = der_read(data)
    _, tbs_body, tbs_end = der_read(data, body)
    items = der_children(data, tbs_body, tbs_end)
    if items[0][0] == 0xA0:  # explicit version
        items = items[1:]
    # serial, signature, issuer, validity, subject, subjectPublicKeyInfo
    subject, spki = items[4], items[5]
    return data[subject[1]:subject[3]], data[spki[1]:spki[3]]


ECDSA_SHA256 = der_sequence(der_oid("1.2.840.10045.4.3.2"))


def der_name(common):
    return der_sequence(der_set(der_sequence(der_oid("2.5.4.3"), der(0x0C, common.encode()))))


def make_certificate(spec, ca_secret, ca_subject, leaf_spki):
    _, dns, addresses, common, has_san = spec
    extensions = [
        der_sequence(der_oid("2.5.29.19"), der(0x01, b"\xff"), der(0x04, der_sequence())),
    ]
    if has_san:
        entries = [der(0x82, n.encode("ascii")) for n in dns]
        entries += [der(0x87, ipaddress.ip_address(a).packed) for a in addresses]
        extensions.append(der_sequence(der_oid("2.5.29.17"), der(0x04, der_sequence(*entries))))
    validity = der_sequence(der(0x17, b"200101000000Z"), der(0x18, b"21200101000000Z"))
    tbs = der_sequence(
        der(0xA0, der_integer(2)),
        der_integer(0x1000 + CERTIFICATES.index(spec)),
        ECDSA_SHA256,
        ca_subject,
        validity,
        der_name(common),
        leaf_spki,
        der(0xA3, der_sequence(*extensions)),
    )
    certificate = der_sequence(tbs, ECDSA_SHA256, der_bit_string(ecdsa_sign(ca_secret, tbs)))
    body = base64.b64encode(certificate).decode()
    lines = [body[i:i + 64] for i in range(0, len(body), 64)]
    return "-----BEGIN CERTIFICATE-----\n" + "\n".join(lines) + "\n-----END CERTIFICATE-----\n"


def generate():
    ca_secret = ec_private_scalar(FIXTURES / "ca.key")
    ca_subject, _ = certificate_parts(FIXTURES / "ca.pem")
    _, leaf_spki = certificate_parts(FIXTURES / "server.pem")
    rng = random.Random(0x6125)

    out = ["// Generated by tools/conformance/stdlib/tls.py. Do not edit.", ""]
    out.append("NAME_CERTIFICATES :: Name_Certificate.[")
    for spec in CERTIFICATES:
        _, dns, addresses, common, _ = spec
        names = "string.[" + ", ".join(jai_string(n) for n in dns) + "]"
        packed = "[] u8.[" + ", ".join(
            "u8.[" + ", ".join(str(b) for b in ipaddress.ip_address(a).packed) + "]" for a in addresses
        ) + "]"
        pem = jai_string(make_certificate(spec, ca_secret, ca_subject, leaf_spki))
        out.append(f"    .{{ {jai_string(spec[0])}, {pem}, {names}, {packed}, {jai_string(common)} }},")
    out.append("];")
    out.append("")
    out.append("NAME_CASES :: Name_Case.[")
    total = 0
    for index, spec in enumerate(CERTIFICATES):
        hosts = list(EDGE_HOSTS)
        hosts += derived_hosts(rng, spec)
        hosts += [".".join(labels_of(rng, rng.randint(2, 4))) for _ in range(4)]
        seen = set()
        for host in hosts:
            if host in seen:
                continue
            seen.add(host)
            out.append(f"    .{{ {index}, {jai_string(host)}, {'true' if matches(spec, host) else 'false'} }},")
            total += 1
    out.append("];")
    return "\n".join(out) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--output", type=Path, help="the file to write (default: target/tls-conformance/expected.jai)")
    path = parser.parse_args().output or output_dir("tls-conformance", "expected.jai")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(generate(), newline="\n", encoding="utf-8")
    print(path)


if __name__ == "__main__":
    main()

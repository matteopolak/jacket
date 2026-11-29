#!/usr/bin/env python3
"""Run the APK signing tests in `stdlib/Android/tests/driven/apk-signing/` on fixtures made without the Jai code.

The fixtures come from Python's own encoding of the APK Signature Scheme v2 layout, with `openssl` for the EC and RSA
keys, the certificate and the ECDSA signature, and a JDK's `keytool` for the JKS keystore:

| Fixture | What it holds |
| --- | --- |
| `unsigned.zip` | a one-entry ZIP from `zipfile` |
| `zip-digest.bin` | its v2 content digest |
| `framing.bin` | a block whose certificate, signature and key are plain strings, then its parts |
| `framed.zip` | `unsigned.zip` with that block |
| `native-framing.bin`, `native-signed.zip` | the same for a real EC/SHA-256 signer, signed by `openssl` |
| `native-private-key.der`, `native-certificate.der` | that signer's PKCS#8 key and self-signed certificate |
| `reader-cases.bin`, `verification-structure.bin` | blocks and signer lists the readers must accept or reject |
| `digests.bin` | content, central directory and end record triples with their content digests |
| `native/keystore.jks`, `native/jks-certificate.der` | a `keytool` EC keystore and its certificate |
| `native/rsa-private.der` | an RSA PKCS#8 key, which the signer refuses |

Each `.bin` file is a sequence of `u32` little-endian counts and `u32`-length-prefixed values, in the order the
tests read them.

`main.jai` uses the module's internal procedures, so the check copies the standard library, loads `main.jai` into the
copy's `Android/Toolchain` and builds `run.jai` against the copy. `crypto.jai` signs `unsigned.zip` with the
public API and writes the parts of what it made; the check compares them with its own encoding and verifies the
signatures with `openssl`.

Needs the `openssl` command and OpenSSL 3's libcrypto, and a JDK's `keytool`; it stops with an install hint when one
is missing. The toolchain finds libcrypto through `crypto_environment`.
"""
import hashlib
import io
import os
import shutil
import struct
import subprocess
import tempfile
import zipfile
from pathlib import Path

from developer_checks.check_android_jks import crypto_environment, java_bin, openssl
from developer_checks.dev_common import ROOT, cargo_binary, labeled_runner, output_dir

run = labeled_runner("Android APK signing driven")

TESTS = ROOT / "stdlib/Android/tests/driven/apk-signing"
STDLIB = ROOT / "stdlib"

V2 = 0x7109871A
V3 = 0xF05368C0
V31 = 0x1B93AD61
VERITY_PADDING = 0x42726577
ECDSA_SHA256 = 0x0201
RSA_PKCS1_SHA256 = 0x0103
MAGIC = b"APK Sig Block 42"
CHUNK = 1 << 20
PASSWORD = "password"  # what `apk_sign` uses when no password is given
PASSWORD_VARIABLE = "JACKET_CHECK_KEYSTORE_PASSWORD"


def u32(value):
    return struct.pack("<I", value)


def prefixed(data):
    """`data` after its `u32` length, the v2 scheme's framing for every value."""
    return u32(len(data)) + data


def sequence(items):
    """A length-prefixed sequence of length-prefixed items."""
    return prefixed(b"".join(prefixed(item) for item in items))


def algorithm_value(algorithm, data):
    """A digest or signature record: the algorithm id and the length-prefixed bytes."""
    return u32(algorithm) + prefixed(data)


def signed_data(digest, certificates, attributes=(), algorithm=ECDSA_SHA256):
    return sequence([algorithm_value(algorithm, digest)]) + sequence(certificates) + sequence(attributes)


def signer(data, signature, spki, algorithm=ECDSA_SHA256):
    return prefixed(data) + sequence([algorithm_value(algorithm, signature)]) + prefixed(spki)


def signing_block(pairs, *, size_delta=0, trailing_delta=0, magic=MAGIC, tail=b""):
    """An APK signing block of `(id, value)` pairs; the deltas, `magic` and bytes in `tail` after the pairs make
    broken copies."""
    body = b"".join(struct.pack("<Q", 4 + len(value)) + u32(identifier) + value for identifier, value in pairs) + tail
    size = len(body) + 24
    return struct.pack("<Q", size + size_delta) + body + struct.pack("<Q", size + trailing_delta) + magic


def v2_block(signers, *extra, **broken):
    """A signing block whose v2 pair holds `signers`, followed by the `extra` pairs."""
    return signing_block([(V2, sequence(signers)), *extra], **broken)


def zip_parts(data):
    """The content, central directory and end record of a ZIP without a signing block."""
    end = data.rindex(b"PK\x05\x06")
    size, offset = struct.unpack_from("<II", data, end + 12)
    return data[:offset], data[offset:offset + size], data[end:]


def with_directory_offset(end_record, offset):
    return end_record[:16] + u32(offset) + end_record[20:]


def content_digest(content, directory, end_record):
    """The v2 content digest: SHA-256 over 1 MiB chunks of each section, the end record pointing at the content's
    end, then SHA-256 over the chunk digests."""
    chunks = []
    for section in (content, directory, with_directory_offset(end_record, len(content))):
        for start in range(0, len(section), CHUNK):
            piece = section[start:start + CHUNK]
            chunks.append(hashlib.sha256(b"\xa5" + u32(len(piece)) + piece).digest())
    return hashlib.sha256(b"\x5a" + u32(len(chunks)) + b"".join(chunks)).digest()


def assemble(unsigned, block):
    """`unsigned` with `block` before its central directory, and the end record pointing past the block."""
    content, directory, end_record = zip_parts(unsigned)
    return content + block + directory + with_directory_offset(end_record, len(content) + len(block))


def unsigned_zip():
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w", zipfile.ZIP_STORED) as archive:
        entry = zipfile.ZipInfo("classes.dex", date_time=(2020, 1, 2, 3, 4, 6))
        archive.writestr(entry, b"dex\n035\0" + bytes(range(256)) * 4)
    return buffer.getvalue()


def records(*groups):
    """A fixture file: each group is a list of values written after its count, or one value written alone."""
    out = b""
    for group in groups:
        if isinstance(group, list):
            out += u32(len(group)) + b"".join(prefixed(item) for item in group)
        else:
            out += prefixed(group)
    return out


def openssl_command(libdir):
    """The `openssl` command of the OpenSSL whose libcrypto the toolchain loads, in the `bin` beside its `lib`.
    A multiarch `lib` (`/usr/lib/x86_64-linux-gnu`) sits one folder deeper, so its `bin` is two levels up."""
    for prefix in (libdir.parent, libdir.parent.parent):
        command = prefix / "bin" / "openssl"
        if command.exists():
            return command
    raise RuntimeError(f"Android APK signing driven needs the `openssl` command beside {libdir}: install OpenSSL 3 "
                       "(for example `brew install openssl@3` or `apt install openssl`)")


class Tools:
    """`openssl` and `keytool`, run in the fixture folder."""

    def __init__(self, directory, openssl_path, java):
        self.directory = directory
        self.openssl_path = openssl_path
        self.keytool = java / "keytool"

    def openssl(self, *arguments, data=None):
        return subprocess.run([self.openssl_path, *arguments], cwd=self.directory, input=data, capture_output=True,
                              check=True).stdout

    def spki(self, certificate_path):
        pem = self.openssl("x509", "-inform", "DER", "-in", certificate_path, "-pubkey", "-noout")
        return self.openssl("pkey", "-pubin", "-outform", "DER", data=pem)

    def ecdsa_sign(self, key_pem, message):
        return self.openssl("dgst", "-sha256", "-sign", key_pem, data=message)

    def ecdsa_verify(self, spki, message, signature):
        (self.directory / "verify-key.der").write_bytes(spki)
        (self.directory / "verify-signature.der").write_bytes(signature)
        result = subprocess.run([self.openssl_path, "dgst", "-sha256", "-verify", "verify-key.der", "-keyform", "DER",
                                 "-signature", "verify-signature.der"], cwd=self.directory, input=message,
                                capture_output=True)
        return result.returncode == 0

    def keytool_run(self, *arguments):
        environment = {**os.environ, PASSWORD_VARIABLE: PASSWORD}
        subprocess.run([str(self.keytool), *arguments, "-storepass:env", PASSWORD_VARIABLE], cwd=self.directory,
                       env=environment, capture_output=True, check=True)


def make_fixtures(directory, tools):
    """Writes every fixture into `directory`; returns what the later comparisons need."""
    unsigned = unsigned_zip()
    parts = zip_parts(unsigned)
    digest = content_digest(*parts)
    (directory / "unsigned.zip").write_bytes(unsigned)
    (directory / "zip-digest.bin").write_bytes(digest)

    # Framing only: the certificate, signature and key are not DER, and the digest is not the APK's.
    framing_digest = bytes(range(32))
    framing_parts = [b"framing certificate", b"framing signature", b"framing public key"]
    framing_data = signed_data(framing_digest, [framing_parts[0]])
    framing_block = v2_block([signer(framing_data, framing_parts[1], framing_parts[2])])
    (directory / "framing.bin").write_bytes(records(framing_block, framing_data, framing_digest, *framing_parts))
    (directory / "framed.zip").write_bytes(assemble(unsigned, framing_block))

    tools.openssl("genpkey", "-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-256", "-out", "native-key.pem")
    tools.openssl("pkcs8", "-topk8", "-nocrypt", "-in", "native-key.pem", "-outform", "DER", "-out",
                  "native-private-key.der")
    tools.openssl("req", "-new", "-x509", "-key", "native-key.pem", "-subj", "/CN=APK signing check", "-days", "365",
                  "-outform", "DER", "-out", "native-certificate.der")
    certificate = (directory / "native-certificate.der").read_bytes()
    spki = tools.spki("native-certificate.der")
    native_data = signed_data(digest, [certificate])
    signature = tools.ecdsa_sign("native-key.pem", native_data)
    native_signer = signer(native_data, signature, spki)
    native_block = v2_block([native_signer])
    (directory / "native-framing.bin").write_bytes(records(native_block, native_data, digest, certificate, signature,
                                                           spki))
    (directory / "native-signed.zip").write_bytes(assemble(unsigned, native_block))

    (directory / "native").mkdir()
    tools.keytool_run("-genkeypair", "-noprompt", "-storetype", "JKS", "-keystore", "native/keystore.jks", "-alias",
                      "check", "-keyalg", "EC", "-groupname", "secp256r1", "-dname", "CN=APK signing check",
                      "-validity", "365", "-keypass:env", PASSWORD_VARIABLE)
    tools.keytool_run("-exportcert", "-keystore", "native/keystore.jks", "-alias", "check", "-file",
                      "native/jks-certificate.der")
    tools.openssl("genpkey", "-algorithm", "RSA", "-pkeyopt", "rsa_keygen_bits:2048", "-out", "rsa-key.pem")
    tools.openssl("pkcs8", "-topk8", "-nocrypt", "-in", "rsa-key.pem", "-outform", "DER", "-out",
                  "native/rsa-private.der")

    (directory / "reader-cases.bin").write_bytes(reader_cases(native_signer, native_data, digest, signature,
                                                              spki, certificate))
    (directory / "verification-structure.bin").write_bytes(structure_cases(native_signer))
    (directory / "digests.bin").write_bytes(digest_vectors(parts))
    return unsigned, digest


def reader_cases(native_signer, data, digest, signature, spki, certificate):
    """Signing blocks the plain reader accepts, blocks it rejects, and signer lists (the v2 value) it rejects."""
    chain_data = signed_data(content_digest(b"", b"", bytes(22)), [certificate, b"chain certificate"])
    good = [
        v2_block([native_signer]),
        v2_block([native_signer, native_signer]),
        v2_block([signer(chain_data, signature, spki)]),
        signing_block([(0x12345678, b"other"), (V2, sequence([native_signer]))]),
        v2_block([native_signer], (V3, b"v3 is not read here")),
        v2_block([native_signer], (VERITY_PADDING, b"\0\1")),
    ]
    whole = v2_block([native_signer])
    pair_start = 8
    bad = [
        whole[:31],
        v2_block([native_signer], size_delta=1),
        v2_block([native_signer], trailing_delta=1),
        v2_block([native_signer], magic=b"APK Sig Block 43"),
        signing_block([(0x12345678, b"no v2 pair")]),
        signing_block([(V2, sequence([native_signer])), (V2, sequence([native_signer]))]),
        whole[:pair_start] + struct.pack("<Q", 3) + whole[pair_start + 8:],
        whole[:pair_start] + struct.pack("<Q", len(whole)) + whole[pair_start + 8:],
        signing_block([(V2, sequence([native_signer]))], tail=bytes(5)),
        signing_block([(V2, sequence([native_signer]) + b"\0")]),
    ]

    rsa_data = signed_data(digest, [certificate], algorithm=RSA_PKCS1_SHA256)
    two_digests = sequence([algorithm_value(ECDSA_SHA256, digest)] * 2) + sequence([certificate]) + sequence([])
    two_signatures = prefixed(data) + sequence([algorithm_value(ECDSA_SHA256, signature)] * 2) + prefixed(spki)
    digest_tail = sequence([algorithm_value(ECDSA_SHA256, digest) + b"\0"]) + sequence([certificate]) + sequence([])
    signature_tail = prefixed(data) + sequence([algorithm_value(ECDSA_SHA256, signature) + b"\0"]) + prefixed(spki)
    bad_signers = [
        signer(signed_data(digest, [certificate], attributes=[u32(1) + b"attribute"]), signature, spki),
        signer(two_digests, signature, spki),
        signer(rsa_data, signature, spki, algorithm=RSA_PKCS1_SHA256),
        signer(data, signature, spki, algorithm=RSA_PKCS1_SHA256),
        signer(signed_data(digest[:31], [certificate]), signature, spki),
        signer(signed_data(digest, []), signature, spki),
        signer(signed_data(digest, [b""]), signature, spki),
        signer(data + b"\0", signature, spki),
        signer(digest_tail, signature, spki),
        signer(data, b"", spki),
        two_signatures,
        signature_tail,
        signer(data, signature, b""),
        signer(data, signature, spki) + b"\0",
    ]
    bad_payloads = [
        b"",
        b"\1\0\0",
        u32(100) + sequence([native_signer])[4:],
        sequence([]),
        sequence([native_signer]) + b"trailing",
        prefixed(u32(len(native_signer) + 1) + native_signer),
        *(sequence([item]) for item in bad_signers),
        sequence([native_signer, bad_signers[0]]),
    ]
    return records(good, bad, bad_payloads)


def structure_cases(native_signer):
    """Blocks the verifying reader accepts, then blocks it rejects: a v3 pair, padding that is not zero, two v2 pairs."""
    value = sequence([native_signer])
    accepted = [
        v2_block([native_signer]),
        v2_block([native_signer], (VERITY_PADDING, bytes(4092))),
        v2_block([native_signer], (VERITY_PADDING, b"")),
        v2_block([native_signer], (V31, b"v3.1 is skipped")),
        signing_block([(0x0BADF00D, b"unknown"), (V2, value)]),
    ]
    rejected = [
        v2_block([native_signer], (V3, b"v3")),
        signing_block([(V3, b"v3"), (V2, value)]),
        v2_block([native_signer], (VERITY_PADDING, b"\0\0\1\0")),
        signing_block([(V2, value), (V2, value)]),
        signing_block([(VERITY_PADDING, bytes(8))]),
        v2_block([native_signer], magic=b"APK Sig Block 41"),
    ]
    return records(accepted, rejected)


def digest_vectors(unsigned_parts):
    """Content, central directory and end record triples with their digests; each end record names a directory offset
    other than the content's length, which the digest must ignore and the test checks is left as it was."""
    content, directory, end_record = unsigned_parts
    end = b"PK\x05\x06" + bytes(18)
    pattern = bytes(range(251))
    big = pattern * (2 * CHUNK // len(pattern) + 1)
    commented = with_directory_offset(end[:20] + struct.pack("<H", 5) + b"note!", 3)
    vectors = [
        (content, directory, with_directory_offset(end_record, 0x12345678)),
        (b"", b"", end),
        (big[:CHUNK], b"d", with_directory_offset(end, 7)),
        (big[:CHUNK + 1], big[:2 * CHUNK + 3], commented),
    ]
    out = u32(len(vectors))
    for triple in vectors:
        out += b"".join(prefixed(part) for part in triple) + content_digest(*triple)
    return out


def check_signed(directory, tools, prefix, unsigned, digest, certificate_name):
    """What `crypto.jai` signed under `prefix`: the parts it wrote must be this check's encoding of the same signer,
    with a signature `openssl` verifies, and the APK this check's assembly of them."""
    certificate = (directory / certificate_name).read_bytes()
    spki = tools.spki(certificate_name)
    data = (directory / f"{prefix}-signed-data.bin").read_bytes()
    signature = (directory / f"{prefix}-signature.der").read_bytes()
    problems = []
    if (directory / f"{prefix}-digest.bin").read_bytes() != digest:
        problems.append("content digest")
    if data != signed_data(digest, [certificate]):
        problems.append("signed data")
    if (directory / f"{prefix}-spki.der").read_bytes() != spki:
        problems.append("public key")
    if not tools.ecdsa_verify(spki, data, signature):
        problems.append("signature")
    expected_apk = assemble(unsigned, v2_block([signer(data, signature, spki)]))
    if (directory / f"{prefix}-signed.zip").read_bytes() != expected_apk:
        problems.append("signed APK")
    if problems:
        raise RuntimeError(f"Android APK signing driven: {prefix}-signed.zip differs in {', '.join(problems)}")


def stage_stdlib(scratch):
    """A copy of the standard library whose `Android/Toolchain` also loads `main.jai`, and `run.jai` beside it.

    The whole library is copied because its internal modules may only be imported from inside it."""
    stdlib = scratch / "stdlib"
    shutil.copytree(STDLIB, stdlib, ignore=shutil.ignore_patterns("tests"))
    toolchain = stdlib / "Android/Toolchain"
    shutil.copy(TESTS / "main.jai", toolchain / "apk-signing-test.jai")
    module = toolchain / "module.jai"
    text = module.read_text()
    anchor = '#load "../../internal/android-toolchain/apk-signing-orchestration.jai";\n'
    if anchor not in text:
        raise RuntimeError(f"Android APK signing driven: {module} no longer loads the signing files after {anchor!r}")
    module.write_text(text.replace(anchor, anchor + '#load "apk-signing-test.jai";\n'))
    shutil.copy(TESTS / "run.jai", scratch / "run.jai")
    return stdlib, scratch / "run.jai"


def main():
    _, libdir = openssl()
    openssl_path = openssl_command(libdir)
    java = java_bin()
    jaic = cargo_binary("jaic")
    env = crypto_environment(libdir)
    with tempfile.TemporaryDirectory() as scratch:
        scratch = Path(scratch)
        fixtures = scratch / "fixtures"
        fixtures.mkdir()
        tools = Tools(fixtures, openssl_path, java)
        unsigned, digest = make_fixtures(fixtures, tools)

        stdlib, runner = stage_stdlib(scratch / "stage")
        main_executable = output_dir("android-apk-signing-main")
        run([jaic, runner, "-exe", main_executable], env={**env, "JAIC_STDLIB": str(stdlib)})
        run([main_executable, fixtures], "ok\n", stderr=None, env=env)

        crypto_executable = output_dir("android-apk-signing-crypto")
        run([jaic, TESTS / "crypto.jai", "-exe", crypto_executable])
        run([crypto_executable, fixtures], "ok\n", stderr=None, env=env)
        check_signed(fixtures, tools, "jai", unsigned, digest, "native-certificate.der")
        check_signed(fixtures, tools, "jks", unsigned, digest, "native/jks-certificate.der")
    print("Android APK signing driven: the framing, digest and reader cases matched, and OpenSSL verified the APKs "
          "apk_sign2 and apk_sign made")


if __name__ == "__main__":
    main()

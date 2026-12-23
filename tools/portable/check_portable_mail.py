#!/usr/bin/env python3
"""Exercise real native SMTP/MIME against this checkout's loopback receiver only."""

import argparse
import base64
import email.parser
import email.policy
import email.utils
import os
from pathlib import Path
import socket
import subprocess
import threading
import time

import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from portable_toolchain import checked_compiler
from toolkit.cli import add_jaic_argument
from toolkit.repo import ROOT
from repo_output import output_dir


def receive(listener, mode, outcome):
    try:
        connection, _ = listener.accept()
        with connection:
            connection.settimeout(10)
            stream = connection.makefile("rwb", buffering=0)
            if mode == "stall":
                # Accepts and says nothing; the client's timeout must end the send.
                time.sleep(4)
                outcome.append((None, [], None, False))
                return
            connection.sendall(b"220 portable-test ESMTP\r\n")
            recipients = []
            sender = None
            authenticated = False
            auth_pending = False
            payload = None
            while True:
                command = stream.readline(65536)
                if not command:
                    break
                upper = command.upper()
                if auth_pending or upper.startswith(b"AUTH PLAIN"):
                    encoded = command.strip() if auth_pending else command.strip()[10:].strip()
                    if not encoded:
                        auth_pending = True
                        connection.sendall(b"334 \r\n")
                        continue
                    assert mode == "auth" and base64.b64decode(encoded, validate=True) == b"\x00portable-user\x00portable-password"
                    authenticated = True
                    auth_pending = False
                    connection.sendall(b"235 authentication accepted\r\n")
                elif upper.startswith((b"EHLO ", b"HELO ")):
                    connection.sendall(b"250-portable-test\r\n250-AUTH PLAIN\r\n250 8BITMIME\r\n" if mode == "auth" else b"250-portable-test\r\n250 8BITMIME\r\n")
                elif upper.startswith(b"MAIL FROM:"):
                    sender = command.strip().split(b":", 1)[1].split()[0]
                    connection.sendall(b"250 sender accepted\r\n")
                elif upper.startswith(b"RCPT TO:"):
                    recipients.append(command.strip().split(b":", 1)[1])
                    rejected = mode == "reject" and b"<bcc@example.invalid>" in command
                    connection.sendall(b"550 recipient rejected\r\n" if rejected else b"250 recipient accepted\r\n")
                elif upper == b"DATA\r\n":
                    connection.sendall(b"354 send data\r\n")
                    lines = []
                    while True:
                        line = stream.readline(65536)
                        if line == b".\r\n":
                            break
                        if not line:
                            raise RuntimeError("SMTP data ended without its terminator")
                        lines.append(line[1:] if line.startswith(b"..") else line)
                    payload = b"".join(lines)
                    connection.sendall(b"250 message accepted\r\n")
                elif upper == b"QUIT\r\n":
                    connection.sendall(b"221 closing\r\n")
                    break
                else:
                    raise RuntimeError(f"unexpected SMTP command: {command!r}")
            outcome.append((sender, recipients, payload, authenticated))
    except BaseException as error:
        outcome.append(error)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    add_jaic_argument(parser)
    parser.add_argument("--stdlib", type=Path, default=output_dir("portable-integration-stdlib"))
    parser.add_argument("--native", action="store_true")
    args = parser.parse_args()
    compiler = checked_compiler(args.jaic, parser)
    output = output_dir("mail-tests")
    output.mkdir(parents=True, exist_ok=True)
    attachment = output / "attachment.bin"
    content = b"\x00portable\xffattachment\r\n"
    attachment.write_bytes(content)
    env = dict(os.environ, JAIC_STDLIB=str(args.stdlib.resolve(strict=True)))
    source = ROOT / "stdlib/Mail/tests/integration/mail.jai"
    executable = output / "mail-test"
    if args.native:
        subprocess.run([str(compiler), str(source), "-exe", str(executable)], env=env, cwd=ROOT, check=True)
    for native in ([False, True] if args.native else [False]):
        for mode in ["plain", "html", "auth", "long", "reject", "tls", "stall"]:
            with socket.socket() as listener:
                listener.bind(("127.0.0.1", 0))
                listener.listen(1)
                listener.settimeout(10)
                port = listener.getsockname()[1]
                outcome = []
                server = threading.Thread(target=receive, args=(listener, mode, outcome), daemon=True)
                server.start()
                command = [str(executable)] if native else [str(compiler), "-interp", str(source), "--"]
                started = time.monotonic()
                result = subprocess.run(command + [str(port), str(attachment), mode], cwd=ROOT,
                                        env=env, capture_output=True, text=True, timeout=20, encoding="utf-8")
                elapsed = time.monotonic() - started
                if mode == "stall":
                    assert elapsed < 3.5, f"the client's timeout did not end the send ({elapsed:.1f}s, the server stalls for 4s)"
                server.join(timeout=11)
                if server.is_alive():
                    raise RuntimeError("loopback SMTP receiver did not finish")
                if result.returncode or result.stdout != "ok\n" or result.stderr:
                    raise RuntimeError(f"mail client failed: {result.returncode}: {result.stdout}{result.stderr}")
                if len(outcome) != 1 or isinstance(outcome[0], BaseException):
                    raise RuntimeError(f"SMTP receiver failed: {outcome}")
                sender, recipients, payload, authenticated = outcome[0]
                if mode in {"reject", "tls", "stall"}:
                    assert payload is None, "failed transfer delivered a message"
                elif mode == "long":
                    assert payload is not None
                    headers = payload.split(b"\r\n\r\n", 1)[0]
                    longest = max(len(line) for line in headers.split(b"\r\n"))
                    assert longest <= 998, f"a header line has {longest} bytes"
                    message = email.parser.BytesParser(policy=email.policy.default).parsebytes(payload)
                    assert str(message["Subject"]) == "word " * 299 + "word"
                    everyone = {f"person-{i}@example.invalid" for i in range(100)}
                    for header in ("To", "Cc"):
                        assert {address for _, address in email.utils.getaddresses([str(message[header])])} == everyone
                    assert message["From"].addresses[0].display_name == "n" * 1200
                else:
                    assert sender == b"<sender@example.invalid>"
                    assert authenticated == (mode == "auth")
                    assert set(recipients) == {b"<to@example.invalid>", b"<second@example.invalid>", b"<cc@example.invalid>", b"<co@example.invalid>", b"<bcc@example.invalid>"}
                    assert payload is not None
                    message = email.parser.BytesParser(policy=email.policy.default).parsebytes(payload)
                    assert str(message["Subject"]) == "Portable stdlib: π ≈ 3.14159, and a subject long enough to need more than one encoded word"
                    headers = payload.split(b"\r\n\r\n", 1)[0]
                    assert headers.isascii(), "a header carries bytes outside ASCII"
                    assert all(len(line) <= 78 for line in headers.split(b"\r\n") if b"=?" in line)
                    sent_at = email.utils.parsedate_to_datetime(str(message["Date"]))
                    assert abs(sent_at.timestamp() - time.time()) < 120, f"Date: {message['Date']}"
                    assert message["Bcc"] is None and message["Cc"] is not None and message["Reply-To"] is not None
                    assert email.utils.parseaddr(str(message["From"]))[1] == "sender@example.invalid"
                    assert email.utils.parseaddr(str(message["Reply-To"]))[1] == "reply@example.invalid"
                    assert {address for _, address in email.utils.getaddresses(message.get_all("To"))} == {"to@example.invalid", "second@example.invalid"}
                    assert message["From"].addresses[0].display_name == "Zoë Sender", str(message["From"])
                    assert message["To"].addresses[1].display_name == "Ñandú, the second <person> with a name too long for one encoded word", str(message["To"])
                    assert message["Cc"].addresses[1].display_name == 'Zoë \\ "Co"', str(message["Cc"])
                    body = message.get_body(preferencelist=("html", "plain"))
                    assert body.get_content_type() == ("text/plain" if mode == "plain" else "text/html")
                    assert body.get_payload(decode=True) == "portable π body\r\n".encode()
                    attachments = list(message.iter_attachments())
                    assert len(attachments) == 1 and attachments[0].get_filename() == attachment.name
                    assert attachments[0].get_payload(decode=True) == content
            print(f"passed loopback SMTP mode={mode}, native={native}", flush=True)


if __name__ == "__main__":
    main()

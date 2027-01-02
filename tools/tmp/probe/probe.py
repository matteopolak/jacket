"""Temporary: drives `jacket debug` on Windows and prints what it answers."""
import json
import os
import queue
import shutil
import subprocess
import sys
import threading

JACKET = sys.argv[1]
WORK = sys.argv[2]
HERE = os.path.dirname(os.path.abspath(__file__))


def show(*parts):
    print(*parts, flush=True)


class Session:
    def __init__(self, project, args):
        self.adapter = subprocess.Popen(
            [JACKET, "debug", *args], cwd=project, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        self.messages = queue.Queue()
        self.seq = 0
        self.output = []
        self.events = []
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        while True:
            header = self.adapter.stdout.readline()
            if not header:
                self.messages.put(None)
                return
            length = int(header.split(b":")[1])
            self.adapter.stdout.readline()
            self.messages.put(json.loads(self.adapter.stdout.read(length)))

    def send(self, command, arguments):
        self.seq += 1
        body = json.dumps(
            {"seq": self.seq, "type": "request", "command": command, "arguments": arguments}).encode()
        self.adapter.stdin.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
        self.adapter.stdin.flush()
        return self.seq

    def next_message(self):
        message = self.messages.get(timeout=600)
        if message is None:
            raise RuntimeError("the adapter ended")
        if message.get("event") == "output":
            self.output.append(message["body"].get("output", ""))
        elif message.get("type") == "event":
            self.events.append(message)
        return message

    def ask(self, command, arguments):
        wanted = self.send(command, arguments)
        while True:
            message = self.next_message()
            if message.get("request_seq") == wanted:
                if not message.get("success"):
                    show("   REFUSED", command, message.get("message"), str(message.get("body"))[:300])
                return message.get("body") or {}

    def event(self, *names):
        while True:
            for i, event in enumerate(self.events):
                if event["event"] in names:
                    del self.events[:i + 1]
                    return event
            self.next_message()

    def start(self, source, lines):
        self.ask("initialize", {"adapterID": "jai"})
        self.send("launch", {})
        self.event("initialized")
        points = [dict(line=line) if isinstance(line, int) else line for line in lines]
        answer = self.ask("setBreakpoints", {"source": {"path": source}, "breakpoints": points})
        show("   breakpoints", [(b.get("verified"), b.get("line"), b.get("message"))
                                for b in answer.get("breakpoints", [])])
        self.ask("configurationDone", {})

    def stop(self):
        event = self.event("stopped", "terminated")
        if event["event"] == "terminated":
            show("   terminated")
            return None
        body = event["body"]
        self.thread = body["threadId"]
        show("   stopped:", body.get("reason"), "|", body.get("description"), "|", body.get("text"))
        frames = self.ask("stackTrace", {"threadId": self.thread}).get("stackFrames", [])
        show("   stack:", [(f["name"][:40], f.get("line")) for f in frames[:8]], len(frames))
        self.frames = frames
        return body

    def locals(self, index=0):
        frame = self.frames[index]["id"]
        for scope in self.ask("scopes", {"frameId": frame}).get("scopes", []):
            if scope["name"] == "Registers":
                continue
            variables = self.ask("variables", {"variablesReference": scope["variablesReference"]}).get("variables", [])
            if scope["name"] == "Locals":
                for v in variables:
                    show("     ", v["name"], ":", v.get("type"), "=", v["value"][:100])
                self.locals_reference = scope["variablesReference"]
            else:
                show("     ", scope["name"], len(variables), [v["name"][:30] for v in variables[:12]])

    def evaluate(self, *expressions, index=0):
        frame = self.frames[index]["id"]
        for expression in expressions:
            answer = self.ask("evaluate", {"expression": expression, "frameId": frame, "context": "watch"})
            show("     ", expression, "=>", answer.get("result"))

    def step(self, command):
        show("  ", command)
        self.ask(command, {"threadId": self.thread})
        return self.stop()

    def finish(self):
        self.ask("continue", {"threadId": self.thread})

    def end(self):
        show("   output:", repr("".join(self.output))[-1200:])
        self.adapter.kill()


def project(name, source):
    path = os.path.join(WORK, name)
    shutil.rmtree(path, ignore_errors=True)
    subprocess.run([JACKET, "new", name], cwd=WORK, check=True, capture_output=True)
    shutil.copy(os.path.join(HERE, source), os.path.join(path, "main.jai"))
    path = os.path.realpath(path)
    return path, os.path.join(path, "main.jai")


def scenario(title, source, args, lines, body):
    show("\n=====", title, args)
    session = None
    try:
        root, main = project("p" + str(abs(hash(title + str(args))) % 100000), source)
        session = Session(root, args)
        session.start(main, lines)
        body(session)
    except BaseException as error:
        show("   FAILED:", type(error).__name__, error)
    finally:
        if session:
            session.end()


def values(s):
    if not s.stop():
        return
    s.locals()
    s.evaluate("s.name", "s.*", "n + sum", "origin", "context.thread_index")
    if len(s.frames) > 1:
        show("   caller frame")
        s.locals(1)
    s.step("next")
    s.step("stepOut")
    s.step("next")
    s.finish()
    s.stop()


def stepping(s):
    if not s.stop():
        return
    s.step("stepIn")
    s.step("next")
    s.step("stepIn")
    s.step("next")
    s.finish()


def setting(s):
    if not s.stop():
        return
    s.locals()
    for name, value in [("n", "100"), ("sum", "sum * 2"), ("f", "8.5")]:
        answer = s.ask("setVariable", {"variablesReference": s.locals_reference, "name": name, "value": value})
        show("      set", name, "=>", answer.get("value"))
    s.evaluate("n", "sum", "f")
    s.finish()
    s.stop()
    s.finish()
    s.stop()
    s.finish()
    s.stop()


def conditions(s):
    for _ in range(4):
        if not s.stop():
            break
        s.evaluate("n")
        s.finish()


def failure(s):
    for _ in range(3):
        if not s.stop():
            return
        s.locals()
        if len(s.frames) > 1:
            s.locals(1)
        info = s.ask("exceptionInfo", {"threadId": s.thread})
        show("   exceptionInfo", info.get("exceptionId"), info.get("description"))
        s.finish()


for args in ([], ["-backend", "llvm", "-O0"], ["-backend", "llvm", "-O0", "-codegen_units", "1"], ["--release"]):
    scenario("values", "main.jai", args, [12], values)
    scenario("stepping", "main.jai", args, [29], stepping)
    scenario("set", "main.jai", args, [12], setting)
    scenario("conditions", "main.jai", args,
             [{"line": 17, "condition": "n == 1"}, {"line": 30, "logMessage": "i is {i}"}], conditions)
    scenario("bounds", "bounds.jai", args, [], failure)
    scenario("stops", "stops.jai", args, [], failure)

show("\n===== test")
session = None
try:
    root, _ = project("ptests", "main.jai")
    os.makedirs(os.path.join(root, "tests"), exist_ok=True)
    shutil.copy(os.path.join(HERE, "tests.jai"), os.path.join(root, "tests", "tests.jai"))
    session = Session(root, ["--test", "--exact", "adds"])
    session.start(os.path.join(root, "tests", "tests.jai"), [6])
    if session.stop():
        session.locals()
        session.finish()
        session.stop()
except BaseException as error:
    show("   FAILED:", type(error).__name__, error)
finally:
    if session:
        session.end()

"""What a macOS crash report (`~/Library/Logs/DiagnosticReports/*.ips`) says about one process."""

import json

FRAMES = 24


def summary(text, pid):
    """The exception, its messages and the crashing thread of the report `text`, or None when the report is not
    of process `pid` or is not written whole yet. An `.ips` file is a line of JSON, then a JSON object."""
    try:
        report = json.loads(text.partition("\n")[2])
    except ValueError:
        return None
    if report.get("pid") != pid:
        return None
    exception = report.get("exception", {})
    lines = [f"crash: {exception.get('type', '?')} ({exception.get('signal', '?')})"]
    lines += [message for messages in report.get("asi", {}).values() for message in messages]
    images = report.get("usedImages", [])

    def frame(entry):
        index = entry.get("imageIndex", -1)
        image = images[index].get("name", "?") if 0 <= index < len(images) else "?"
        where = f"{entry['symbol']} + {entry.get('symbolLocation', 0)}" if "symbol" in entry else f"+{entry.get('imageOffset', 0):#x}"
        return f"  {image}  {where}"

    # An uncaught Objective-C exception stops the program elsewhere than where it was thrown.
    if report.get("lastExceptionBacktrace"):
        lines += ["thrown at:", *map(frame, report["lastExceptionBacktrace"][:FRAMES])]
    number = report.get("faultingThread", 0)
    threads = report.get("threads", [])
    if number < len(threads):
        thread = threads[number]
        lines.append(f"thread {number} {thread.get('name') or thread.get('queue') or ''}".rstrip() + ":")
        lines += map(frame, thread.get("frames", [])[:FRAMES])
    return "\n".join(lines)

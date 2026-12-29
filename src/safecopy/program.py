# Starts the program of a project and brings back what there is to see of it: the pictures of its page
# when it serves one, and what it printed. `crate::safecopy::program` runs this once in the project as it
# was and once in the copy, in the sandbox when the chat has one.
#
# Usage: python3 program.py FOLDER, where FOLDER holds ask.json. The answer is result.json. A file `stop`
# in the folder ends the wait early.
import json
import os
import pathlib
import re
import signal
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.request

MOST_OUTPUT = 200_000
ADDRESS = re.compile(r"https?://(?:localhost|127\.0\.0\.1|0\.0\.0\.0|\[::1?\])(?::\d+)?(?:/[^\s\"'<>)\]]*)?")
COLOUR = re.compile(r"\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[@-Z\\-_]")


def listening():
    """The ports somebody listens on, where the system tells."""
    found = set()
    for name in ("/proc/net/tcp", "/proc/net/tcp6"):
        try:
            rows = pathlib.Path(name).read_text().splitlines()[1:]
        except OSError:
            continue
        for row in rows:
            parts = row.split()
            if len(parts) > 3 and parts[3] == "0A":
                found.add(int(parts[1].rsplit(":", 1)[1], 16))
    return found


def answers(address):
    """The page answers, with whatever word."""
    try:
        with urllib.request.urlopen(address, timeout=20) as got:
            return "html" in got.headers.get("Content-Type", "") or got.status == 200
    except urllib.error.HTTPError as problem:
        return problem.code
    except Exception:
        return None


class Printed:
    def __init__(self, stream, place):
        self.held = b""
        self.cut = False
        self.place = place
        self.thread = threading.Thread(target=self.read, args=(stream,), daemon=True)
        self.thread.start()

    def read(self, stream):
        with self.place.open("wb") as out:
            while True:
                some = os.read(stream.fileno(), 1 << 14)
                if not some:
                    return
                if len(self.held) < MOST_OUTPUT:
                    self.held += some
                    out.write(some)
                    out.flush()
                else:
                    self.cut = True

    def text(self):
        words = COLOUR.sub("", self.held.decode(errors="replace")).replace("\r\n", "\n")
        # What a program wrote over again on one line is read as its last state.
        return "\n".join(line.rsplit("\r", 1)[-1] for line in words.split("\n"))


def end(process):
    for sign in (signal.SIGTERM, signal.SIGKILL):
        try:
            os.killpg(process.pid, sign)
        except (OSError, AttributeError):
            pass
        try:
            process.wait(3)
        except subprocess.TimeoutExpired:
            continue
        if sign == signal.SIGTERM:
            time.sleep(0.2)


def pictures(folder, ask, address):
    place = folder / "look"
    place.mkdir()
    page = {"page": address, "width": ask["width"], "height": ask["height"], "wait_ms": 1500, "full_page": False, "scroll_y": 0}
    (place / "request.json").write_text(json.dumps({"firefox": ask["firefox"], "pages": [page]}))
    subprocess.run([sys.executable, "-I", str(folder / "viewpage.py"), str(place)],
                   stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=90)
    made = json.loads((place / "result.json").read_text())[0]
    for name in made.get("shots", []):
        (place / name).rename(folder / name)
    return made


def main():
    folder = pathlib.Path(sys.argv[1]).resolve()
    ask = json.loads((folder / "ask.json").read_text())
    result = {"kind": "text", "output": "", "exit": None, "shots": [], "notes": []}
    if ask.get("page"):
        result.update(kind="page", address=ask["page"])
        made = pictures(folder, ask, str(pathlib.Path(ask["page"]).resolve()))
        result.update({key: made[key] for key in ("shots", "title", "console", "error") if key in made})
        return save(folder, result)
    known = listening()
    env = dict(os.environ, BROWSER="none", FORCE_COLOR="0", NO_COLOR="1", PYTHONUNBUFFERED="1")
    process = subprocess.Popen([ask["shell"], "-c", ask["command"]], stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                               stderr=subprocess.STDOUT, env=env, start_new_session=True)
    printed = Printed(process.stdout, folder / "output.txt")
    until = time.time() + ask["seconds"]
    address = None
    tried = {}
    try:
        while time.time() < until and not (folder / "stop").exists():
            # What it says itself comes first, then any port that was not there before.
            found = [one.replace("0.0.0.0", "127.0.0.1").replace("[::]", "[::1]").rstrip(".,;") for one in ADDRESS.findall(printed.text())]
            found += ["http://127.0.0.1:%d/" % port for port in sorted(listening() - known)]
            for one in dict.fromkeys(found):
                if time.time() - tried.get(one, 0) < 1:
                    continue
                tried[one] = time.time()
                if answers(one):
                    address = one
                    break
            if address:
                break
            if process.poll() is not None:
                printed.thread.join(2)
                # A program that went to the background may still open its port.
                if not listening() - known:
                    result["exit"] = process.returncode
                    break
            time.sleep(0.15)
        else:
            result["notes"].append("It was still running and served no page, so it was ended.")
        if address:
            result.update(kind="page", address=address)
            if ask["firefox"]:
                made = pictures(folder, ask, address)
                result.update({key: made[key] for key in ("shots", "title", "console", "error") if key in made})
            else:
                result["notes"].append("Firefox is needed to take a picture of the page.")
    except Exception as problem:
        result["error"] = str(problem)
    finally:
        end(process)
        printed.thread.join(1)
    result["output"] = printed.text()
    result["cut"] = printed.cut
    save(folder, result)


def save(folder, result):
    beside = folder / "result.part"
    beside.write_text(json.dumps(result))
    beside.replace(folder / "result.json")


main()

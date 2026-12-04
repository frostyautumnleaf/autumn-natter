"""Runs `strata launch` for Autumn Natter and stays as the owner of the server it leaves behind.

`strata launch` starts the server as a background service and returns. This process adopts what
it leaves (Linux "child subreaper"), copies the engine's log to its own output, and stops
everything when it is asked to, or when Autumn Natter itself is gone.

Usage: strata_supervisor.py <strata> <launch arguments...>
       strata_supervisor.py --run <command...>      a server that stays in the foreground
"""

import ctypes
import glob
import os
import signal
import subprocess
import sys
import time

PR_SET_CHILD_SUBREAPER = 36


def descendants():
    """Every live process below this one."""
    parents = {}
    for entry in os.listdir("/proc"):
        if not entry.isdigit():
            continue
        try:
            with open("/proc/%s/stat" % entry, encoding="utf-8", errors="replace") as stat:
                fields = stat.read().rsplit(")", 1)[1].split()
        except (OSError, IndexError):
            continue
        if fields[0] != "Z":
            parents[int(entry)] = int(fields[1])
    found, wave = [], {os.getpid()}
    while wave:
        wave = {pid for pid, parent in parents.items() if parent in wave}
        found.extend(wave)
    return found


def reap():
    try:
        while os.waitpid(-1, os.WNOHANG)[0]:
            pass
    except ChildProcessError:
        pass


def stop_all(strata):
    try:
        subprocess.run([strata, "launch", "--stop"], timeout=40, check=False, stdin=subprocess.DEVNULL)
    except (OSError, subprocess.TimeoutExpired):
        pass
    asked = set()
    late = time.monotonic() + 10
    while True:
        reap()
        left = descendants()
        if not left:
            return
        hard = time.monotonic() >= late
        for pid in left:
            if hard or pid not in asked:
                try:
                    os.kill(pid, signal.SIGKILL if hard else signal.SIGTERM)
                except OSError:
                    pass
                asked.add(pid)
        time.sleep(0.2)


class Tail:
    """Copies what is added to the engine's log files to this process's output."""

    def __init__(self, pattern):
        self.pattern = pattern
        # What an earlier run wrote is not part of this one.
        self.at = {path: os.path.getsize(path) for path in glob.glob(pattern)}

    def copy(self):
        for path in glob.glob(self.pattern):
            try:
                with open(path, encoding="utf-8", errors="replace") as log:
                    start = self.at.get(path, 0)
                    if os.path.getsize(path) < start:
                        start = 0
                    log.seek(start)
                    sys.stdout.write(log.read())
                    self.at[path] = log.tell()
            except OSError:
                continue
        sys.stdout.flush()


def run(command):
    """Own one program that stays in the foreground, and end it with everything it started."""
    ctypes.CDLL(None, use_errno=True).prctl(PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0)
    owner = os.getppid()
    asked = []
    for number in (signal.SIGTERM, signal.SIGINT):
        signal.signal(number, lambda *_: asked.append(True))
    child = subprocess.Popen(command, stdin=subprocess.DEVNULL)
    try:
        while not asked and os.getppid() == owner and child.poll() is None:
            time.sleep(0.2)
        return child.poll() or 0
    finally:
        if child.poll() is None:
            child.terminate()
            try:
                child.wait(timeout=45)
            except subprocess.TimeoutExpired:
                child.kill()
        for pid in descendants():
            try:
                os.kill(pid, signal.SIGKILL)
            except OSError:
                pass
        reap()


def main():
    if sys.argv[1] == "--run":
        return run(sys.argv[2:])
    strata, arguments = sys.argv[1], sys.argv[2:]
    ctypes.CDLL(None, use_errno=True).prctl(PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0)
    owner = os.getppid()
    asked_to_stop = []
    for number in (signal.SIGTERM, signal.SIGINT):
        signal.signal(number, lambda *_: asked_to_stop.append(True))

    def stopping():
        return bool(asked_to_stop) or os.getppid() != owner

    state = os.environ.get("XDG_STATE_HOME", "")
    tail = Tail(os.path.join(state, "strata", "launch", "*.engine.log"))
    # A server left by a run that did not end properly is stopped first.
    stop_all(strata)
    code = 0
    try:
        launcher = subprocess.Popen([strata, "launch", *arguments], stdin=subprocess.DEVNULL)
        while not stopping() and launcher.poll() is None:
            tail.copy()
            time.sleep(0.3)
        if stopping():
            return 0
        tail.copy()
        if launcher.returncode:
            return launcher.returncode
        while not stopping():
            reap()
            tail.copy()
            if not descendants():
                print("[natter] the Strata server ended", flush=True)
                code = 1
                break
            time.sleep(0.5)
        return code
    finally:
        stop_all(strata)


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
"""Runs all tests of the core, several of them at the same time.

    python3 tests/parts.py [parts]

The tests of the engine share one folder and take turns, so `cargo test` runs them one after another.
Here they are split into parts, 3 without a number, and each part works in a copy of the files with a
folder of its own. Every test is run once, as with `cargo test`: what was run is counted at the end.
"""

import json
import os
import re
import shutil
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
COPIES = Path(os.environ.get("RUNNER_TEMP") or ROOT / "target") / "natter-parts"
LONGEST = 900
# A command line on Windows ends at 32,000 letters.
LINE = 24_000


def built():
    """The programs with the tests: that of the core itself, and those in tests/."""
    made = subprocess.run(
        ["cargo", "test", "-p", "autumn-natter-core", "--no-run", "--message-format=json-render-diagnostics"],
        cwd=ROOT, stdout=subprocess.PIPE, text=True, encoding="utf-8",
    )
    if made.returncode:
        sys.exit(made.returncode)
    core, others = None, []
    for line in made.stdout.splitlines():
        one = json.loads(line) if line.startswith("{") else {}
        if one.get("executable") and one.get("profile", {}).get("test"):
            if "lib" in one["target"]["kind"]:
                core = one["executable"]
            else:
                others.append((one["target"]["name"], one["executable"]))
    if not core:
        sys.exit("The tests of the core were not built")
    return core, others


def lines_of(names):
    """The names in as many command lines as they need."""
    out, room = [[]], LINE
    for name in names:
        if len(name) + 3 > room:
            out.append([])
            room = LINE
        out[-1].append(name)
        room -= len(name) + 3
    return out


def run(what, program, args, folder):
    env = {key: value for key, value in os.environ.items() if key != "NATTER_DESKTOP_TEST"}
    begun = time.time()
    try:
        done = subprocess.run([program, *args], cwd=folder, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=LONGEST)
        code, said = done.returncode, done.stdout
    except subprocess.TimeoutExpired as late:
        code, said = "still running", late.stdout or b""
    said = said.decode("utf-8", "replace")
    count = [sum(int(one) for one in re.findall(rf"^test result: .*?(\d+) {word}", said, re.M)) for word in ("passed", "failed", "ignored")]
    print(f"{what:22} {time.time() - begun:4.0f} s  {count[0]} passed, {count[1]} failed, {count[2]} ignored{'' if code == 0 else f'  ENDED WITH {code}'}", flush=True)
    if code != 0:
        # What passed is not told, and everything else is.
        print("\n".join(line for line in said.splitlines() if not re.match(r"test \S+ \.\.\. (ok|ignored)", line)), flush=True)
    return code == 0, count


def main():
    parts = int(sys.argv[1]) if len(sys.argv) > 1 else 3
    core, others = built()
    listed = subprocess.run([core, "--list"], cwd=ROOT, stdout=subprocess.PIPE, text=True, encoding="utf-8", check=True).stdout
    names = [line[: -len(": test")] for line in listed.splitlines() if line.endswith(": test")]
    engine = [one for one in names if one.startswith("engine::")]
    files = subprocess.run(["git", "ls-files", "-co", "--exclude-standard"], cwd=ROOT, stdout=subprocess.PIPE, text=True, encoding="utf-8", check=True).stdout.splitlines()
    shutil.rmtree(COPIES, ignore_errors=True)

    def part_of_the_engine(at):
        folder = COPIES / str(at)
        for one in files:
            if (ROOT / one).is_file():
                (folder / one).parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(ROOT / one, folder / one)
        return [run(f"engine, part {at + 1}", core, ["--exact", "--test-threads", "2", *some], folder) for some in lines_of(engine[at::parts])]

    def the_rest():
        return [run("the rest of the core", core, ["--exact", *some], ROOT) for some in lines_of([one for one in names if not one.startswith("engine::")])]

    def programs():
        return [run(name, program, [], ROOT) for name, program in others]

    with ThreadPoolExecutor() as pool:
        work = [pool.submit(part_of_the_engine, at) for at in range(parts)] + [pool.submit(the_rest), pool.submit(programs)]
        made = [one.result() for one in work]
    shutil.rmtree(COPIES, ignore_errors=True)
    ran = sum(sum(count) for some in made[:-1] for _, count in some)
    print(f"{ran} of {len(names)} tests of the core were run, and {len(others)} programs")
    if ran != len(names) or not all(good for some in made for good, _ in some):
        sys.exit("NOT PASSED")


main()

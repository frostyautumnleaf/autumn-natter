# The driver of the view_html tool and of the looks at a design (src/viewpage.rs). It opens the
# pages of a request in a headless Firefox of its own, speaks Marionette to it, and writes the
# pictures and what each page reported into the folder it is given. It runs under the sandbox of
# the chat when the sandbox is on, so a page reaches what a command of the chat reaches and no
# more.
#
# Usage: python3 viewpage.py FOLDER, where FOLDER holds request.json.
import base64
import json
import os
import pathlib
import re
import socket
import subprocess
import sys
import time

# The tallest page or element taken as one picture, and the most pixels of one.
TALLEST_WHOLE = 16000
MOST_AREA = 20_000_000
# How many screens of a long page are shown when the call does not say which part it wants.
SCREENS = 4

OWN = re.compile(r"console\.\w+: [A-Za-z][\w.]*:( |$)")

PREFS = {
    "marionette.port": 0,
    # What the page writes to its console comes out on the output of the browser.
    "devtools.console.stdout.content": True,
    # A browser started for one picture asks nothing of the web on its own behalf.
    "app.update.disabledForTesting": True,
    "browser.aboutwelcome.enabled": False,
    "browser.safebrowsing.malware.enabled": False,
    "browser.safebrowsing.phishing.enabled": False,
    "browser.safebrowsing.downloads.enabled": False,
    "browser.shell.checkDefaultBrowser": False,
    "browser.startup.homepage_override.mstone": "ignore",
    "datareporting.policy.dataSubmissionEnabled": False,
    "datareporting.healthreport.uploadEnabled": False,
    "extensions.getAddons.cache.enabled": False,
    "extensions.update.enabled": False,
    "media.gmp-manager.updateEnabled": False,
    "network.captive-portal-service.enabled": False,
    "network.connectivity-service.enabled": False,
    "toolkit.telemetry.reportingpolicy.firstRun": False,
}

# Errors the page's own scripts ran into, read with the rights of the browser. What the page wrote
# to its console itself is read from the output of the browser.
CONSOLE = """
const out = [];
for (const m of Services.console.getMessageArray()) {
  if (m instanceof Ci.nsIScriptError && m.sourceName.startsWith("file:")
      && !(m.flags & Ci.nsIScriptError.warningFlag) && m.category.includes("javascript")) {
    out.push(m.errorMessage + " (" + decodeURIComponent(m.sourceName.split("/").pop()) + ":" + m.lineNumber + ")");
  }
}
return out;
"""

SIZE = """
const frame = window.gBrowser.selectedBrowser;
for (const [name, value] of [["width", arguments[0]], ["height", arguments[1]]]) {
  for (const key of [name, "min-" + name, "max-" + name]) {
    frame.style.setProperty(key, value + "px", "important");
  }
}
frame.style.setProperty("flex", "none", "important");
"""

MEASURE = """
const root = document.documentElement;
return {
  title: document.title,
  width: Math.max(root.scrollWidth, document.body ? document.body.scrollWidth : 0),
  height: Math.max(root.scrollHeight, document.body ? document.body.scrollHeight : 0),
  inner: [window.innerWidth, window.innerHeight],
  broken: Array.from(document.images).filter(i => i.complete && !i.naturalWidth)
    .map(i => (i.getAttribute("src") || "").slice(0, 120)).slice(0, 8),
};
"""


class Marionette:
    def __init__(self, port):
        self.sock = socket.create_connection(("127.0.0.1", port), timeout=30)
        self.held = b""
        self.number = 0
        self.read()  # the greeting

    def read(self):
        while b":" not in self.held:
            self.more()
        size, self.held = self.held.split(b":", 1)
        size = int(size)
        while len(self.held) < size:
            self.more()
        body, self.held = self.held[:size], self.held[size:]
        return json.loads(body)

    def more(self):
        got = self.sock.recv(1 << 16)
        if not got:
            raise RuntimeError("the browser closed the connection")
        self.held += got

    def ask(self, name, params=None):
        self.number += 1
        body = json.dumps([0, self.number, name, params or {}]).encode()
        self.sock.sendall(str(len(body)).encode() + b":" + body)
        _, _, error, result = self.read()
        if error:
            raise RuntimeError(error.get("message") or error.get("error"))
        return result

    def run(self, script, args=()):
        return self.ask("WebDriver:ExecuteScript", {"script": script, "args": list(args)})["value"]


def port_of(profile, process):
    place = profile / "MarionetteActivePort"
    until = time.time() + 30
    while time.time() < until:
        if process.poll() is not None:
            break
        try:
            return int(place.read_text().strip())
        except (OSError, ValueError):
            time.sleep(0.05)
    raise RuntimeError("Firefox did not start")


def address_of(page):
    # A page is a file, or what a program on this computer serves.
    return page if page.startswith(("http://", "https://")) else pathlib.Path(page).as_uri()


def look(page, request, folder, number):
    wide, high = request["width"], request["height"]
    # A window of the browser is never narrower than 500 pixels, so the window is made larger than
    # asked and the frame the page is drawn in is given the size.
    page.ask("WebDriver:SetWindowRect", {"width": max(wide, 500) + 100, "height": high + 200})
    page.ask("Marionette:SetContext", {"value": "chrome"})
    page.run(SIZE, [wide, high])
    # What the page before this one ran into is not said again.
    page.run("Services.console.reset();")
    page.ask("Marionette:SetContext", {"value": "content"})
    result = {"notes": [], "shots": []}
    try:
        page.ask("WebDriver:Navigate", {"url": address_of(request["page"])})
    except RuntimeError as problem:
        result["notes"].append("The page did not finish loading: %s" % problem)
    time.sleep(request["wait_ms"] / 1000)
    measured = page.run(MEASURE)
    result.update(measured)

    def keep(made):
        name = "shot-%d-%d.png" % (number, len(result["shots"]))
        (folder / name).write_bytes(base64.b64decode(made["value"]))
        result["shots"].append(name)

    def screen(y):
        page.run("window.scrollTo(0, arguments[0]);", [y])
        time.sleep(0.15)
        at = page.run("return Math.round(window.scrollY);")
        keep(page.ask("WebDriver:TakeScreenshot", {"full": False}))
        return at

    script = request.get("script")
    if script:
        try:
            page.run(script)
        except RuntimeError as problem:
            result["notes"].append("The script given failed: %s" % problem)
        time.sleep(request["wait_ms"] / 1000)
        result.update(page.run(MEASURE))
    if request.get("facts"):
        try:
            result["facts"] = page.run(request["facts"])
        except RuntimeError as problem:
            result["notes"].append("The page could not be measured: %s" % problem)
    selector = request.get("selector")
    if selector:
        count = page.run("return document.querySelectorAll(arguments[0]).length;", [selector])
        if not count:
            raise RuntimeError("no element of the page matches the selector %r" % selector)
        found = page.ask("WebDriver:FindElement", {"using": "css selector", "value": selector})
        element = found.get("value", found)
        box = page.run(
            "const r = arguments[0].getBoundingClientRect();"
            "return [r.width, r.height, r.left + window.scrollX, r.top + window.scrollY];", [element])
        if box[0] < 1 or box[1] < 1:
            raise RuntimeError("the element %r has no size on the page, so there is nothing to see of it" % selector)
        if box[0] * box[1] > MOST_AREA or box[1] > TALLEST_WHOLE:
            raise RuntimeError("the element %r is too large for one picture; use scroll_y to see it screen by screen" % selector)
        keep(page.ask("WebDriver:TakeScreenshot", {"id": next(iter(element.values())), "full": False}))
        result["element"] = {"matches": count, "box": [round(v) for v in box]}
    elif request.get("scroll_y") is not None:
        result["shown"] = [screen(request["scroll_y"])]
    elif request.get("full_page"):
        if result["height"] > TALLEST_WHOLE:
            raise RuntimeError("the page is %d pixels tall, too tall for one picture; leave full_page out or use scroll_y" % result["height"])
        keep(page.ask("WebDriver:TakeScreenshot", {"full": True}))
        result["whole"] = True
    elif result["height"] <= 2 * result["inner"][1]:
        # A page a little taller than the window is still read well as one picture.
        keep(page.ask("WebDriver:TakeScreenshot", {"full": True}))
        result["whole"] = True
    else:
        tall = result["inner"][1]
        shown = []
        for n in range(SCREENS):
            if n * tall >= result["height"]:
                break
            at = screen(n * tall)
            if at in shown:
                result["shots"].pop()
                break
            shown.append(at)
        result["shown"] = shown

    page.ask("Marionette:SetContext", {"value": "chrome"})
    try:
        result["console"] = page.run(CONSOLE)
    except RuntimeError as problem:
        result["notes"].append("The console of the page could not be read: %s" % problem)
    page.ask("Marionette:SetContext", {"value": "content"})
    return result


def main():
    folder = pathlib.Path(sys.argv[1]).resolve()
    request = json.loads((folder / "request.json").read_text())
    profile = folder / "profile"
    profile.mkdir()
    (profile / "user.js").write_text("".join(
        "user_pref(%s, %s);\n" % (json.dumps(key), json.dumps(value)) for key, value in PREFS.items()))
    env = dict(os.environ, HOME=str(folder), MOZ_HEADLESS="1", MOZ_CRASHREPORTER_DISABLE="1",
               MOZ_REMOTE_ALLOW_SYSTEM_ACCESS="1")
    process = subprocess.Popen(
        [request["firefox"], "--headless", "--no-remote", "--profile", str(profile), "--marionette",
         "--remote-allow-system-access"],
        stdin=subprocess.DEVNULL, stdout=(folder / "output.txt").open("wb"), stderr=subprocess.DEVNULL, env=env)
    done = []
    try:
        page = Marionette(port_of(profile, process))
        page.ask("WebDriver:NewSession", {
            "unhandledPromptBehavior": "dismiss",
            "timeouts": {"pageLoad": 20000, "script": 10000},
        })
        printed = folder / "output.txt"
        for number, one in enumerate(request["pages"]):
            start = printed.stat().st_size
            try:
                result = look(page, one, folder, number)
            except RuntimeError as problem:
                result = {"error": str(problem)}
                page.ask("Marionette:SetContext", {"value": "content"})
            with printed.open("rb") as held:
                held.seek(start)
                lines = held.read().decode(errors="replace").splitlines()
            # The browser's own messages start with the bare name of a part of it, as "RSLoader:"; what a
            # page writes comes quoted or in brackets.
            here = address_of(one["page"]).rsplit("/", 1)[0] + "/"
            said = [line.replace(here, "")[:300] for line in lines
                    if line.startswith(("console.error:", "console.warn:")) and not OWN.match(line)]
            result["console"] = (said + result.get("console", []))[:20]
            done.append(result)
            (folder / "result.json").write_text(json.dumps(done))
    except Exception as problem:  # every failure is told to the model in words
        done.append({"error": str(problem)})
    finally:
        process.kill()
        process.wait()
    (folder / "result.json").write_text(json.dumps(done))


main()

"""The Python of one chat. It reads one JSON line for each call from its input, runs the code with the variables the calls
before it left, and answers in JSON lines: {"out": text} for what is printed, and one {"done": ...} at the end of the call."""

import ast, base64, builtins, codecs, io, json, linecache, os, queue, signal, sys, threading, traceback, types

MOST_PRINTED = 400_000
MOST_VALUE = 20_000
MOST_PICTURES = 8

# What a call may use without an import. A name of the chat's own always comes first.
READY = {
    "np": "numpy", "sp": "sympy", "plt": "matplotlib.pyplot", "mpl": "matplotlib", "mp": "mpmath",
    **{name: name for name in (
        "numpy sympy matplotlib mpmath math cmath statistics random fractions decimal itertools functools collections operator "
        "json csv re os sys time datetime pathlib string textwrap io glob shutil").split()},
}

if sys.platform != "win32":
    import resource
    limit = int(os.environ.pop("NATTER_MEMORY", "0"))
    if limit and sys.platform == "linux":
        resource.setrlimit(resource.RLIMIT_DATA, (limit, limit))
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))

# The two pipes of the program are kept for the calls alone. What the code prints, or a program it starts, goes into a pipe of
# its own, and what they read is empty.
asked = os.fdopen(os.dup(0), "rb")
answers = os.fdopen(os.dup(1), "wb")
nothing = os.open(os.devnull, os.O_RDONLY)
os.dup2(nothing, 0)
printed, into = os.pipe()
os.dup2(into, 1)
os.dup2(into, 2)
os.close(into)
sys.stdin = open(0, "r", closefd=False)
sys.stdout = open(1, "w", encoding="utf-8", errors="replace", buffering=1, closefd=False)
sys.stderr = open(2, "w", encoding="utf-8", errors="replace", buffering=1, closefd=False)

answering = threading.Lock()


def answer(**words):
    line = json.dumps(words).encode() + b"\n"
    with answering:
        answers.write(line)
        answers.flush()


class Printed:
    """What is printed goes out as it comes. A mark that nobody else can know tells where the output of a call ends."""

    def __init__(self):
        self.mark = b"\0" + os.urandom(16).hex().encode() + b"\0"
        self.seen = threading.Event()
        self.sent = self.lost = 0
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        decoder, held = codecs.getincrementaldecoder("utf-8")("replace"), b""
        while True:
            some = os.read(printed, 65536)
            if not some:
                return
            held += some
            while (at := held.find(self.mark)) >= 0:
                self.tell(decoder.decode(held[:at]))
                held = held[at + len(self.mark):]
                self.seen.set()
            # The start of a mark may be at the end of what was read.
            at = held.rfind(b"\0", -len(self.mark))
            keep = len(held) - at if at >= 0 and self.mark.startswith(held[at:]) else 0
            self.tell(decoder.decode(held[:len(held) - keep]))
            held = held[len(held) - keep:]

    def tell(self, text):
        room = max(0, MOST_PRINTED - self.sent)
        self.lost += max(0, len(text) - room)
        text = text[:room]
        self.sent += len(text)
        if text:
            answer(out=text)

    def end(self):
        """Wait until everything printed so far is out, and say how much was left out."""
        for stream in (sys.stdout, sys.stderr):
            try:
                stream.flush()
            except Exception:
                pass
        self.seen.clear()
        os.write(1, self.mark)
        self.seen.wait(5)
        lost, self.sent, self.lost = self.lost, 0, 0
        return lost


out = Printed()
calls = queue.Queue()
home = types.ModuleType("__main__")
sys.modules["__main__"] = home
names = home.__dict__
names["__builtins__"] = builtins
busy = False


def listen():
    for line in asked:
        call = json.loads(line)
        if not call.get("stop"):
            calls.put(call)
        elif busy:
            if sys.platform == "win32":
                import _thread
                _thread.interrupt_main()
            else:
                signal.pthread_kill(threading.main_thread().ident, signal.SIGINT)
    # The program is gone, so nobody is left to run anything for.
    os._exit(0)


def short(value):
    """A value in a few words: its type, and its size or what it is."""
    kind = type(value).__name__
    shape = getattr(value, "shape", None)
    if isinstance(shape, tuple):
        return f"{kind} {'x'.join(map(str, shape)) or 'scalar'}"
    if isinstance(value, (bool, int, float, complex, str)):
        text = repr(value)
        return text if len(text) <= 40 else f"{kind}, {len(value)} characters" if isinstance(value, str) else kind
    try:
        return f"{kind} of {len(value)}"
    except Exception:
        return kind


def shown(value):
    """The value of the last line, as a notebook shows it. An expression of sympy is shown in the form it can be typed in again."""
    text = repr(value)
    return text if len(text) <= MOST_VALUE else f"{text[:MOST_VALUE]}\n... ({len(text) - MOST_VALUE} more characters)"


def picture_of(value):
    try:
        from PIL import Image
    except Exception:
        return None
    if not isinstance(value, Image.Image):
        return None
    made = io.BytesIO()
    value = value if value.mode in ("RGB", "RGBA", "L") else value.convert("RGB")
    value.thumbnail((2000, 2000))
    value.save(made, "PNG")
    return made.getvalue()


def pictures():
    """Every figure the call left open, as a PNG."""
    plt = sys.modules.get("matplotlib.pyplot")
    if plt is None:
        return [], 0
    numbers, made = plt.get_fignums(), []
    for number in numbers[:MOST_PICTURES]:
        figure, room = plt.figure(number), io.BytesIO()
        wide, high = figure.get_size_inches()
        figure.savefig(room, format="png", dpi=min(110, 2000 / max(wide, high, 1)), bbox_inches="tight")
        made.append(room.getvalue())
    plt.close("all")
    return made, len(numbers) - len(made)


def make_ready(tree):
    """Import what the code uses by the usual short name and never imported."""
    used = {one.id for one in ast.walk(tree) if isinstance(one, ast.Name) and isinstance(one.ctx, ast.Load)}
    for name in used & READY.keys() - names.keys():
        try:
            __import__(READY[name])
            names[name] = sys.modules[READY[name]]
        except ImportError:
            pass
    if "matplotlib" in sys.modules or used & {"plt"}:
        import matplotlib.pyplot
        # A figure is shown at the end of the call, so there is nothing to show before.
        matplotlib.pyplot.show = lambda *args, **more: None


def bound(tree):
    """The names the code gives a value at its top."""
    found = []
    for line in tree.body:
        for one in ast.walk(line) if isinstance(line, (ast.Assign, ast.AnnAssign, ast.AugAssign, ast.For, ast.With)) else ():
            if isinstance(one, ast.Name) and isinstance(one.ctx, ast.Store) and one.id not in found:
                found.append(one.id)
        if isinstance(line, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
            found.append(line.name)
    return found


def shorten(said):
    """Leaves the lines of the chat's own code in a fault, and of what is inside a library where it
    ends: the rest is long and leads nowhere."""
    seen = []
    while said is not None and said not in seen:
        seen.append(said)
        own = [at for at, one in enumerate(said.stack) if one.filename.startswith("<call ")]
        kept = [said.stack[at] for at in own]
        # What comes before the code of the chat is this program.
        if (own or len(seen) > 1) and len(said.stack) and said.stack[-1] not in kept:
            kept.append(said.stack[-1])
        for one in kept:
            one.filename = one.filename.rpartition("site-packages" + os.sep)[2]
        said.stack = traceback.StackSummary.from_list(kept)
        said = said.__cause__ or said.__context__


def run(number, code):
    file, told = f"<call {number}>", {"ok": True}
    linecache.cache[file] = (len(code), None, code.splitlines(True), file)
    made, tree = [], None
    global busy
    try:
        tree = ast.parse(code, file)
        last = tree.body.pop() if tree.body and isinstance(tree.body[-1], ast.Expr) and not code.rstrip().endswith(";") else None
        busy = True
        make_ready(ast.parse(code, file))
        exec(compile(tree, file, "exec"), names)
        if last is not None:
            value = eval(compile(ast.Expression(last.value), file, "eval"), names)
            if value is not None:
                names["_"] = value
                picture = picture_of(value)
                if picture:
                    made.append(picture)
                elif not (type(value).__module__.startswith("matplotlib") or
                          isinstance(value, (list, tuple)) and value and all(type(one).__module__.startswith("matplotlib") for one in value)):
                    told["value"] = shown(value)
        tree = ast.parse(code, file)
    except KeyboardInterrupt:
        told = {"ok": False, "stopped": True}
    except SystemExit:
        pass
    except BaseException as fault:
        said = traceback.TracebackException.from_exception(fault, capture_locals=False)
        shorten(said)
        text = "".join(said.format()).rstrip()
        told = {"ok": False, "fault": text if len(text) < 6000 else text[:2500] + "\n...\n" + text[-3000:]}
        if isinstance(fault, ModuleNotFoundError):
            told["missing"] = fault.name
    finally:
        busy = False
    try:
        drawn, more = pictures()
        made += drawn
        if more:
            told["more"] = more
    except Exception as fault:
        told.setdefault("fault", f"A figure could not be drawn: {type(fault).__name__}: {fault}")
        told["ok"] = False
    told["lost"] = out.end()
    if tree is not None and told["ok"]:
        told["set"] = [f"{name} ({short(names[name])})" for name in bound(tree) if name in names and not name.startswith("_")][:12]
    told["pictures"] = [base64.b64encode(one).decode() for one in made]
    answer(done=number, **told)


def main():
    # The list of the fonts was made with the program: making it takes seconds.
    room, kept = os.environ.get("MPLCONFIGDIR"), os.environ.get("NATTER_FONTS")
    if room and kept and os.path.isdir(kept):
        import shutil
        os.makedirs(room, exist_ok=True)
        for one in os.listdir(kept):
            if one.startswith("fontlist"):
                shutil.copy(os.path.join(kept, one), room)
    # The code of a chat finds the files of the folder it works in, as a script there would.
    sys.path.insert(0, os.getcwd())
    threading.Thread(target=listen, daemon=True).start()
    answer(ready=sys.version.split()[0])
    while True:
        try:
            call = calls.get()
            run(call["id"], call["code"])
        except KeyboardInterrupt:
            pass


main()

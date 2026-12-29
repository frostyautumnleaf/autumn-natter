# What the programs of the test desktop tell of themselves, every few seconds: to find out why a
# window is told as empty.
import time, gi
gi.require_version('Atspi', '2.0')
from gi.repository import Atspi

def line(a, deep):
    try: r = a.get_extents(Atspi.CoordType.WINDOW); at = f'{r.x},{r.y} {r.width}x{r.height}'
    except Exception as e: at = 'no place'
    states = [s.value_nick for s in a.get_state_set().get_states() if s.value_nick in ('active', 'showing', 'visible', 'iconified', 'focused', 'defunct')]
    print('  ' * deep + f'{a.get_role_name()} {a.get_name()!r} {at} children {a.get_child_count()} {" ".join(states)}', flush=True)

def stage(a, deep=1):
    """GNOME lists on its stage where every window is drawn, the topmost last."""
    for c in range(min(a.get_child_count(), 60)):
        part = a.get_child_at_index(c)
        if part is None: continue
        r = part.get_extents(Atspi.CoordType.SCREEN)
        if part.get_name() or (r.width > 100 and r.height > 100) or 'surface' in (part.get_name() or ''): line(part, deep)
        if deep < 9: stage(part, deep + 1)

for turn in range(40):
    print(f'==== {time.strftime("%H:%M:%S")}', flush=True)
    try:
        desk = Atspi.get_desktop(0)
        for i in range(desk.get_child_count()):
            app = desk.get_child_at_index(i)
            if app is None: continue
            print(f'{app.get_name()!r} by {app.get_toolkit_name()} {app.get_toolkit_version()}, {app.get_child_count()} windows', flush=True)
            for w in range(min(app.get_child_count(), 6)):
                top = app.get_child_at_index(w)
                if top is None: continue
                line(top, 1)
                for c in range(min(top.get_child_count(), 8)):
                    if top.get_child_at_index(c) is not None: line(top.get_child_at_index(c), 2)
    except Exception as e:
        print('tree.py:', e, flush=True)
    try:
        if turn in (1, 3, 5, 9, 15, 20):
            for i in range(desk.get_child_count()):
                app = desk.get_child_at_index(i)
                if app is not None and app.get_name() == 'gnome-shell': print('the whole stage:', flush=True); stage(app)
    except Exception as e:
        print('tree.py:', e, flush=True)
    time.sleep(3)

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
    time.sleep(6)

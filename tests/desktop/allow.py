# Nobody sits at the test desktop: says yes to GNOME's question whether a program may see the
# screens and use the pointer. For the tests only.
import time, gi
gi.require_version('Atspi', '2.0')
from gi.repository import Atspi

def walk(a, depth=0):
    if a is None or depth > 14: return
    yield a
    for i in range(min(a.get_child_count(), 60)):
        yield from walk(a.get_child_at_index(i), depth + 1)

told, pressed, until = '', set(), time.time() + 150
while time.time() < until:
    time.sleep(.5)
    try:
        desk = Atspi.get_desktop(0)
        for i in range(desk.get_child_count()):
            app = desk.get_child_at_index(i)
            if app is None or 'portal' not in (app.get_name() or ''): continue
            things = list(walk(app))
            text = '\n'.join(f"  {t.get_role_name()} {t.get_name()!r}" for t in things if t.get_name())
            if text != told: print('the question:', text, sep='\n', flush=True); told = text
            on = lambda t: any(t.get_state_set().contains(s) for s in (Atspi.StateType.CHECKED, Atspi.StateType.PRESSED, Atspi.StateType.SELECTED))
            for t in things:
                name, role = (t.get_name() or '').lower(), t.get_role_name()
                act = t.get_action_iface()
                if not act or not act.get_n_actions(): continue
                if role in ('switch', 'toggle button', 'check box', 'list item', 'push button', 'button') and not on(t) and ('interaction' in name or 'monitor' in name or 'screen' in name or 'virtual' in name) and (name, role) not in pressed:
                    pressed.add((name, role)); print('choosing', role, name, act.do_action(0), flush=True); time.sleep(.3)
            for t in things:
                if (t.get_name() or '').lower() in ('share', 'allow') and t.get_action_iface() and t.get_state_set().contains(Atspi.StateType.SENSITIVE):
                    print('pressing', t.get_name(), t.get_action_iface().do_action(0), flush=True); time.sleep(1); break
    except Exception as e:
        print('allow.py:', e, flush=True)

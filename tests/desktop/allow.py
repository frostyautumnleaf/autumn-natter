# Nobody sits at the test desktop: says yes to GNOME's question whether a program may see the
# screens and use the pointer. For the tests only, on a desktop that exists for nothing else.
import time, gi
gi.require_version('Atspi', '2.0')
from gi.repository import Atspi

def walk(a, deep=0, over=''):
    if a is None or deep > 24: return
    name = a.get_name() or ''
    yield a, deep, over
    for i in range(min(a.get_child_count(), 60)):
        yield from walk(a.get_child_at_index(i), deep + 1, over + '/' + name)

def on(a): return any(a.get_state_set().contains(s) for s in (Atspi.StateType.CHECKED, Atspi.StateType.PRESSED, Atspi.StateType.SELECTED))
def able(a): return a.get_state_set().contains(Atspi.StateType.SENSITIVE) and a.get_action_iface() is not None and a.get_action_iface().get_n_actions() > 0

told, pressed, until = '', set(), time.time() + 500
while time.time() < until:
    time.sleep(.5)
    try:
        desk, asked = Atspi.get_desktop(0), False
        for i in range(desk.get_child_count()):
            app = desk.get_child_at_index(i)
            if app is None or 'portal' not in (app.get_name() or '') or app.get_child_count() == 0: continue
            things = list(walk(app)); asked = True
            text = '\n'.join('  ' * d + f'{t.get_role_name()} {t.get_name()!r}{" on" if on(t) else ""}{" can be used" if able(t) else ""}' for t, d, _ in things)
            if text != told: print('the question:', text, sep='\n', flush=True); told = text
            chosen = False
            for n, (t, d, over) in enumerate(things):
                name, role = (t.get_name() or '').lower(), t.get_role_name()
                # The switch for the pointer, and every screen.
                wanted = (role == 'switch' and 'interaction' in name) or (role in ('toggle button', 'check box', 'list item', 'button', 'push button') and name not in ('share', 'cancel', 'close') and ('display' in over.lower() or 'monitor' in name or 'virtual' in name))
                if wanted and able(t) and not on(t) and n not in pressed:
                    pressed.add(n); chosen = True; print('choosing', role, name, t.get_action_iface().do_action(0), flush=True); time.sleep(.4)
            if chosen: continue
            for t, d, over in things:
                if (t.get_name() or '').lower() in ('share', 'allow') and able(t):
                    print('pressing', t.get_name(), t.get_action_iface().do_action(0), flush=True); time.sleep(1.5); break
        if not asked: pressed.clear()
    except Exception as e:
        print('allow.py:', e, flush=True)

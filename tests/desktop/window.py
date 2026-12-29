# The window of tests/real_desktop.rs for Linux (GTK 3).
import gi
gi.require_version('Gtk', '3.0')
from gi.repository import Gtk

window = Gtk.Window(title='Harbour window', default_width=520, default_height=480)
said, vessel, berth, night, book = Gtk.Label(label='Nothing yet', xalign=0), Gtk.Entry(), Gtk.ComboBoxText(), Gtk.CheckButton(label='Overnight'), Gtk.Button(label='Book')
say = lambda text: said.set_text(text)
for n in ('12', '13', '14'): berth.append_text(n)
berth.set_active(0); berth.get_accessible().set_name('Berth'); vessel.get_accessible().set_name('Vessel')
book.connect('clicked', lambda _: say(f"Booked {vessel.get_text()} at {berth.get_active_text()}{' overnight' if night.get_active() else ''}"))
bar, tools, menu = Gtk.MenuBar(), Gtk.MenuItem(label='Tools'), Gtk.Menu()
for name, text in (('Clear', 'Cleared'), ('Print', 'Printed')):
    item = Gtk.MenuItem(label=name); item.connect('activate', lambda _, t=text: say(t)); menu.append(item)
tools.set_submenu(menu); bar.append(tools)
store = Gtk.ListStore(str)
for i in range(1, 61): store.append([f'Ship {i}'])
ships = Gtk.TreeView(model=store, headers_visible=False); ships.append_column(Gtk.TreeViewColumn('Name', Gtk.CellRendererText(), text=0)); ships.get_accessible().set_name('Ships')
def chose(selection):
    model, at = selection.get_selected()
    if at: say('Chose ' + model[at][0])
ships.get_selection().unselect_all(); ships.get_selection().connect('changed', chose)
scroll = Gtk.ScrolledWindow(min_content_height=140); scroll.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.ALWAYS); scroll.add(ships)
drawn = Gtk.DrawingArea(height_request=90)
def draw(_, c):
    c.set_source_rgb(1, 1, 1); c.paint(); c.set_source_rgb(0, 0, 0); c.set_font_size(18); c.move_to(24, 50); c.show_text('Gusts up to 38 knots')
drawn.connect('draw', draw)
row = lambda *all: [box := Gtk.Box(spacing=8), [box.pack_start(w, False, False, 0) for w in all]][0]
refund = Gtk.Button(label='Refund', sensitive=False)
page = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
for w in (bar, said, row(Gtk.Label(label='Vessel'), vessel, Gtk.Label(label='Berth'), berth), row(night, book, refund), scroll, drawn): page.pack_start(w, False, False, 0)
window.add(page); window.connect('destroy', Gtk.main_quit); window.show_all(); Gtk.main()

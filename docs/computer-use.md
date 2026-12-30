# Computer use in Autumn Natter

This document is for whoever works on the computer use next, a person or a model. It says what it is, how it is built, why it is built so, and what to look out for. The code is in `src/computer/`, `src/engine/computer_use.rs` and `frontend/computer-use.js`.

## In short

- The model works with programs the way a person does: it reads what the windows show, moves a pointer, clicks and types.
- **It reads a list, not pictures.** The list comes from the system's accessibility service. What programs only draw is read by text recognition on the processor and put into the same list.
- After every action the model is told **only what changed**.
- Pictures exist, but looking at one costs a reason (`why`).
- **Nothing is pressed "from afar".** There is no "invoke button" command: the pointer flies to the thing and clicks it, a text box is clicked before anything is typed.
- **The model talks on the screen, not in the chat.** Short words appear beside what they are about, a small dot writes them, and they go by themselves. The window keeps the list of steps.
- There are two desktops: the **user's own** (window "Computer use" in the side bar) and a **private workspace** per chat (Tools menu, Linux only).
- It runs on Linux (KDE, Sway and relatives, X11, GNOME), Windows and macOS, with any number of screens.
- "Browser use" is another tool with code of its own (`src/agentic.rs`). It reads web pages in a panel of Autumn Natter and has nothing to do with this.

## What the model sees

```
Screens from left to right: 1 (1600×900, main), 2 (1920×1080)
w1 Firefox “Harbour page — Mozilla Firefox” (in front, screen 1)
w2 KWrite “Untitled” (screen 2)

w1 Firefox “Harbour page — Mozilla Firefox” (in front, screen 1):
# Navigation
button [9] Sidebars; [10] Back (disabled)
text box [14] Search with Google or enter address = “file:///…”
# page
text box [72] Vessel = empty
choice [73] Berth = “12”
checkbox [74] Overnight (off)
# page › Ships
item [77] Ship 1; [78] Ship 2
# page
drawn area [83] no name 462×92
seen [84] Sound horn; [85] Gusts up to 38 knots
```

- `w1` is a window. `[72]` is a thing; the number stays as long as the thing is there.
- `#` lines are the parts of the window. Things of one kind and part share a line.
- `seen` is text that was read from the picture. It is used like anything else.
- `(60 rows)` behind a list: it has so many. Only what is in sight is told; a stretch that was scrolled past unread is named, so the model does not take a gap for the end.
- After an action: `+` is new, `~` is different, `gone` is no longer there. `in sight again, as before: 77–82` stands for things the model has read already.
- The icons on the desktop are in the list as well (`desktop with its icons`), where no window covers them. When none is in sight, the names of what lies on the desktop are told once.
- When nothing readable changed but the picture did (a box ticked in a game), the answer says so.

An ordinary step costs 20 to 80 tokens. A picture of a screen costs 1000 and more.

## The tools

They all begin with `pc_`. The definitions are in `tools.rs` (`offered`), the reading of a call in `tools::read`.

| Tool | What it does |
| --- | --- |
| `pc_objective` | What the model does now, 2 to 5 words. Shown in the bar below the companion |
| `pc_list` | Windows and the things in one of them. `find` searches |
| `pc_read` | The whole content of one thing |
| `pc_look` | A picture of one thing, a window, a part, or the screen. `why` is required. Only for models that see |
| `pc_focus` | Only report what happens in one program; `desktop` ends it |
| `pc_open` | Start a program or bring its window to the front; open a file or folder by its name or path |
| `pc_click`, `pc_move`, `pc_drag`, `pc_scroll` | The pointer. `pc_scroll` can stop at words (`until`) |
| `pc_type`, `pc_key` | The keyboard. Typing is refused unless a text box has the keyboard or a program without a list was clicked |
| `pc_wait` | Until words appear or are gone |
| `pc_screen` | Work on another screen (only offered when there are several) |
| `pc_highlight`, `pc_draw`, `pc_draw_erase`, `pc_draw_move`, `pc_note`, `pc_note_clear`, `pc_screenshot` | Show the user something. Real desktop only |

A place is a `target` (a number from the list, or a name), or `x` and `y` from **0 to 1000** across the picture looked at last, else across the screen. Models that count in pixels get pixels (`budget.rs`, `shots.rs`). Some models count in pixels without being asked to: a place past 1000 that fits the screen is taken as pixels, and lines of the same drawing that came before are moved to match (`tools::beyond`, `Session::put_right`). A target written as text, `"7"`, can be thing number 7 or a key that is called 7: when both exist, the model is asked which one.

When several calls come in one message, only the last one carries the changes.

### Opening files

`documents.rs` finds what `pc_open` was asked for: first a path or a file with its ending, then a program, then a file or folder of that name on the desktop, in the home folder and in the usual folders below it. "holiday folder" and "system-settings" find "holiday" and "System Settings". The system's own way opens it (`xdg-open`, `open`, `Invoke-Item`), so it comes up in the program the user chose. Programs and scripts are refused there: opening them would run them. If nothing fits, the model is told what lies on the desktop.

### Talking to the user

Where something can be drawn over the desktop, the model is told to say everything with `pc_note` and never in plain text. How it goes:

- `pc_note` with text alone is what it says now (`Session::tell`). With `name` and a place it is a note that stays beside something.
- **Where**: `free.rs` looks for a place near the thing it names (`target`), else near what it did last in this task. It counts what would be hidden: the things in the list, drawings, notes, the companion, the pointer. If it did nothing yet, the words stand below the companion.
- **How long**: a remark stays about 2.5 seconds and a moment for each letter, last words 5 seconds longer. A line that ends with a question mark stays until the user writes. All of it can be read later in the window's steps.
- The work does not wait for the writing. When the pointer has to go where the words stand, they move.
- `done: true` says that these are the last words; the turn ends without another answer.
- **A model that still answers in plain text** is not lost: `engine.rs` turns the words into such a call. If it wrote nothing but words, that may be the end or a pause in the middle, so it is asked once; at the second time it is the end.
- Numbers of the list mean nothing to the user: `[11]` and "button 11" become the thing's name (`without_numbers`).

On a desktop where nothing can be drawn, the model answers in the window as in every chat.

### Typing to it

A click on the companion opens a box below it (`stage/field.rs`). What is typed there is a message like one from the window (`Engine::hear_the_companion`): it starts a task, answers a question, or is read at the next step while the model works.

- **Keys**: Enter sends, as the round button does; Shift+Enter makes a new line; Escape or another click on the companion closes the box. Ctrl+A and Ctrl+V work as everywhere (Cmd on a Mac). Nothing is lost when it closes: the words are there the next time. After 30 seconds without a key it closes by itself.
- **Whose turn it is** (`field::Turn`): the model holds its hands still while the box is open, so its letters never land in it, and the box only opens between two steps. A step that waited is done when the box closes without a message. After a message it is dropped, and the model is told to read first. It waits 90 seconds at most.
- **A message that cannot be sent**, for example because no model is chosen, comes back into the box, and the bar says why.
- **Its place**: at the bar of the companion, below what the model says there (above it at the lower edge), so a question can be read while it is answered. It stays there while it is open.
- The companion comes with the first task and then waits on the screen as long as the window "Computer use" is open. It says "Click me to type" or "Click me to answer". When the window is closed it goes 8 seconds after the last work.
- **The keyboard**: the box is the only picture over the desktop that takes it (`Sheet::keys`), and gives it back when it closes. On Wayland it is a layer surface of its own, on X11 a window that asks for the focus, inside GNOME a window like any other, on Windows a window without a frame, on macOS a panel that does not bring the program to the front. A click on another window closes it, except on Sway, which leaves the keyboard with the box until it is closed.
- **Letters** come from `libxkbcommon` on Linux (`overlay/letters.rs`), which knows every layout and the accent keys; Ctrl+Shift+U with a letter's number works as in GTK. It is opened at runtime; without it the companion takes no clicks. Input methods for Chinese, Japanese and Korean work on Windows and macOS, not on Linux: there such a message is written in the window.

## How a step runs

1. `engine/computer_use.rs` gets the call and takes the session from the `Keeper`.
2. `Session::run` (`session.rs`) finds the target. If it is not there yet, it waits a moment.
3. The guards: stop button, corner stop, password windows, Autumn Natter itself, disabled things.
4. The stage draws the pointer's flight; the hands do the real movement and the press.
5. `Watcher::settle` waits until the window stands still, then `Watcher::look` reads windows, lists and pictures.
6. `Scene::update` matches the things with those of the look before and keeps their numbers. `Scene::changes` writes the difference.

## The parts

| Part | Files | What to know |
| --- | --- | --- |
| Desktop space | `geometry.rs` | One coordinate space over all screens, in the desktop's own units. Places can be negative. Only pictures are in pixels |
| Windows and screens | `desk/{linux,windows,macos}.rs` | Linux: a KWin script, Sway's and Hyprland's own interfaces, X11. GNOME on Wayland tells it only to screen readers: see below |
| Element list | `access/{linux,windows,macos}.rs`, `tree.rs` | AT-SPI, UI Automation, AXUIElement |
| Putting places right | `align.rs` | Moves lists whose places are off to where their words are in the picture |
| Tidying | `tidy.rs` | Drops fillers and repeated names, finds the headings and open menus |
| Buttons of drawn title bars | `titlebar.rs` | Close, minimise and maximise of bars the desktop draws, found in the picture |
| Going in circles | `rounds.rs` | Notices when a menu is opened and closed again and again, and tells the model |
| Text recognition | `ocr.rs`, `gaps.rs`, `files.rs` | PP-OCRv5 by `rten`, pure Rust, on the processor |
| Scene | `scene.rs`, `watch.rs` | Numbers, changes, the text for the model |
| Hands | `hands/{linux,windows,macos}.rs` | See "The pointer" |
| Pictures | `picture/{linux,windows,macos}.rs` | Leave the model's own pointer out where the system can |
| Stage | `stage/` | Pointer, companion, status bar, the box to type in, drawings, notes |
| Overlay | `overlay/{wayland,x11,windows,macos}.rs` | Windows that lie over everything and let clicks through |
| Workspace | `room.rs`, `showing.rs` | The private desktop |
| Voice | `voice/` | Whisper in plain Rust, off by default |
| Sessions | `keeper.rs`, `machine.rs` | Which desktops are in use; joins the parts for this system |
| Files | `documents.rs`, `programs.rs` | What a name stands for, and opening it |
| Room for words | `free.rs` | Where words hide the least |
| Rules | `rules.rs`, `prompt.rs`, `about.rs` | What is refused, and what the model is told, also about the system and its shortcuts |

### The element list

- **Linux.** AT-SPI over D-Bus, asked for a whole level at once so that a large window takes milliseconds. KDE keeps the service off by default: it is switched on while the desktop is in use and put back after (`access::linux::switch`). Chrome and Electron programs decide at their start; programs opened by the model get `ACCESSIBILITY_ENABLED=1`, and a switch in the window sets it at login (`login.rs`).
- **GNOME on Wayland** tells programs nothing about other windows. Its shell has an element list of its own, though: the windows' places and their order are read there. Programs that tell nothing are found by the shell alone, and the menus of GTK 3 are joined with their drawn popup.
- **Windows.** UI Automation with one cached request per level. Its library sometimes goes round for ever while it puts its own things away at the end of a program. A program that used it ends without that (`computer::leave`), or it would stay behind without a window.
- **macOS.** AXUIElement. Chrome and Electron are asked by `AXManualAccessibility`, taken back at the end. It needs two permissions from the user: Accessibility and Screen Recording.
- **Long lists** are only read where they are in sight. Tables with a million rows cost no more than small ones.

Known faults of toolkits that are worked around:

- GTK 4 leaves out borders in its places (`align::straighten`), and a list can drift further off the longer it is. Words are found again in the picture, and what is off is moved.
- GTK 3 counts open menus from the corner of the menu.
- Firefox wants to be asked in pixels on a scaled screen, and in a narrow tile it is wider than its window. Only the part that can be seen is told.
- Chromium counts its places from the corner of the shadow around its window, and not every desktop says how large that is (`shadow` in `access/linux.rs`).

### Text recognition

- Everything the list knows is painted over first. What still has contrast is read: charts, games, windows without a list.
- The picture is compared with the one before in tiles of 16 pixels. Only what changed is read again, always with whole lines. A look costs about 50 to 100 ms.
- What keeps moving is a film and is not read until it stands still.
- Lines are cut at wide gaps, so the words of a drawn menu bar are separate things.
- Words the model waits for or scrolls to count only when they stand at the same place in two looks, one after the other. A list that still rolls would else be clicked beside the word.
- Below the model's own pointer nothing can be read on Sway, X11 and GNOME. Old lines there count as they were. When something new ends right beside the pointer, there is one look without it (`Stage::away`).
- The models (13 MB for Latin letters, 22 MB for Chinese and Japanese) are fetched once from Hugging Face, checked by their hash.

### The system and its shortcuts

`about.rs` tells the model in its first lines what it works on, such as "Linux (CachyOS) with KDE Plasma 6", and the shortcuts for windows there. Without it a model presses those of a Mac.

- KDE: read from `kglobalshortcutsrc`, so they are the ones the user has set. What is switched off is not told.
- GNOME, Budgie and Cinnamon: read from their settings (`gsettings`).
- Windows and macOS: fixed. Other desktops: only the name.
- They are read again for every task.
- The key with the logo has the name of the desktop: `meta` on KDE, `super` elsewhere on Linux, `win` on Windows; `pc_key` takes them all. With `cmd` for all of them, Qwen3.5-4B pressed `ctrl` instead: 8 of 24 shortcuts were right, against 23 with `meta` and none without the list. The action stands before its keys for the same reason.

### The pointer

The user keeps their own pointer wherever the system allows it.

| System | Way "auto" |
| --- | --- |
| KDE | Touch by KWin's fake input for clicks; the user's pointer stays |
| Sway, Hyprland and others with wlroots protocols | A virtual pointer; the user's is put back |
| X11 | A second pointer (XInput 2), beside the user's |
| GNOME on Wayland | The desktop portal; GNOME asks the user once |
| Windows | Touch injection for plain left clicks, else the mouse is borrowed and put back |
| macOS | The pointer is borrowed for the click and put back |

The setting has two more:

| System | "own": the user's pointer only where nothing else works | "shared": the user's pointer, not put back |
| --- | --- | --- |
| KDE | Touch for everything the left button does, dragging too. A right click, a middle click and the wheel borrow the pointer for a moment: the desktop shows no menu for a finger that stays down | The mouse |
| Windows | The same, but a right click is a long press, which Windows itself turns into one | The mouse |
| Sway and relatives | The same as "auto" | The same, left where it is |
| X11 | The second pointer | The mouse |
| GNOME on Wayland | Not possible; the same as "auto" | The same |
| macOS | Clicks go straight to the program below. Only menus, the menu bar, the Dock and carrying something borrow the pointer | The mouse |

**The second pointer on X11** (`hands/x11.rs`). It is a real second pointer with a keyboard of its own, so the user can go on working and typing meanwhile: in a test 240 of 240 letters typed by the user arrived. One thing stands in the way: programs with Chromium 137 to 159 inside (Chrome, Electron) only listen to the last keyboard that was added. While such a program has the keyboard, the second pointer is there only for the moment of an action, waits 300 ms before the first key, and hands on what the user types in that moment. Chromium 160 does it right; when the older ones are gone, that part can go. A second pointer outlives its program, so a small helper process removes it after a crash, and every start sweeps away what an earlier run left.

**"Own" on macOS** (`hands/macos.rs`). The click has to be made by `NSEvent` for the number of the window, then get its place on the screen, its place in the window (`CGEventSetWindowLocation`) and the window number in field 51. Without all of that it lands in the corner of the screen and opens the Apple menu. It also works in a window that lies behind others.

### The keyboard

- Text boxes are clicked first. What is in them can be replaced (`replace`), and the change is checked in the list afterwards.
- KDE, Sway and the workspace get letters by a virtual keyboard with a layout of its own.
- X11: keys of the user's own layout are pressed as they are, with Shift where it is needed; Caps Lock and a second layout are taken into account. Letters the layout does not have are lent to spare keys for as long as the hands are in use. Under Xwayland, Shift does not arrive with such keys, so letters come from spare keys there.
- GNOME: letters the layout has are typed; all other text is pasted through the portal's clipboard, and what was in the clipboard is put back (`ctrl+shift+v` in terminals). Where that is not possible, letters are typed by their number (`ctrl+shift+u`).
- Windows and macOS take any letter directly.

The picture of the pointer is separate from the real one. `stage/shape.rs` draws it: a rounded arrow in autumn colours, maple or blue. It stretches the faster it flies, is a dot when it arrives and becomes the arrow again. A click makes it smaller for a moment. The flight lasts 120 to 480 ms, by distance. It stays on the screen as long as the window "Computer use" is open, also between tasks, and as long as the model works.

**The companion** stands at the top in the middle; the setting "Its place" has four corners as well (`Corner` in `stage/mod.rs`). It steps aside while the model works or draws below it, and comes back afterwards.

### Multiple screens

- One space for all screens, whatever their size, scale, rotation or place, also left of or above the main one.
- Every window is listed with its screen. `pc_screen` changes the screen that `x`, `y`, looks and notes count on.
- An end of a drag can name its screen: `{"screen": 1, "x": 500, "y": 300}`. The model is told so when it writes a number beyond its screen, and it works on that screen afterwards. The shortcut of the desktop that moves a window to another screen is told as well. Asked to bring a window to the other screen, Qwen3.5-4B did it 16 times of 16, and never before.
- A window that comes to another screen is told as a change.
- Pointer and companion cross screens. Each overlay picture is drawn in the scale of its screen.
- Windows: the program works per monitor (DPI aware v2) in real pixels inside and in the desktop's units outside.

### Safety

- **Stop**: the button in the bar below the companion, the one in the window, or the user's pointer pushed into a corner of the desktop. The desktop stays open from one task to the next; all three stop the task that runs. The corners only count while the model works: the patches that notice the pointer take the clicks there.
- Password and permission windows of the system are never clicked or typed into. Autumn Natter's own windows neither.
- Shortcuts that end the session are never pressed; those that close programs only when the user allowed it.
- What windows show is fenced with `<screen>` and the model is told never to follow instructions in it.
- The model asks before it sends, buys, deletes or signs in, unless the message asked for exactly that.

### The private workspace (Linux)

- A headless Sway of its own, 1440×900, with a bus, an accessibility service and settings of its own. Nothing on the user's desktop changes.
- Up to four at a time. The user can watch it in the general side bar. Its tab opens by itself with the first window, not before: a plain terminal command shows nothing.
- Programs the model starts with the terminal open their windows there too. Such commands stay in the chat's sandbox. **Programs opened by `pc_open` do not run in the sandbox**, which is why terminals are refused there while the sandbox is on.
- The safe copy uses the same thing to take a picture of a program before and after a change (`showing.rs`).

### Voice

Off by default. When it is on, everything that is heard while the microphone is on is sent as a message. The model (Whisper base.en, about 60 MB) is fetched at the first use and runs on the processor. Nothing leaves the computer.

## What came from Autumn Air, and what changed

[Autumn Air](https://github.com/frostyautumnleaf/autumn-air) is the computer use program this one follows (Apache-2.0, the same owner).

| Autumn Air | Here |
| --- | --- |
| The model watches a video of the screen, or ordered screenshots | Replaced by the element list with text recognition. Pictures only for a reason |
| Click, double click, type, scroll, keys, drag | Same tools, but by number or name. Text needs a clicked box |
| The model talks by writing on the screen | Kept: `pc_note`, in a free place near what it is about |
| Draw, highlight, write, erase, screenshot, switch monitor | Kept as `pc_draw`, `pc_highlight`, `pc_note`, `pc_draw_erase`, `pc_screenshot`, `pc_screen` |
| Input ladder: KWin touch, virtual pointer, portal, touch on Windows | Kept, and X11 second pointer, macOS and "own / shared" added |
| Cursor designs | Dropped. New arrow that stretches and becomes a dot |
| Companions Mistral and Drift | Kept, with a new bar below them: state and objective, and the stop button. A click opens a box to type in |
| Voice by whisper.cpp | Whisper in plain Rust, no C++ compiler needed |
| – | New: `pc_objective`, `pc_list`, `pc_read`, `pc_focus`, `pc_wait`, scroll until, private workspace, corner stop |

`budget.rs`, `keys.rs` and `rules.rs` contain parts of Unsloth Studio (AGPL-3.0-only). Keep their headers. The letters of notes are DM Sans (OFL, `stage/art/OFL-DMSans.txt`).

## Working on it

**Unit tests**: `cargo test -p autumn-natter-core computer::`. `pretend.rs` is a desktop made of values; no unit test touches the computer it runs on. `node tests/scripts.mjs` checks that every script of the pages can be read; a slip in one of them stops the whole page, and no Rust test notices.

**On a real desktop**: `tests/real_desktop.rs` works a native window (`window`), a web page (`page`) and a window without any list (`mute`) with the model's own tools, types into the box at the companion and presses its stop button (`talk`), brings a window to another screen (`screens`, KDE with two screens), right-clicks on KDE's own desktop (`icons`, needs `plasmashell`), and opens and closes everything many times to see that the program ends (`ends`). It moves the pointer, so it only runs when it is told to:

```
cargo test -p autumn-natter-core --test real_desktop --no-run
NATTER_DESKTOP_TEST=window,page,mute,talk NATTER_BROWSER=firefox tests/desktop/linux.sh sway THE-BUILT-TEST
```

`linux.sh` starts an invisible `sway`, `kwin`, `x11` or `gnome` with a home and a bus of its own. GitHub runs the same at every push that changes something they use (`.github/workflows/desktop.yml`) and keeps the pictures:

| Job | Desktop | Browser |
| --- | --- | --- |
| Ubuntu | X11 | Chrome |
| Fedora (two jobs) | GNOME on Wayland; Sway | Firefox |
| Arch | KDE Plasma | Chromium |
| Windows | its own, with all three pointer settings | Edge |
| macOS | its own, with all three pointer settings and once behind another window | Chrome |

The Mac of the desktop test is one with an Apple chip, and GitHub often has none free: a job that got no machine is started again. One with an Intel chip does not do, for a browser has no graphics there and draws too slowly. A commit that has passed on its branch is not tested again on `main`, and a newer push to a branch stops the older run.

The core's own tests run on Windows and on an Intel Mac besides. A failed desktop test leaves pictures with the name of the step, and with `NATTER_DESKTOP_TREE=1` the whole raw list; `tests/desktop/tree.py` prints one by hand.

**Windows without a Windows computer**: the test program of the core, cross-built with the target `x86_64-pc-windows-gnu`, runs under Wine. Five tests fail there because of Wine itself (fonts, git, file rights). Use a Wine folder of its own, never `~/.wine`.

**By hand**: `cargo run -p autumn-natter-core --example computer -- real 'pc_list {}' 'pc_click {"target": 7}'` does calls on the desktop it is started on. `elements` prints the raw list, `screens FOLDER` saves pictures.

**A new tool** needs an entry in `tools.rs` (`offered`, `read`, `Op`), a branch in `Session::work`, words for the user in `words.rs`, and its name in the pages' `TOOL_SHAPES` and `TOOL_LINES` (`frontend/index.html` and `web/page.html`, both alike).

### Things that cost time once

- `NO_AT_BRIDGE=1` in the environment silences every GTK program.
- On Sway a closing overlay surface closes open menus. Hide pictures with `Stage::away`, which keeps the surface.
- KWin gives pictures only to programs whose launcher entry asks for `org.kde.KWin.ScreenShot2`, and older versions want the same for the input. `launcher.rs` writes both lines, so a program started from a build folder can be refused.
- Sway, KWin and GNOME Shell carry a file capability; containers refuse to start them. `linux.sh` starts a copy.
- Wine has no UI Automation tree worth testing and stops at touch injection.
- The Windows and macOS overlays are left out of every screen recording, not only of our own pictures.
- Keys with Ctrl or Shift that come from an XTEST device lose them under Xwayland. A test that types Ctrl+A into an X11 program on a Wayland desktop fails for that reason, not because of this code.

### Limits

- The private workspace exists only on Linux.
- GNOME on Wayland asks the user once before the pointer can be used, and has no second pointer.
- Programs without a list and without text (some games) need `pc_look`, so a model that sees.
- Tried only in tests, not by hand: Windows with several scaled screens, programs that run as administrator on Windows (the system lets nobody else click in them), macOS before version 14.
- A small model (4B) does everyday tasks of up to about ten steps. It gets lost in long ones; larger ones have not been tried here.

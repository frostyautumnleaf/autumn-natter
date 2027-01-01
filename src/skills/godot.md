# Godot game development

How to work with Godot 4 so that what you build runs, feels right and can be changed later, whatever kind of game or program it is. You work from the terminal: you write scripts and scenes as text, run them, test them, and look at pictures of them. This text gives ways of working, tools, small building blocks and facts, not a game: what the game is comes from the user and from you. All code here was run in Godot 4.8. Take the files you need and leave the rest.

## 1. How to work

1. **Look first.** In a project that exists read `project.godot`, the main scene and some scripts, and follow their names, layers and style (section 24). Ask `godot --version`.
2. **Say in one sentence what the player does every second**, what makes it hard and how it ends. Build that first, with plain shapes. Art, menus and sound come when it is good to play.
3. **Small steps, each one run.** After each file: `check`, and go on only when it says "no faults". It takes two seconds and finds what reading your own file again does not. After each behaviour: a test. After each thing that is seen: a picture that you really look at. Never write ten files and run them at the end.
4. **Tools before the game.** Put the tools of section 3 into every project first. All files of this skill lie ready in the folder that is named at its top: copy `tools/` and `tests/` at the start, and from `lib/`, `autoload/`, `shaders/` and `addons/` what is needed, each with the files it names. Only when no folder is named, write them word for word.
5. **Export the numbers that make the feel** (`@export var speed := 320.0`), in units people understand: pixels, metres, seconds.
6. **One scene, one job.** A scene runs by itself. Calls go down (a parent calls its children), signals go up (a child tells, and does not know who listens).
7. **Finish it.** A game has a start, an end, a way to begin again, a pause, sound, and an answer to every press. A tool has saving, undo and a message when something fails.
8. **Report honestly:** what was tested, what you saw in pictures, and what nobody has tried, such as a real gamepad or how it sounds. You cannot feel it: name the numbers to turn.

**Where to find what**

| For | Section |
|---|---|
| which nodes a kind of game or program needs | 7 |
| moving, jumping, colliding, cameras | 10, 11 |
| menus, settings, drag and drop, talk, languages | 12, 13, 14 |
| saving, options, keys | 8, 9 |
| how it looks, moves and sounds | 15 to 19, 22 |
| opponents, swarms, paths, levels made by rule | 20, 21 |
| difficulty, numbers, teaching the player | 23 |
| several players | 26 |
| slow, broken, or to be handed over | 27, 29, 28 |

**A way through a whole project.** (1) The sentence, the kind of view, the controls: write them down and show them. (2) The tools, an empty main scene, one picture. (3) The one thing the player does all the time, with plain shapes, until the tests pass and the numbers feel right on paper. (4) What works against it. (5) Beginning, end, again. (6) Two or three more of everything, and the order in which they come. (7) Looks, sound, feedback. (8) Menus, options, saving. (9) `monkey`, `bench`, the export, the finished program. Show the user something they can start after (3), (5) and (7), and ask one question at most each time.

**How much at once?** One file with one job, seldom above 300 lines. Before a new one look whether a block here or a node of Godot does it already: timers, areas, paths, tweens, navigation and containers save more code than any library.

If a tool gives you the running editor (an MCP server for Godot, for example), use it to read the scene tree and the errors. The editor overwrites files that are open in it: save there first, and change open scenes through it.

## 2. Running Godot from a terminal

```bash
godot --headless --path . --import                                    # after new assets and new class_name lines
godot --headless --path . -s tools/check.gd --fixed-fps 60            # faults in all files
godot --headless --path . -s tools/ask.gd -- CylinderMesh billboard    # what a class has, or where a name belongs
godot --headless --path . -s tools/peek.gd --fixed-fps 60 -- at=1,30 "Player: position, velocity"   # values while it runs
godot --headless --path . -s tools/test.gd --fixed-fps 60 -- name     # tests with "name" in their name
godot --path . -s tools/shot.gd --fixed-fps 60 --audio-driver Dummy -- at=5,60 out=shots/a.png      # pictures
godot --headless --path . --quit-after 300 --fixed-fps 60             # run 300 frames, show the errors
godot --path . res://some/scene.tscn --debug-collisions               # one scene, with its shapes drawn
```

- **Always put a limit around it: `timeout 60 godot ...`.** A `-s` script that meets an error before `quit()` never ends. `--quit-after N` counts frames and helps too.
- **Be in the folder of the project, or give `--path`.** Where no `project.godot` is found, Godot stops with "Couldn't detect whether to run the editor, the project manager or a specific project", and **opens a message box on the user's desktop**. An empty file counts as none.
- `--headless` needs no screen and is fast: 600 frames take milliseconds with `--fixed-fps 60`. It **draws nothing**: every picture is empty. Pictures need a screen. Where there is none, or to keep windows away from the user, use a virtual one: a tool for it if you have one, or `xvfb-run -s "-screen 0 1280x720x24" godot --rendering-driver opengl3 ...`, or, where only `Xvfb` exists, start `Xvfb :99 -screen 0 1280x720x24` once as work in the background, put `DISPLAY=:99` before each command, and stop it at the end. Without a graphics card use `opengl3`, and take few pictures: the processor draws 3D slowly.
- `--fixed-fps 60` makes each frame exactly 1/60 s, however long it takes. Without it tests give other results each time. What waits for real time (loading in threads, timers of the system) then needs thousands of frames.
- `--import` must have run once before anything else, and again after a new picture, model or sound, or **a new `class_name`**: until then other scripts say `Identifier "..." not declared`. Do not run two Godots on one project while one of them imports.
- A script for `-s` must `extends SceneTree`. In it, the names of autoloads are not known (`Identifier not found`), and during `_initialize()` the tree is not ready: nodes you add are not inside it yet. So: `func _initialize(): run.call_deferred()`, and load scripts that use autoloads with `load()` inside `run()`. After `change_scene_to_file()` wait with `await scene_changed`, then take `current_scene`; one frame is not enough.
- "Leaked" and "still in use at exit" after `quit()` mean nothing. Every other `ERROR` is yours.
- `.godot/` and `build/` go into `.gitignore`; `.import` and `.uid` files belong to the project.

## 3. The tools

`project.godot` starts as these lines, and the setup fills in the rest:

**project.godot**
```ini
config_version=5

[application]

config/name="My Game"
config/features=PackedStringArray("4.8")
```

**tools/setup.gd** writes settings, controls and autoloads, which are hard to write by hand. Put your own values in and run `godot --headless --path . -s tools/setup.gd`, again after each change. In a project that exists, leave out what it already has.
```gdscript
# godot --headless --path . -s tools/setup.gd
extends SceneTree

# Your controls. Keys by their place on the keyboard, "b0" a button of a gamepad, "a0-" one direction of an axis, "m1" a mouse button.
const CONTROLS := {
	"left": [KEY_A, KEY_LEFT, "a0-", "b13"], "right": [KEY_D, KEY_RIGHT, "a0+", "b14"],
	"up": [KEY_W, KEY_UP, "a1-", "b11"], "down": [KEY_S, KEY_DOWN, "a1+", "b12"],
	"act": [KEY_SPACE, "m1", "b0"], "pause": [KEY_ESCAPE, "b6"],
}
const LAYERS := ["world", "player", "others", "things"]
const SETTINGS := {
	"application/run/main_scene": "res://main.tscn",
	"display/window/size/viewport_width": 1280,
	"display/window/size/viewport_height": 720,
	"display/window/stretch/mode": "canvas_items",
	"display/window/stretch/aspect": "expand",
	"rendering/renderer/rendering_method": "gl_compatibility",
}

func _initialize() -> void:
	for key: String in SETTINGS:
		ProjectSettings.set_setting(key, SETTINGS[key])
	for file in DirAccess.get_files_at("res://autoload"):  # autoload/sound.gd becomes Sound
		if file.get_extension() == "gd":
			ProjectSettings.set_setting("autoload/" + file.get_basename().to_pascal_case(), "*res://autoload/" + file)
	for i in LAYERS.size():
		for kind in ["2d", "3d"]:
			ProjectSettings.set_setting("layer_names/%s_physics/layer_%d" % [kind, i + 1], LAYERS[i])
	for action: String in CONTROLS:
		ProjectSettings.set_setting("input/" + action, {"deadzone": 0.3, "events": CONTROLS[action].map(event)})
	print("SETUP ", error_string(ProjectSettings.save()))
	quit()

func event(what: Variant) -> InputEvent:
	if what is int:
		var key := InputEventKey.new()
		key.physical_keycode = what
		return key
	var number := int(what.substr(1).trim_suffix("-").trim_suffix("+"))
	var made: InputEvent
	match what[0]:
		"b":
			made = InputEventJoypadButton.new()
			made.button_index = number
		"a":
			made = InputEventJoypadMotion.new()
			made.axis = number
			made.axis_value = -1.0 if what.ends_with("-") else 1.0
		"m":
			made = InputEventMouseButton.new()
			made.button_index = number
	made.device = -1  # every gamepad and mouse
	return made
```

`physical_keycode` is the place of the key, so WASD lies right on every keyboard. Name controls after what they do in the game, not after keys. Renderer: `gl_compatibility` for 2D, the web, old phones and machines without a graphics card; `mobile` for newer phones; `forward_plus` for 3D on a desktop, with ambient occlusion, volumetric fog and global light. Decide at the start: light looks different in each.

**tools/ears.gd** hears the errors for the other tools.
```gdscript
extends Logger

var heard: PackedStringArray = []

func _log_error(_function: String, file: String, line: int, code: String, why: String, _notify: bool, kind: int, trace: Array[ScriptBacktrace]) -> void:
	if kind == ERROR_TYPE_WARNING and not ("placeholder" in code + why or "vanished" in code + why):
		return
	if trace and trace[0].get_frame_count() and not file.begins_with("res://"):
		file = trace[0].get_frame_file(0)
		line = trace[0].get_frame_line(0)
	var words := "%s:%d %s" % [file, line, why if why else code]
	if words not in heard:
		heard.append(words)
```

**tools/check.gd** loads each file and runs each scene for a moment. It also finds what Godot keeps quiet about: a misspelt property in a scene, a connection to a function that is gone, a variable for a node that stayed empty, a control that does not exist.
```gdscript
# godot --headless --path . -s tools/check.gd --fixed-fps 60
extends SceneTree

var ears: Logger = preload("ears.gd").new()
var bad: PackedStringArray = []

func _initialize() -> void:
	OS.add_logger(ears)
	run.call_deferred()

func run() -> void:
	var files := find("res://")
	for path in files:
		ears.heard.clear()
		var it := load(path)
		if it is GDScript:
			actions(path, it.source_code)
		elif it is PackedScene:
			var node: Node = it.instantiate()
			silent(path, it.get_state(), node)
			root.add_child(node)
			for i in 5:
				await physics_frame
			if is_instance_valid(node):
				node.queue_free()
			paused = false
			await process_frame
		for words in ears.heard:
			bad.append(path.trim_prefix("res://") + ": " + words)
	print("CHECK %d files, %s" % [files.size(), "no faults" if bad.is_empty() else "%d FAULTS\n  %s" % [bad.size(), "\n  ".join(bad)]])
	quit(0 if bad.is_empty() else 1)

## A misspelt property and a connection to a function that is not there are simply dropped when a scene is opened.
func silent(path: String, state: SceneState, top: Node) -> void:
	for i in state.get_node_count():
		var node := top.get_node_or_null(state.get_node_path(i))
		for p in state.get_node_property_count(i):
			var property := state.get_node_property_name(i, p)
			if node and property not in node and node.get(property) == null:
				bad.append("%s: %s has no property %s" % [path, node.name, property])
			elif node and state.get_node_property_value(i, p) is NodePath and node.get(property) == null:
				bad.append("%s: %s.%s stays empty. Right path? And the node's line in the scene needs node_paths=PackedStringArray(\"%s\")" % [path, node.name, property, property])
	for i in state.get_connection_count():
		var node := top.get_node_or_null(state.get_connection_target(i))
		if node and not node.has_method(state.get_connection_method(i)):
			bad.append("%s: %s has no function %s" % [path, node.name, state.get_connection_method(i)])

## Names of controls that are not in the project.
func actions(path: String, text: String) -> void:
	var calls := RegEx.create_from_string("(?:is_action\\w*|get_axis|get_vector|get_action\\w*strength)\\(([^)]*)\\)")
	var names := RegEx.create_from_string("\"([^\"]+)\"")
	for call in calls.search_all(text):
		for name in names.search_all(call.get_string(1)):
			if not ProjectSettings.has_setting("input/" + name.get_string(1)):
				bad.append("%s: no control named %s" % [path, name.get_string(1)])

func find(folder: String) -> PackedStringArray:
	var found: PackedStringArray = []
	for name in DirAccess.get_files_at(folder):
		if name.get_extension() in ["gd", "tscn", "scn", "tres", "res", "gdshader"]:
			found.append(folder.path_join(name))
	for name in DirAccess.get_directories_at(folder):
		if not name.begins_with(".") and name not in ["addons", "tools"]:
			found.append_array(find(folder.path_join(name)))
	return found
```

**tools/ask.gd** answers what a class has, and which class a property belongs to. Ask before you write a name you have not used here yet: what you remember may come from another version or another engine. Often invented: `ConeMesh` (it is `CylinderMesh` with `top_radius = 0`), `billboard_mode` on a `MeshInstance3D` (it belongs to the material), `Vector2` for the `scale` of a 3D node, `sides` of a `PrismMesh`.
```gdscript
# godot --headless --path . -s tools/ask.gd -- PrismMesh billboard Tween.tween_property
# Does it exist, where, and how is it written? A class gives all that is its own; any other word gives the places that have it.
extends SceneTree

func _initialize() -> void:
	for word in OS.get_cmdline_user_args():
		if ClassDB.class_exists(word):
			print("\n", word, " < ", ClassDB.get_parent_class(word), "\n  ", "\n  ".join(members(word, "")))
			continue
		var part := word.get_slice(".", 1) if "." in word else word
		var hits: PackedStringArray = []
		for type in ClassDB.get_class_list():
			if "." not in word or type == word.get_slice(".", 0):
				if part.to_lower() in type.to_lower():
					hits.append(type)
				for line in members(type, part):
					hits.append(type + ": " + line)
		var near := Array(ClassDB.get_class_list()).filter(func(type: String) -> bool: return type.similarity(word) > 0.6)
		print("\n", word, " is no class. ", "Nothing has such a name. Similar: " + ", ".join(near) if hits.is_empty() else "%d places:\n  %s" % [hits.size(), "\n  ".join(hits.slice(0, 25))])
	quit()

func members(type: String, part: String) -> PackedStringArray:
	var lines: PackedStringArray = []
	for p in ClassDB.class_get_property_list(type, true):
		if p.usage & PROPERTY_USAGE_STORAGE:
			lines.append("%s: %s%s" % [p.name, kind(p), " = " + p.hint_string if p.hint == PROPERTY_HINT_ENUM else ""])
	var names := ClassDB.class_get_property_list(type, true).map(func(p: Dictionary) -> String: return p.name)
	for m in ClassDB.class_get_method_list(type, true):
		var bare: String = m.name.trim_prefix("set_").trim_prefix("get_").trim_prefix("is_")
		if not m.name.begins_with("_") and (bare == m.name or bare not in names):
			lines.append("%s(%s) -> %s" % [m.name, ", ".join(m.args.map(func(a: Dictionary) -> String: return a.name + ": " + kind(a))), kind(m.return)])
	for s in ClassDB.class_get_signal_list(type, true):
		lines.append("signal %s(%s)" % [s.name, ", ".join(s.args.map(func(a: Dictionary) -> String: return a.name))])
	return lines if part.is_empty() else PackedStringArray(Array(lines).filter(func(line: String) -> bool: return part.to_lower() in line.get_slice("(", 0).get_slice(" =", 0).to_lower()))

func kind(what: Dictionary) -> String:
	return what["class_name"] if what["class_name"] else ("anything" if what.usage & PROPERTY_USAGE_NIL_IS_VARIANT or what.name else "nothing") if what.type == TYPE_NIL else type_string(what.type)
```

**tools/peek.gd** plays a scene and tells values at chosen frames. Use it when something does not move, is not seen, or is somewhere else than you think, instead of writing a script for each question. Ask first for what the thing depends on: its target, its speed, whether the game is paused.
```gdscript
# godot --headless --path . -s tools/peek.gd --fixed-fps 60 -- scene=res://main.tscn at=1,30,60 press=ui_accept:5-7,right:10-50 "World/Player: position, velocity.length()" "World/Camera: target"
# Values of the running scene at chosen frames. Before the colon a node (. is the top, /root/Juice an autoload), behind it what it is asked.
extends SceneTree

var ears: Logger = preload("ears.gd").new()

func _initialize() -> void:
	OS.add_logger(ears)
	play.call_deferred()

func play() -> void:
	var ask := {"scene": ProjectSettings.get_setting("application/run/main_scene"), "at": "1,30", "press": ""}
	var wanted: PackedStringArray = []
	for word in OS.get_cmdline_user_args():
		if word.get_slice("=", 0) in ask:
			ask[word.get_slice("=", 0)] = word.substr(word.find("=") + 1)
		else:
			wanted.append(word)
	change_scene_to_file(ask.scene)
	await scene_changed
	var at := Array(ask.at.split(",")).map(func(n: String) -> int: return int(n))
	for frame in range(1, at.max() + 1):
		for one: String in ask.press.split(",", false):
			var span := one.get_slice(":", 1).split("-")
			if frame == int(span[0]) or frame == int(span[-1]):
				var event := InputEventAction.new()
				event.action = one.get_slice(":", 0)
				event.pressed = frame == int(span[0])
				Input.parse_input_event(event)
		await physics_frame
		if frame in at:
			print("frame ", frame, ", paused" if paused else "", "" if Engine.time_scale == 1.0 else ", time runs at %s" % Engine.time_scale)
			for line in wanted:
				tell(line.get_slice(":", 0).strip_edges(), line.substr(line.find(":") + 1).strip_edges())
	print("PEEK ", ears.heard.size(), " errors  ", "; ".join(ears.heard))
	quit()

func tell(path: String, asked: String) -> void:
	var node := current_scene.get_node_or_null(path) if current_scene else null
	if not node:
		print("  ", path, ": no such node. There are: ", ", ".join(Array(current_scene.find_children("*", "", true, false)).slice(0, 60).map(func(n: Node) -> String: return str(current_scene.get_path_to(n)))) if current_scene else "")
		return
	var ask := Expression.new()
	var fault := ask.parse("[" + asked + "]")
	var got: Variant = ask.execute([], node, false) if fault == OK else null
	print("  ", path, ": ", asked, " = ", ask.get_error_text() if fault != OK or ask.has_execute_failed() else str(got).trim_prefix("[").trim_suffix("]"))
```

**tools/test.gd** runs the tests. An error printed during a test fails it.
```gdscript
# godot --headless --path . -s tools/test.gd --fixed-fps 60 -- part_of_a_name
extends SceneTree

var ears: Logger = preload("ears.gd").new()
var wrong: PackedStringArray = []
var mine: Array[Node] = []

func _initialize() -> void:
	OS.add_logger(ears)
	run.call_deferred()

func run() -> void:
	var only := "".join(OS.get_cmdline_user_args())
	var failed := 0
	var count := 0
	for file in DirAccess.get_files_at("res://tests"):
		if file.get_extension() != "gd":
			continue
		var script: GDScript = load("res://tests/" + file)
		for method in script.get_script_method_list():
			if not method.name.begins_with("test_") or only and not only in file + method.name:
				continue
			count += 1
			wrong.clear()
			ears.heard.clear()
			await script.new().call(method.name, self)
			wrong.append_array(ears.heard)
			for node in mine:
				if is_instance_valid(node):
					node.queue_free()
			mine.clear()
			paused = false
			Engine.time_scale = 1.0
			await frames(2)
			failed += 0 if wrong.is_empty() else 1
			print("ok   " if wrong.is_empty() else "FAIL ", file, " ", method.name, "" if wrong.is_empty() else ": " + "; ".join(wrong))
	print("TESTS %d, failed %d" % [count, failed])
	quit(1 if failed or not count else 0)

func ok(good: bool, what: String) -> void:
	if not good:
		wrong.append(what)

func near(got: float, want: float, by: float, what: String) -> void:
	ok(absf(got - want) <= by, "%s: %.2f and not %.2f" % [what, got, want])

func add(what: Variant) -> Node:  # a path of a scene, or a node
	var node: Node = load(what).instantiate() if what is String else what
	mine.append(node)
	root.add_child(node)
	return node

func frames(many: int) -> void:
	for i in many:
		await physics_frame

func until(done: Callable, most := 300) -> bool:
	for i in most:
		if done.call():
			return true
		await physics_frame
	return false

func hold(action: String, many: int) -> void:
	send(action, true)
	await frames(many)
	send(action, false)
	await frames(1)

func send(action: String, down: bool) -> void:
	var event := InputEventAction.new()
	event.action = action
	event.pressed = down
	Input.parse_input_event(event)
```

**tools/shot.gd** plays a scene, presses controls at chosen frames, and puts chosen frames side by side in one picture.
```gdscript
# godot --path . -s tools/shot.gd --fixed-fps 60 --audio-driver Dummy -- scene=res://main.tscn at=5,60,120 press=right:10-90,jump:40-50,ui_accept:95-97 out=shots/run.png
extends SceneTree

var ears: Logger = preload("ears.gd").new()

func _initialize() -> void:
	OS.add_logger(ears)
	play.call_deferred()

func play() -> void:
	var ask := {"scene": ProjectSettings.get_setting("application/run/main_scene"), "at": "5,60,120", "press": "", "out": "shots/shot.png"}
	for word in OS.get_cmdline_user_args():
		ask[word.get_slice("=", 0)] = word.substr(word.find("=") + 1)
	if DisplayServer.get_name() == "headless":
		print("SHOT: --headless draws nothing. Leave it out, and use a virtual screen where there is none.")
		quit(1)
		return
	change_scene_to_file(ask.scene)
	var at := Array(ask.at.split(",")).map(func(n: String) -> int: return int(n))
	var shots: Array[Image] = []
	for frame in range(1, at.max() + 1):
		for one: String in ask.press.split(",", false):
			var span := one.get_slice(":", 1).split("-")
			if frame == int(span[0]) or frame == int(span[-1]):
				send(one.get_slice(":", 0), frame == int(span[0]))
		await process_frame
		if frame in at:
			await RenderingServer.frame_post_draw
			var image := root.get_texture().get_image()
			image.convert(Image.FORMAT_RGB8)
			image.resize(800, 800 * image.get_height() / image.get_width(), Image.INTERPOLATE_LANCZOS)
			shots.append(image)
	var size := shots[0].get_size() + Vector2i(4, 4)
	var wide := 1 if shots.size() == 1 else 2
	var sheet := Image.create_empty(size.x * wide, size.y * ceili(shots.size() / float(wide)), false, Image.FORMAT_RGB8)
	for i in shots.size():
		sheet.blit_rect(shots[i], Rect2i(Vector2i.ZERO, shots[i].get_size()), Vector2i(i % wide, i / wide) * size)
	DirAccess.make_dir_recursive_absolute(ProjectSettings.globalize_path("res://").path_join(ask.out).get_base_dir())
	sheet.save_png("res://" + ask.out)
	print("SHOT ", ask.out, ", frames ", ask.at, ", left to right, top row first. ", Performance.get_monitor(Performance.RENDER_TOTAL_DRAW_CALLS_IN_FRAME), " draw calls, ", ears.heard.size(), " errors")
	quit(1 if ears.heard else 0)

func send(action: String, down: bool) -> void:
	var event := InputEventAction.new()
	event.action = action
	event.pressed = down
	Input.parse_input_event(event)
```

**tools/monkey.gd** presses everything at random. It finds what nobody thinks of: pausing in the moment of death, two menus at once, a press while a scene is changing. It also names the buttons it used: when "Play" is not among them, it never got into the game, and its silence proves nothing.
```gdscript
# godot --headless --path . -s tools/monkey.gd --fixed-fps 60 -- scene=res://main.tscn seconds=60 seed=1
# Presses your controls and clicks at random, and tells what broke and when. The same seed does the same again.
extends SceneTree

var ears: Logger = preload("ears.gd").new()

func _initialize() -> void:
	OS.add_logger(ears)
	run.call_deferred()

func run() -> void:
	var ask := {"scene": ProjectSettings.get_setting("application/run/main_scene"), "seconds": "60", "seed": "1"}
	for word in OS.get_cmdline_user_args():
		ask[word.get_slice("=", 0)] = word.get_slice("=", 1)
	var dice := RandomNumberGenerator.new()
	dice.seed = int(ask.seed)
	seed(int(ask.seed))
	var controls := InputMap.get_actions().filter(func(name: StringName) -> bool: return ProjectSettings.has_setting("input/" + name) and (not name.begins_with("ui_") or name in [&"ui_accept", &"ui_down", &"ui_up"]))
	var used := {}  # which buttons it found, to see how far it came
	node_added.connect(func(node: Node) -> void:
		if node is BaseButton:
			node.pressed.connect(func() -> void:
				var words: String = node.text if node is Button and node.text else str(node.name)
				used[words] = used.get(words, 0) + 1))
	change_scene_to_file(ask.scene)
	var held := {}
	var story: PackedStringArray = []
	var heard := 0
	var ends := 0
	for frame in int(ask.seconds) * 60:
		await physics_frame
		if dice.randf() < 0.12:
			var name: StringName = controls[dice.randi() % controls.size()]
			held[name] = not held.get(name, false)
			var event := InputEventAction.new()
			event.action = name
			event.pressed = held[name]
			Input.parse_input_event(event)
			story.append("%d %s%s" % [frame, "+" if held[name] else "-", name])
		if dice.randf() < 0.02:
			for down in [true, false]:
				var click := InputEventMouseButton.new()
				click.button_index = MOUSE_BUTTON_LEFT
				click.pressed = down
				click.position = Vector2(dice.randf(), dice.randf()) * root.get_visible_rect().size
				click.global_position = click.position
				Input.parse_input_event(click)
		if ears.heard.size() > heard:
			print("BROKE at frame %d: %s\n  before it: %s" % [frame, ears.heard[heard], ", ".join(story.slice(-12))])
			heard = ears.heard.size()
		if current_scene == null:
			ends += 1
			change_scene_to_file(ask.scene)
			await process_frame
	print("MONKEY seed %s: %s seconds, %d presses, %d faults, began again %d times, buttons used: %s" % [ask.seed, ask.seconds, story.size(), heard, ends, used])
	quit(1 if heard else 0)
```

**tools/bench.gd** tells what a scene costs, and whether something grows that should not.
```gdscript
# godot --headless --path . -s tools/bench.gd --fixed-fps 60 -- scene=res://main.tscn seconds=20
# What a scene costs the processor, and whether it grows. With a screen and without --headless also what is drawn.
extends SceneTree

func _initialize() -> void:
	run.call_deferred()

func run() -> void:
	var ask := {"scene": ProjectSettings.get_setting("application/run/main_scene"), "seconds": "20"}
	for word in OS.get_cmdline_user_args():
		ask[word.get_slice("=", 0)] = word.get_slice("=", 1)
	change_scene_to_file(ask.scene)
	for i in 30:
		await physics_frame
	var costs: Array[float] = []
	var before := counts()
	var halfway := before
	var many := int(ask.seconds) * 60
	for i in many:
		var begun := Time.get_ticks_usec()
		await physics_frame
		costs.append((Time.get_ticks_usec() - begun) / 1000.0)
		if i == many / 2:
			halfway = counts()
	var worst := costs.find(costs.max())
	var sorted := costs.duplicate()
	sorted.sort()
	print("BENCH %s: a frame takes %.2f ms, one in a hundred more than %.2f, the worst %.2f (after %.1f s). 16.6 is the limit for 60 a second." % [ask.scene, sorted.reduce(func(a: float, b: float) -> float: return a + b) / many, sorted[int(many * 0.99)], sorted[-1], worst / 60.0])
	var after := counts()
	for what: String in after:
		print("  %s: %s at the start, %s halfway, %s at the end%s" % [what, before[what], halfway[what], after[what], "   GROWS" if after[what] > halfway[what] * 1.05 and halfway[what] > before[what] * 1.05 else ""])
	quit()

func counts() -> Dictionary:
	return {"nodes": get_node_count(), "nodes outside the tree": int(Performance.get_monitor(Performance.OBJECT_ORPHAN_NODE_COUNT)), "objects": int(Performance.get_monitor(Performance.OBJECT_COUNT)),
		"memory in MB": snappedf(Performance.get_monitor(Performance.MEMORY_STATIC) / 1048576.0, 0.1), "draw calls": int(Performance.get_monitor(Performance.RENDER_TOTAL_DRAW_CALLS_IN_FRAME))}
```

Run both before you hand something over, and `monkey` with five seeds. A fault it finds becomes a test with the same presses.

After each picture, answer for yourself: Is all that should be there in view and not cut off? Does what matters stand out from the background? Is the text readable? Did it move between the frames as it should? If not, correct it and take it again before you go on. Look also at the smallest window, at the picture in grey in your mind (do things differ in brightness?), and at one taken in the middle of a fast move: that is when things overlap, leave the screen or cover the text.

For a single thing make a scene of its own under `tests/` with the thing, a light and a camera, and take the picture there. For a menu give `press=ui_down:10-12,ui_accept:20-22`. For a comparison keep the old picture under another name.

## 4. Files and scenes

```text
project.godot   main.tscn        autoload/  what all scenes need
one folder for each thing of the game, its scene, script and pictures together
lib/  code without a place in the tree     shaders/  tests/  tools/
```

Files and folders are `snake_case`, classes and nodes `PascalCase`, signals in the past (`died`), private things begin with `_`. Keep big and small letters exact in paths: Windows forgives mistakes, the exported game does not.

Scenes are text, and writing them yourself is safe when you keep to this form:

```ini
[gd_scene format=3]

[ext_resource type="Script" path="res://thing/thing.gd" id="1"]

[sub_resource type="CircleShape2D" id="shape"]
radius = 14.0

[node name="Thing" type="CharacterBody2D" groups=["things"]]
collision_layer = 4
script = ExtResource("1")

[node name="Shape" type="CollisionShape2D" parent="."]
shape = SubResource("shape")

[node name="Timer" type="Timer" parent="."]

[connection signal="timeout" from="Timer" to="." method="_on_timeout"]
```

- Leave `uid` and `load_steps` out; Godot adds what it wants. The order is fixed: external resources, own resources (one used by another comes first), nodes, connections.
- The first node has no `parent`. Its children have `parent="."`, deeper ones the path without the name of the first: `parent="Look/Body"`.
- Values are written as in GDScript with full numbers: `Vector2(0, -26)`, `Color(1, 0.9, 0.8, 1)`, `PackedVector2Array(0, 0, 10, 0)`, `NodePath("../Timer")`. Only what differs from the default is written. No calculations, no constants: `3`, not `PROCESS_MODE_ALWAYS`. Exported variables of the script are written the same way, after `script`.
- **A variable that holds a node** (`@export var target: Node3D`) needs two things: the path, and its name in the line of the node. Without the second it stays empty, and nothing is said:
  `[node name="Camera" type="Camera3D" parent="." node_paths=PackedStringArray("target")]`, and below it `target = NodePath("../Player")`.
- An instance of another scene: `[node name="Left" parent="." instance=ExtResource("2")]`, without a type.
- A misspelt property is dropped **without a word**; a misspelt type becomes an empty Node. So run `check` after each scene you wrote.

Write a scene as text when somebody may want to change it in the editor. Make in code what follows from data or chance. Work for the hand (drawn tile maps, curves, long animations) belongs in the editor: say so, and prepare the scene for it.

**Data of its own.** What there are many of (weapons, cards, levels, waves) is a resource with its own script, one file for each. Designers change it in the editor, you change it as text, and a typing error shows when it loads.

```gdscript
# things/kind.gd
class_name Kind
extends Resource

@export var title := ""
@export_range(0, 100) var weight := 1.0
@export var picture: Texture2D
@export var gives: Dictionary[String, int] = {}
```
```text
[gd_resource type="Resource" script_class="Kind" format=3]

[ext_resource type="Script" path="res://things/kind.gd" id="1"]

[resource]
script = ExtResource("1")
title = "Any"
weight = 2.5
gives = Dictionary[String, int]({"stone": 2})
```

- All of a folder: `for file in ResourceLoader.list_directory("res://things"): if file.ends_with(".tres"): ...load("res://things/" + file)`. `DirAccess` shows `name.tres.remap` in the finished game and finds nothing: use `ResourceLoader.list_directory`.
- A resource is shared by all who load it. What changes during the game (ammunition left, state of repair) lives in the node or in a dictionary, never in the resource.
- Hundreds of rows from a table: read a `.csv` with `FileAccess.open(path, FileAccess.READ)` and `get_csv_line()`, and name it in `include_filter` when exporting. A `.csv` that is no translation must be set to "Keep File" in its `.import` (`importer="keep"`).
- **A variant of a scene**: `[node name="Big" instance=ExtResource("1")]` as the first node inherits everything, and only differences are written below. Good for two or three variants; for twenty use one scene and a resource.
- **Groups** are labels for asking (`get_tree().get_nodes_in_group("doors")`) and for telling all (`get_tree().call_group("doors", "shut")`).

**Order in the tree.** A usual main scene: `World` (levels come and go below it), `Hud` and `Menus` as `CanvasLayer`, and nothing else. The level is exchanged and the player kept by taking it out (`remove_child`) and putting it in again, or the player is made anew and gets its state from the store. Small projects simply change the whole scene with `Scenes.go()`.

Data that people tune belongs in resources: a script with `class_name Item`, `extends Resource` and `@export` lines, and for each item a text file: `[gd_resource type="Resource" script_class="Item" format=3]`, the script as `ext_resource`, then `[resource]` with `script = ExtResource("1")` and the values. One resource is shared by all who load it: change a copy (`item.duplicate()`), never the original. The same holds for materials and shapes: tint one, and all from that scene are tinted, unless `resource_local_to_scene` is on.

## 5. GDScript

Type everything. `var x := 3`, `func hit(damage: int) -> void`, `Array[Node2D]`, `Dictionary[String, int]`. Typed code is faster, and mistakes show when it loads. `:=` fails where the type is not known (`var a := dictionary.key`): write `var a: int = dictionary.key`.

Godot 3 is gone. Now it is: `CharacterBody2D` with `velocity` set before `move_and_slide()` without arguments; `@export`, `@onready`, `@tool`; `await timer.timeout` for `yield`; `died.connect(_on_died.bind(3))` and `died.emit()`; `instantiate()`, `change_scene_to_file()`; `Node3D`, `Sprite2D`, `position` for `translation`; `create_tween()` and no Tween node; one `TileMapLayer` for each layer; `FileAccess`, `DirAccess`; `var hp := 3: set(value): ...`; `deg_to_rad`, `randf_range`, `snappedf`; `Time.get_ticks_msec()`.

Traps, each of them tried:

- **A lambda keeps a copy of numbers and texts.** `var n := 0; var f := func(): n += 1` never changes the outer `n`. Use an array (`[0]`), a dictionary or a property.
- Arrays and dictionaries are shared, not copied: `var b := a` is the same array. `a.duplicate()` copies.
- `7 / 2` is `3`: write `7 / 2.0`. For wrapping around use `posmod(-7, 3)`, which is `2`; `-7 % 3` is `-1`. Compare floats with `is_equal_approx`.
- `queue_free()` works at the end of the frame. Ask `is_instance_valid(x)` before you use what you kept over several frames or over an `await`.
- Order: `_init`, then the properties from the scene, `_enter_tree` from the top down, `_ready` **from the bottom up**: children are ready before their parent. `@onready` is filled just before `_ready`. In `_init` there are no children.
- `global_position` and `look_at()` need the node in the tree. Before `add_child()` set `position`.
- In a signal of physics (`body_entered`) you cannot switch shapes off or on: `shape.set_deferred("disabled", true)`, and `add_child.call_deferred(body)` for new bodies.
- A name that Godot has already cannot be a `class_name`: `World3D`, `Animation`, `Timer`, `Resource`, `Environment`. Nor may a function be called like one of its class (`hide`, `show`, `get_path`, `draw`).
- Of two siblings with the same name the second becomes `@Node@2`: find nodes by group, by variable or with `%Name` for a node marked as unique in its scene.
- Connecting the same signal anew at each start of a scene to something that stays (an autoload) works, since the connection dies with the node; connecting it in the scene **and** in the code calls it twice.
- Time of the game comes from `delta`, or from `get_tree().create_timer(t, false)`, which stands still in the pause. `Time.get_ticks_msec()` runs on in the pause, in slow motion and in fast tests.

Long work in one frame stops the picture. Split it with `await get_tree().process_frame` every few hundred steps, or give it to `WorkerThreadPool.add_task(callable)`. Threads may calculate and make images, meshes and resources, but not touch the tree: hand the result over with `call_deferred`.

**Ways of writing that save trouble**

- Waiting for the first of several things: one signal of your own that each of them emits, or a loop with `await get_tree().process_frame` and a condition. Waiting for all: count them in a callable and emit when zero is reached.
- Something that lasts: keep the tween or the timer in a variable, kill it before the next, and ask after each `await`: `if not is_inside_tree(): return`.
- A function that can fail gives `null`, an `Error` or an empty dictionary, and its comment says which. Use `assert()` for what only a mistake in the code can cause: it is left out of the finished game. `push_error()` prints with the place.
- `match` takes patterns: `match [state, event]: ["open", "push"]: ...; [_, "kick"]: ...`. `var x: int when x > 3` works as well.
- Callables: `func.bind(1)` adds arguments at the end, `unbind(1)` drops the last one that comes. `array.map`, `filter`, `reduce`, `any`, `all`, `sort_custom` are short and fast enough for some hundred elements.
- Static functions and `class_name` for sums that need no node. Inner classes (`class Cell: var kind := 0`) for small records.
- Comments with `##` above a function or variable show up in the editor.

| Slow in a hot loop | Faster |
|---|---|
| untyped variables | types on everything: up to twice as fast |
| `Array` of numbers | `PackedFloat32Array`, `PackedVector2Array` |
| `distance_to(a) < r` | `distance_squared_to(a) < r * r` |
| building texts each frame | only when the value changed |
| a node with a script for each of a thousand things | one script over arrays (`Swarm`) |
| `get_node("../../X")` | a variable filled once |

Single heavy sums (noise over a large map, paths for hundreds) go to a thread or a compute shader, and only as the last step to C# or C++ (GDExtension).

**C#.** The same nodes with other spelling: `public partial class Ship : CharacterBody2D`, `[Export] public float Speed = 300f;`, `public override void _PhysicsProcess(double delta)`, `[Signal] public delegate void DiedEventHandler(int id);` and `EmitSignal(SignalName.Died, 3)`, `GetNode<Label>("Name")`, `await ToSignal(timer, Timer.SignalName.Timeout)`. Structs are copies: `Position = Position with { X = 3 }`. Names of built-in functions in `Call` and `CallDeferred` stay as in Godot: use `MethodName.Foo`. Files are named like the class. Web export does not exist for C# projects in every version: ask before you promise it. One project may use both languages; cross over only at few places.

## 6. Building it so that it can change

**Where does something live?** What belongs to one thing is a variable of its script. What designers change is a resource. What outlives a scene or is needed by all is an autoload: score, saving, sound, changing scenes; seldom more than five. Helpers without a state are static functions in a class. Who uses a thing must not search the tree for it: give it (`enemy.target = player`), export it (`@export var door: Node`), or ask the group once in `_ready`.

**Put things together instead of inheriting.** Life, hurting, being carried, showing a name are small nodes with one script each, which any scene takes as a child: `class_name Health extends Node` with `signal changed(now, most)`, `signal died` and `func hit(damage)`. Others ask `body.get_node_or_null("Health")`. One level of inheritance is fine, three are a trap.

**Signals** tell what happened, not what should be done: `died`, not `play_death_sound`. An autoload with nothing but signals serves things that are far apart. What a thing needs at once it calls directly.

**States.** An `enum` and a `match` are enough for two or three. With more, or when entering and leaving do something, use this:

**lib/states.gd**
```gdscript
class_name States
extends RefCounted
## A machine of states. Each state has a function that runs every frame and may give the name of the next one.

signal changed(from: StringName, to: StringName)

var now := &""
var time := 0.0  # seconds in this state
var _all := {}

func add(name: StringName, step: Callable, enter := Callable(), leave := Callable()) -> States:
	_all[name] = {"step": step, "enter": enter, "leave": leave}
	return self

func go(to: StringName) -> void:
	assert(_all.has(to), "There is no state " + to)
	var from := now
	if from and _all[from].leave.is_valid():
		_all[from].leave.call()
	now = to
	time = 0.0
	if _all[to].enter.is_valid():
		_all[to].enter.call()
	changed.emit(from, to)

func run(delta: float) -> void:  # once in _physics_process
	time += delta
	var next: Variant = _all[now].step.call(delta)
	if next:
		go(next)
```

In `_ready`: `states.add(&"idle", _idle).add(&"run", _run, _start_run)`, then `states.go(&"idle")`; in `_physics_process`: `states.run(delta)`. A step such as `func _idle(delta: float) -> Variant` gives `&"run"` to change, or `null` to stay. One machine for the body and another for what the hands do is simpler than one with every combination.

A part that nearly everything needs, as an example of how such parts look:

**lib/health.gd**
```gdscript
class_name Health
extends Node
## A part for anything that can be hurt. Others ask: var health: Health = body.get_node_or_null("Health").

signal changed(now: float, most: float)
signal hurt(amount: float, by: Node)
signal died(by: Node)

@export var most := 100.0
@export var safe_after := 0.0  # seconds without harm after a blow
var now := most
var _safe := 0.0

func _ready() -> void:
	now = most

func _physics_process(delta: float) -> void:
	_safe = maxf(0.0, _safe - delta)

func hit(amount: float, by: Node = null) -> bool:
	if now <= 0.0 or _safe > 0.0:
		return false
	now = maxf(0.0, now - amount)
	_safe = safe_after
	changed.emit(now, most)
	hurt.emit(amount, by)
	if now == 0.0:
		died.emit(by)  # once: a dead thing takes no more
	return true

func heal(amount: float) -> void:
	if now > 0.0:
		now = minf(most, now + amount)
		changed.emit(now, most)
```

It knows nothing of bars, sounds or points. The bar listens to `changed`, the sound to `hurt`, the rules to `died`. The same pattern serves for hunger, shields, fuel, being carried (`Carry` with `take()` and `drop()`), being used (`Use` with a text and `signal used(by)`), and being named. Who wants to use something keeps an `Area` in front of it, asks `get_overlapping_areas()`, and takes the nearest one that has the part.

**Possessions** are numbers too, and not nodes:

**lib/stock.gd**
```gdscript
class_name Stock
extends RefCounted
## What somebody carries, a chest holds or a shop sells: places with a kind and a count. The looks are made from `changed`.

signal changed

var places: Array = []  # each null or [kind, count]
var _most: Callable  # func(kind: String) -> int: how many fit into one place

func _init(size: int, most := func(_kind: String) -> int: return 99) -> void:
	places.resize(size)
	_most = most

func add(kind: String, count := 1) -> int:  # gives what did not fit
	for fill in [true, false]:  # first onto what is there, then into empty places
		for i in places.size():
			if count and (places[i] != null if fill else places[i] == null) and (not fill or places[i][0] == kind):
				var now: int = places[i][1] if fill else 0
				var more := mini(count, _most.call(kind) - now)
				if more > 0:
					places[i] = [kind, now + more]
					count -= more
	changed.emit()
	return count

func count(kind: String) -> int:
	return places.reduce(func(sum: int, place: Variant) -> int: return sum + (place[1] if place and place[0] == kind else 0), 0)

func take(kind: String, many := 1) -> bool:  # all or nothing
	if count(kind) < many:
		return false
	for i in range(places.size() - 1, -1, -1):
		if many and places[i] and places[i][0] == kind:
			var some := mini(many, places[i][1])
			many -= some
			places[i] = [kind, places[i][1] - some] if places[i][1] > some else null
	changed.emit()
	return true

func move(from: int, into: Stock, to: int) -> void:  # onto the same kind, otherwise they change places
	var mine: Variant = places[from]
	var other: Variant = into.places[to]
	if mine and other and mine[0] == other[0] and not (into == self and from == to):
		var more := mini(mine[1], _most.call(mine[0]) - other[1])
		into.places[to] = [other[0], other[1] + more]
		places[from] = [mine[0], mine[1] - more] if mine[1] > more else null
	else:
		places[from] = other
		into.places[to] = mine
	changed.emit()
	if into != self:
		into.changed.emit()
```

**Turns, waves, story, teaching:** a list of steps that one script goes through with `await`: `await say("...")`, `await door.opened`. Check after each `await` that the scene is still there.

**Undo** in tools and puzzles: Godot's `UndoRedo` with `create_action`, `add_do_method`, `add_undo_method`, `commit_action`. Values go with `add_do_property(node, "position", new)` and `add_undo_property(node, "position", old)`. Everything that changes the work of the user goes through one place that makes such an action.

**Rules apart from looks.** Board games, cards, puzzles, economy and anything with turns: the rules are a `RefCounted` class that knows no node, with functions such as `can(move)` and `do(move)` and a signal for what happened. Then a thousand games run in a test in a second, the computer can try moves on a copy, saving is easy, and the scene only shows what it is told. The scene plays the events one after the other from a queue, and takes presses only when the queue is empty.

**Who changes what in which order** decides many strange faults. Keep to: input, then decisions, then movement, then hits, then deaths, then the display. Where two scripts depend on each other set `process_physics_priority`, or let one call the other. Do not delete while you go through a list: mark, and remove at the end of the frame.

**Modes of the whole program** (title, playing, paused, over) live in one script. Only it pauses, changes scenes and shows menus. Everything else tells it what happened.

**autoload/scenes.gd** changes scenes without a jerk.
```gdscript
extends CanvasLayer
## Scenes.go("res://level.tscn"): darkens, loads beside the game, changes, lightens.

signal progress(share: float)

var _veil := ColorRect.new()

func _ready() -> void:
	layer = 100
	process_mode = Node.PROCESS_MODE_ALWAYS
	_veil.color = Color(0, 0, 0, 0)
	_veil.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_veil.set_anchors_preset(Control.PRESET_FULL_RECT)
	add_child(_veil)

func go(path: String) -> void:
	ResourceLoader.load_threaded_request(path)
	await veil(1.0)
	var share := []
	while ResourceLoader.load_threaded_get_status(path, share) == ResourceLoader.THREAD_LOAD_IN_PROGRESS:
		progress.emit(share[0])
		await get_tree().process_frame
	var scene: PackedScene = ResourceLoader.load_threaded_get(path)
	if scene:
		get_tree().paused = false
		get_tree().change_scene_to_packed(scene)
	await veil(0.0)

func veil(dark: float, seconds := 0.2) -> void:
	var tween := create_tween()
	tween.tween_property(_veil, "color:a", dark, seconds)
	await tween.finished
```

## 7. What kind of thing is it?

Not recipes, only what each kind rests on, what makes it good, and where it usually goes wrong.

| Kind | Rests on | Takes care | Goes wrong |
|---|---|---|---|
| seen from the side, jumping | `Walker2D`, `TileMapLayer`, `View2D` | grace at edges, height of a jump against height of steps | levels before the jump feels right |
| seen from above | `Walker2D` with `from_above`, `y_sort_enabled`, areas | reading the room at a glance | everything the same size and brightness |
| many opponents, shots | `Swarm`, `Pool`, `Steer` | shots brighter than all else; fair warning | a node for each shot |
| through the eyes | `Walker3D` with `turn = 0`, `Camera3D`, rays | the hand, the sound, the field of view | mouse times `delta`; opponents shoot from behind |
| from behind | `Walker3D`, `Orbit`, `AnimationTree` | the camera in tight rooms | animation that holds the controls up |
| strategy, building | a grid as a dictionary, `AStarGrid2D` or navigation, selection with a rectangle | orders that are seen at once | thousands of nodes thinking each frame |
| turns, cards, boards | rules apart from looks, a queue of events | showing what would happen | animation and rules mixed |
| puzzles | rules apart from looks, `UndoRedo` | undo without limit; levels proved solvable by a search | unsolvable levels, no way back |
| driving, flying | `VehicleBody3D` or rays as springs; for toys a `CharacterBody3D` | the camera and the sound of speed | real physics where a toy is wanted |
| stories, talk | `Story`, `RichTextLabel`, portraits, saving at any point | pace, skipping, a log | text in the code |
| one touch, one button | one number that grows, quick restart | the first ten seconds | menus longer than a round |
| running a place, growing | data as resources, a clock of its own, offline time worked out | numbers that stay readable | adding each frame, so that it depends on the frame rate |
| rhythm | `AudioStreamPlayer.get_playback_position()` plus `AudioServer.get_time_since_last_mix()` minus `AudioServer.get_output_latency()` | a setting for delay | a timer beside the music |
| several at one screen | one set of controls for each `device`, `View2D` with all | who is who | all gamepads steer one |
| a program, a tool, a kiosk | containers, `OS.low_processor_usage_mode = true`, native dialogs, undo | saving, keys, big screens | drawn sixty times a second for nothing |

**Programs** have their own needs: `get_tree().auto_accept_quit = false` and `NOTIFICATION_WM_CLOSE_REQUEST` to ask about unsaved work; `get_window().files_dropped` for files that are dragged in; `DisplayServer.clipboard_set()`; `FileDialog` with `use_native_dialog` and `access = ACCESS_FILESYSTEM`; `HTTPRequest` with `timeout` set, and an answer that is checked before it is used; large lists in `Tree` or `ItemList`, work in `GraphEdit`, text in `CodeEdit`. Long work goes into a thread, with a bar and a way to stop it.

## 8. Saving and options

**autoload/store.gd**
```gdscript
extends Node
## Saving. Nodes in the group "saved" have save_state() -> Dictionary and load_state(Dictionary).

const VERSION := 1

func write(slot: String, data: Dictionary) -> Error:
	var path := "user://%s.json" % slot
	var file := FileAccess.open(path + ".part", FileAccess.WRITE)
	if file == null:
		return FileAccess.get_open_error()
	file.store_string(JSON.stringify(JSON.from_native({"version": VERSION, "data": data})))  # from_native keeps whole numbers, vectors and colours
	file.close()
	return DirAccess.rename_absolute(path + ".part", path)  # a crash in between leaves the old file whole

func read(slot: String, defaults := {}) -> Dictionary:
	var path := "user://%s.json" % slot
	var json := JSON.new()  # parse() is silent about a broken file, parse_string() is not
	var got: Variant = null
	if FileAccess.file_exists(path) and json.parse(FileAccess.get_file_as_string(path)) == OK:
		got = JSON.to_native(json.data)
	if not got is Dictionary or not got.get("data") is Dictionary:
		return defaults.duplicate(true)
	# Files of an older version are brought up to date here: if got.version < 2: ...
	return got.data.merged(defaults)  # what an old file does not know comes from the defaults

func collect() -> Dictionary:
	var all := {}
	for node in get_tree().get_nodes_in_group("saved"):
		all[str(node.get_path())] = node.save_state()
	return all

func spread(all: Dictionary) -> void:
	for path: String in all:
		var node := get_node_or_null(path)
		if node:
			node.load_state(all[path])
```

What a save needs besides: several slots with date, place and a small picture (`get_viewport().get_texture().get_image()`, shrunk to 320 wide, `save_webp`), a slot of its own for saving by itself, and a copy of the last good one. A thing that was removed must be remembered as gone: keep a list of names in the store, and let things ask at the start whether they still exist. A thing made during the game is saved with the path of its scene (`scene_file_path`) and built again before `load_state`. Test it: play, save, change everything, load, compare.

`user://` is the only folder a finished game can write to; `res://` is packed and read only. Save what cannot be worked out again, and names of things rather than things: `"sword"`, not the resource. Save at clear moments, and not in the middle of a fight. Never open a save with `load()`: a resource can carry a script, and a stranger's file would run it.

**autoload/options.gd** keeps what the user sets. Add it to every game; the page for it is in section 12.
```gdscript
extends Node
## What the user sets, kept over restarts: volumes, window, keys, and whatever else you put into `values`.

signal changed(name: String)

const FILE := "user://options.cfg"
const BUSES := ["Master", "Music", "Effects"]
var values := {"fullscreen": false, "shake": 1.0, "text_size": 1.0, "language": ""}

func _ready() -> void:
	for bus: String in BUSES:
		if AudioServer.get_bus_index(bus) < 0:
			AudioServer.add_bus()
			AudioServer.set_bus_name(AudioServer.bus_count - 1, bus)
		values["volume_" + bus] = 1.0
	restore()

func put(name: String, value: Variant) -> void:
	values[name] = value
	_use(name)
	store()
	changed.emit(name)

func _use(name: String) -> void:
	var value: Variant = values[name]
	if name.begins_with("volume_"):
		AudioServer.set_bus_volume_linear(AudioServer.get_bus_index(name.trim_prefix("volume_")), value)
	match name:
		"fullscreen":
			if DisplayServer.get_name() != "headless":
				get_window().mode = Window.MODE_FULLSCREEN if value else Window.MODE_WINDOWED
		"text_size":
			get_window().content_scale_factor = value
		"language":
			if value:
				TranslationServer.set_locale(value)

## Give a control another key or button. What was on the same kind of device goes, and another control that had it loses it.
func rebind(action: String, event: InputEvent) -> void:
	var is_key := event is InputEventKey or event is InputEventMouse
	for other in actions():
		for old in InputMap.action_get_events(other):
			if old.is_match(event) or other == action and (old is InputEventKey or old is InputEventMouse) == is_key:
				InputMap.action_erase_event(other, old)
	InputMap.action_add_event(action, event)
	store()
	changed.emit("keys")

func actions() -> Array[StringName]:  # yours, without those of Godot
	return InputMap.get_actions().filter(func(name: StringName) -> bool: return not name.begins_with("ui_") and ProjectSettings.has_setting("input/" + name))

func key_name(action: String, pad := false) -> String:  # for "Press [E]", as it is written on the user's keyboard
	for event in InputMap.action_get_events(action):
		if pad != (event is InputEventJoypadButton or event is InputEventJoypadMotion):
			continue
		if not event is InputEventKey:
			return event.as_text().get_slice(" (", 0)
		var code: Key = event.physical_keycode
		if code and DisplayServer.get_name() != "headless":
			code = DisplayServer.keyboard_get_keycode_from_physical(code)
		return OS.get_keycode_string(code if code else event.keycode)
	return "?"

func store() -> void:
	var file := ConfigFile.new()
	for name: String in values:
		file.set_value("values", name, values[name])
	for action in actions():
		file.set_value("keys", action, InputMap.action_get_events(action))
	file.save(FILE)

func restore() -> void:
	var file := ConfigFile.new()
	if file.load(FILE) == OK:
		for name: String in values:
			values[name] = file.get_value("values", name, values[name])
		for action in actions():
			if file.has_section_key("keys", action):
				InputMap.action_erase_events(action)
				for event: InputEvent in file.get_value("keys", action):
					InputMap.action_add_event(action, event)
	for name: String in values:
		_use(name)
```

Put your own settings into `values`, ask them with `Options.values.shake`, and listen to `changed`. Music goes to the bus "Music", all else to "Effects" (`player.bus = "Effects"`). On phones and in a browser leave out fullscreen and keys.

## 9. Input and the feel of control

- Held keys are asked in `_physics_process` (`Input.get_vector("left", "right", "up", "down")`, `Input.get_axis`), single presses too with `is_action_just_pressed`. Menus and presses that the interface may take first belong in `_unhandled_input`.
- `get_vector` has a round dead zone and never goes faster along the diagonal. Do not build it from four keys by hand.
- **Mouse look**: `Input.mouse_mode = Input.MOUSE_MODE_CAPTURED`, and `event.relative` in `_unhandled_input`, times a speed the user can set, **not** times `delta`. Give the mouse back on pause.
- **Touch**: `InputEventScreenTouch` and `InputEventScreenDrag` carry the number of the finger in `index`; `TouchScreenButton` presses a control by name; `VirtualJoystick` (since 4.7) feeds four controls (`action_left`, `action_right`, ...), so that the rest of the code stays the same. Fingers need 9 mm and hide what is below them: show things above the finger. Show such controls only where `DisplayServer.is_touchscreen_available()`.
- **Two fingers**: keep the places in a dictionary by `index`; the change of their distance zooms, the move of their middle shifts.
- **Several at one machine**: `event.device` says which gamepad. Give each player copies of the controls, such as `p2_left`, made in code with `InputMap.add_action`, each event with its `device`.
- **Under the pointer in 3D**: `camera.project_ray_origin(mouse)` and `project_ray_normal(mouse)`, then `Motion.ray()` from there 100 m far. In 2D `get_global_mouse_position()`.
- **Holding, double, charged**: note the time at the press (`Input.is_action_just_pressed`) and compare at the release. Show the charge while it grows.
- Show the right signs: note whether the last event was a key or an `InputEventJoypadButton`.

Control feels good when it forgives. A press that came a little too early or too late still counts:

**lib/grace.gd**
```gdscript
class_name Grace
extends RefCounted
## Remembers for a moment that something was so: a press that came a little early, a footing just lost.

var _keep: float
var _left := 0.0

func _init(seconds: float) -> void:
	_keep = seconds

func feed(is_so: bool, delta: float) -> bool:  # once in every physics frame
	_left = _keep if is_so else maxf(0.0, _left - delta)
	return _left > 0.0

func spend() -> void:  # used: it must not count twice
	_left = 0.0
```

`var early := Grace.new(0.12)` and `var late := Grace.new(0.1)`; each frame `var wants := early.feed(Input.is_action_just_pressed("act"), delta)` and `var can := late.feed(is_on_floor(), delta)`; when both are true do it, and `spend()` both. Besides: reach full speed in 0.05 to 0.15 s and stand still in less, make the falling half of a jump quicker than the rising one, make the shape that gets hurt smaller than the picture and the one that collects bigger. Show that a press arrived in the same frame, even if the act takes longer. Shaking of a gamepad: `Input.start_joy_vibration(device, weak, strong, seconds)`, short and with an option to turn it off.

A press during an act that cannot be broken off is kept (`Grace`) and done right after it. Say which acts can be broken off by which: moving breaks off waiting, dodging breaks off everything but being hit. That list makes more of the feel than any animation.

## 10. Bodies and movement

| It is | Node | Moved by |
|---|---|---|
| a figure that obeys at once | `CharacterBody2D/3D` | `velocity`, then `move_and_slide()` in `_physics_process` |
| a thing that falls, rolls, is pushed | `RigidBody2D/3D` | `apply_central_impulse()`, `apply_central_force()`; its place only in `_integrate_forces()` |
| a door, a lift, a platform | `AnimatableBody2D/3D` | tween or animation with `sync_to_physics`; it takes along who stands on it |
| something that never moves | `StaticBody2D/3D` | not at all |
| a place that notices | `Area2D/3D` | anything; signals `body_entered`, `area_entered` |

- **Layers say what a thing is, the mask what it looks for.** The setting `layer_3` has the value 4, `layer_4` the value 8. Only one of two bodies needs to look for the other. Most "it does not collide" comes from here: print both, and run with `--debug-collisions`.
- Turn and stretch the picture, never the body: a scaled body breaks its shapes. Put the picture under a node of its own, and the origin at the feet.
- Figures are capsules: a box hangs on edges. Keep shapes simple and a bit smaller than the picture. `move_and_slide()` does not need `delta`; `move_and_collide()` does.
- Gravity goes on working on the floor, otherwise `is_on_floor()` is false. Walking down slopes: `floor_snap_length`; the steepest slope: `floor_max_angle`. Seen from above: `motion_mode = CharacterBody2D.MOTION_MODE_FLOATING`.
- After `move_and_slide()` ask `get_slide_collision(i)` who was hit. A figure does not push a `RigidBody` by itself: give it an impulse there.
- A new area sees nobody until physics has run once. Two areas hear of each other by `area_entered`. A `RigidBody` reports hits only with `contact_monitor = true` and `max_contacts_reported` above 0.
- Fast small things go through walls: use a ray from the old place to the new one, or `continuous_cd`.
- Movement looks jerky on fast screens: `physics/common/physics_interpolation` on, and `reset_physics_interpolation()` after a jump to another place.

**lib/walker_2d.gd** moves a figure seen from the side or from above. It needs `Motion` and `Grace`.
```gdscript
class_name Walker2D
extends CharacterBody2D
## Moves a body seen from the side or from above. Whoever steers it sets `wish` and calls jump() and release(): the player, an opponent, a test.

signal jumped
signal landed(speed: float)

@export var from_above := false
@export var speed := 300.0
@export var speed_up := 0.08  # seconds to full speed
@export var slow_down := 0.06
@export_group("Jump")
@export var height := 130.0
@export var rise := 0.36  # seconds to the top
@export var heavier_down := 1.6  # falling is quicker than rising
@export var jumps := 1  # 2: once more in the air
@export var fastest_fall := 1100.0

var wish := Vector2.ZERO  # from -1 to 1
var _early := Grace.new(0.12)
var _late := Grace.new(0.1)
var _asked := false
var _left := 0

func _ready() -> void:
	motion_mode = MOTION_MODE_FLOATING if from_above else MOTION_MODE_GROUNDED

func jump() -> void:
	_asked = true

func release() -> void:  # let go early: a small jump
	if velocity.y < 0.0:
		velocity.y *= 0.45

func _physics_process(delta: float) -> void:
	if from_above:
		var goal := wish.limit_length() * speed
		velocity = velocity.move_toward(goal, speed / (speed_up if goal else slow_down) * delta)
		move_and_slide()
		return
	var force := Motion.jump(height, rise)
	velocity.x = move_toward(velocity.x, wish.x * speed, speed / (speed_up if wish.x else slow_down) * delta)
	var wants := _early.feed(_asked, delta)
	_asked = false
	var stands := _late.feed(is_on_floor(), delta)
	if is_on_floor():
		_left = jumps
	elif not stands and _left == jumps:
		_left = jumps - 1  # walked off an edge: the first jump is gone
	if wants and _left > 0:
		_left -= 1
		_early.spend()
		_late.spend()
		velocity.y = -force.x
		jumped.emit()
	else:
		velocity.y = minf(velocity.y + force.y * (heavier_down if velocity.y > 0.0 else 1.0) * delta, fastest_fall)
	var was_up := not is_on_floor()
	var down := velocity.y
	move_and_slide()
	if was_up and is_on_floor():
		landed.emit(down)
```

**lib/walker_3d.gd** does it in 3D, over slopes, up steps, and pushes loose things.
```gdscript
class_name Walker3D
extends CharacterBody3D
## Moves a body over ground, slopes and steps. steer() takes the stick or the keys and where the camera looks.

signal jumped
signal landed(speed: float)

@export var speed := 5.0
@export var speed_up := 0.12
@export var slow_down := 0.08
@export var in_air := 0.35  # how much of the control is left there
@export var turn := 12.0  # radians a second toward the way; 0 when the mouse turns the body
@export var step := 0.35  # the highest step it walks up
@export var height := 1.1
@export var rise := 0.35
@export var push := 2.0  # on loose things in the way

var _wish := Vector3.ZERO
var _early := Grace.new(0.12)
var _late := Grace.new(0.1)
var _asked := false

func steer(input: Vector2, view := 0.0) -> void:  # view: rotation.y of the camera
	_wish = Vector3(input.x, 0, input.y).limit_length().rotated(Vector3.UP, view)

func jump() -> void:
	_asked = true

func _physics_process(delta: float) -> void:
	var force := Motion.jump(height, rise)
	var flat := Vector3(velocity.x, 0, velocity.z)
	var hold := 1.0 if is_on_floor() else in_air
	flat = flat.move_toward(_wish * speed, speed / (speed_up if _wish else slow_down) * hold * delta)
	velocity = Vector3(flat.x, velocity.y - force.y * (1.5 if velocity.y < 0.0 else 1.0) * delta, flat.z)
	var wants := _early.feed(_asked, delta)
	_asked = false
	if _late.feed(is_on_floor(), delta) and wants:
		_early.spend()
		_late.spend()
		velocity.y = force.x
		jumped.emit()
	if turn and _wish:
		rotation.y = rotate_toward(rotation.y, atan2(-_wish.x, -_wish.z), turn * delta)  # the front is -Z
	if is_on_floor() and flat:
		_climb(flat * delta)
	var was_up := not is_on_floor()
	var down := velocity.y
	move_and_slide()
	for i in get_slide_collision_count():
		var hit := get_slide_collision(i)
		if hit.get_collider() is RigidBody3D:
			hit.get_collider().apply_impulse(-hit.get_normal() * push * delta * 10.0, hit.get_position() - hit.get_collider().global_position)
	if was_up and is_on_floor():
		landed.emit(down)

## Blocked at the feet but free a little higher: lift it onto the step.
func _climb(way: Vector3) -> void:
	var hit := KinematicCollision3D.new()
	if not test_move(global_transform, way, hit) or hit.get_normal().y > cos(floor_max_angle):
		return
	var up := global_transform.translated(Vector3.UP * step)
	var ahead := way.normalized() * maxf(way.length(), 0.15)  # far enough that the round foot stands on the step
	if test_move(global_transform, Vector3.UP * step) or test_move(up, ahead):
		return
	if test_move(up.translated(ahead), Vector3.DOWN * step, hit) and hit.get_normal().y > cos(floor_max_angle):
		global_position = up.translated(ahead).origin + hit.get_travel()
```

Whoever steers is a script of its own: for the player `walker.wish.x = Input.get_axis("left", "right")`, `if Input.is_action_just_pressed("act"): walker.jump()`, and `walker.release()` when it is let go. An opponent sets the same values from its thinking, and a test sets them too. Animation only looks: it reads `velocity`, `is_on_floor()` and the signals, and decides nothing. More abilities (climbing, sliding, flying) are states that set `velocity` themselves; then put the body of `_physics_process` into a function and call it only in the state "normal".

**lib/motion.gd** has the sums that are needed everywhere.
```gdscript
class_name Motion

## Speed (x) and gravity (y) of a jump that is so high and takes so many seconds to its top.
static func jump(height: float, rise: float) -> Vector2:
	return Vector2(2.0 * height / rise, 2.0 * height / (rise * rise))

## Smooth following of numbers, vectors and colours, the same at every frame rate. half: seconds for half of the way.
static func follow(from: Variant, to: Variant, half: float, delta: float) -> Variant:
	return lerp(from, to, 1.0 - pow(0.5, delta / half))

## The speed something needs to come down at a place after so many seconds.
static func throw(from: Vector3, to: Vector3, seconds: float, gravity := 9.8) -> Vector3:
	return (to - from) / seconds + Vector3.UP * 0.5 * gravity * seconds

## The first thing on a line: collider, position, normal. Empty when the line is free.
static func ray(node: Node3D, from: Vector3, to: Vector3, mask := 1, without: Array[RID] = []) -> Dictionary:
	return node.get_world_3d().direct_space_state.intersect_ray(PhysicsRayQueryParameters3D.create(from, to, mask, without))

static func ray_2d(node: Node2D, from: Vector2, to: Vector2, mask := 1, without: Array[RID] = []) -> Dictionary:
	return node.get_world_2d().direct_space_state.intersect_ray(PhysicsRayQueryParameters2D.create(from, to, mask, without))

## All bodies within a circle, the nearest first.
static func around_2d(node: Node2D, at: Vector2, radius: float, mask := 1) -> Array:
	var ask := PhysicsShapeQueryParameters2D.new()
	ask.shape = CircleShape2D.new()
	ask.shape.radius = radius
	ask.transform.origin = at
	ask.collision_mask = mask
	var found := node.get_world_2d().direct_space_state.intersect_shape(ask).map(func(hit: Dictionary) -> Node2D: return hit.collider)
	found.sort_custom(func(a: Node2D, b: Node2D) -> bool: return a.global_position.distance_squared_to(at) < b.global_position.distance_squared_to(at))
	return found

## The direction to walk in, along the navigation mesh. Zero when it is there.
static func way(agent: NavigationAgent3D, goal: Vector3) -> Vector3:
	if agent.target_position.distance_to(goal) > 0.5:  # a new path every frame is dear, and never gets past its first point
		agent.target_position = goal
	if agent.is_navigation_finished():
		return Vector3.ZERO
	return (agent.get_next_path_position() - agent.get_parent().global_position).slide(Vector3.UP).normalized()
```

Push toward a speed with `velocity = velocity.move_toward(wish, push * delta)`: linear, exact, and it stops. `Motion.follow` slows down near its goal: for cameras, pointers and colours. `lerp(x, goal, 0.1)` in every frame is wrong, since it depends on the frame rate. Turn with `rotate_toward` or `lerp_angle`, never with `lerp`, which goes the long way round at 180 degrees.

- **Levels must fit the body.** Work out the jump (`height`, and width = `speed * time in the air`) and make steps 70 % of it for normal ways, 90 % for hard ones. Write both numbers down, and check maps against them in a test.
- **Hits**: one `Area` that hurts (shape on for 2 to 5 frames at the height of the blow) and one that can be hurt. Keep a list of who was hit by this blow already. A short stop (`Juice.freeze`), a push away from the blow, and a moment without harm belong to it.
- **Moving ground**: `AnimatableBody` with `sync_to_physics`, moved in `_physics_process` or by an `AnimationPlayer` whose `callback_mode_process` is physics. Who stands on it is carried along; on leaving `platform_on_leave` decides about the speed.
- **Joints**: `PinJoint`, `HingeJoint3D`, `Generic6DOFJoint3D` between two bodies (`node_a`, `node_b`). Ropes and chains of more than six parts tremble: fewer and heavier parts, or draw a curve and compute only the end. Masses joined together should not differ by more than ten times.
- **Jolt** is the physics of new 3D projects. Things at rest sleep; wake them with `sleeping = false` when the ground below goes away.
- **Many moving bodies** touch each other a lot: let small loose bits collide only with the world (mask), and take them away after a while.
- **Water, wind, belts**: an `Area` with `gravity_space_override`, `linear_damp` or your own push in `_physics_process` for each overlapping body.

## 11. Cameras

- **2D**: `Camera2D` under the figure or following it, `position_smoothing_enabled`, limits at the edge of the level, `reset_smoothing()` after a jump. Look a little ahead in the direction of movement. For pixel art move it in whole pixels (`rendering/2d/snap/snap_2d_transforms_to_pixel`).
- **3D from behind**: a `SpringArm3D` whose `top_level` is true follows the figure's place and is turned by the mouse; the camera hangs on it and comes closer before walls. Exclude the figure with `add_excluded_object(get_rid())`.
- **Through the eyes**: turn the body left and right, and only the camera up and down, `clampf` to 85 degrees. Field of view 75 to 90.
- **Several things in view**: take the box around all of them, go to its middle, and zoom by its size, both with `Motion.follow`.

**lib/orbit.gd** is the camera from behind, `lib/view_2d.gd` the one for 2D. Both need `Motion`.
```gdscript
class_name Orbit
extends SpringArm3D
## A camera behind something. It turns with the mouse or by look(), follows softly and comes closer before walls.

@export var target: Node3D
@export var above := 1.5
@export var distance := 4.5
@export var mouse := 0.003  # radians a pixel; let the user set it
@export var highest := 70.0
@export var lowest := -60.0

var camera := Camera3D.new()

func _ready() -> void:
	top_level = true
	spring_length = distance
	margin = 0.2
	shape = SphereShape3D.new()
	shape.radius = 0.2
	add_child(camera)
	if target is CollisionObject3D:
		add_excluded_object(target.get_rid())
	if target:
		global_position = target.global_position + Vector3.UP * above

func look(way: Vector2) -> void:  # radians
	rotation.y = wrapf(rotation.y - way.x, -PI, PI)
	rotation.x = clampf(rotation.x - way.y, deg_to_rad(lowest), deg_to_rad(highest))

func _unhandled_input(event: InputEvent) -> void:
	if event is InputEventMouseMotion and Input.mouse_mode == Input.MOUSE_MODE_CAPTURED:
		look(event.relative * mouse)

func _physics_process(delta: float) -> void:
	if target:
		global_position = Motion.follow(global_position, target.global_position + Vector3.UP * above, 0.04, delta)
```

**lib/view_2d.gd**
```gdscript
class_name View2D
extends Camera2D
## Holds one or several things in view: looks ahead of one, zooms out for several, and stays inside the level.

@export var targets: Array[Node2D] = []
@export var ahead := 0.25  # seconds of the way it looks ahead
@export var room := Vector2(200, 150)  # around several things
@export var closest := 1.0
@export var farthest := 0.4
@export var level := Rect2()  # empty: no limits

var _before := Vector2.INF

func _ready() -> void:
	if level:
		limit_left = int(level.position.x)
		limit_top = int(level.position.y)
		limit_right = int(level.end.x)
		limit_bottom = int(level.end.y)

func _physics_process(delta: float) -> void:
	var there := targets.filter(func(t: Variant) -> bool: return is_instance_valid(t))
	if there.is_empty():
		return
	var box := Rect2(there[0].global_position, Vector2.ZERO)
	for thing: Node2D in there:
		box = box.expand(thing.global_position)
	var goal := box.get_center()
	if there.size() == 1:
		if _before != Vector2.INF:
			goal += ((goal - _before) / delta).limit_length(900.0) * ahead
		_before = box.get_center()
	var fits := get_viewport_rect().size / (box.size + room * 2.0)
	zoom = Motion.follow(zoom, Vector2.ONE * clampf(minf(fits.x, fits.y), farthest, closest), 0.2, delta)
	global_position = Motion.follow(global_position, goal, 0.12, delta)
```

Steer relative to it: `walker.steer(Input.get_vector("left", "right", "up", "down"), orbit.rotation.y)`. Aiming over the shoulder is the same arm with a shorter `spring_length`, `h_offset` of 0.5 on the camera, and a body that turns with the view.

- Move the camera after what it follows: in `_process` with physics interpolation, or in `_physics_process` with the body.
- Long flights and sudden turns make people ill. Less is better. Give options for the speed of turning, turning it upside down, the field of view and the shaking.
- **Screens within the screen**: a `SubViewport` with a camera of its own gives mirrors, maps, portraits and split screens (two `SubViewportContainer` beside each other, the second with `world_3d` or `world_2d` of the first). Each one costs as much as a picture of its size.
- **From side to side of a doorway**: fixed cameras per room, switched with `make_current()` when an area is entered, suit quiet games and save much trouble.

## 12. Menus and text on the screen

Containers place controls, never you: `MarginContainer` around all, then `VBoxContainer`, `HBoxContainer`, `CenterContainer`, `GridContainer`, `ScrollContainer`. A control inside a container ignores `position` and `size`; it obeys `custom_minimum_size` and `size_flags_*`. Outside one, give it a place with `set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)`. The shorter `set_anchors_preset` keeps the size it has: called after `add_child` it leaves a control of size zero, and what should be centred sits in the corner. A container stretches its children to its own height: a row of numbers in a margin that fills the screen needs `size_flags_vertical = Control.SIZE_SHRINK_BEGIN`, or its text hangs in the middle, over the player. The interface lives in a `CanvasLayer`, so that the camera does not move it. One `Theme` gives all screens one look:

**lib/look.gd**
```gdscript
class_name Look

const INK := Color("f4ede4")
const PANEL := Color("2a2438")
const ACCENT := Color("ee7238")
static var _theme: Theme

static func theme() -> Theme:
	if _theme:
		return _theme
	_theme = Theme.new()
	_theme.default_font_size = 22
	_theme.set_color("font_color", "Label", INK)
	_theme.set_type_variation("Title", "Label")
	_theme.set_font_size("font_size", "Title", 44)
	_theme.set_stylebox("panel", "PanelContainer", flat(PANEL, 18, 32))
	_theme.set_stylebox("normal", "Button", flat(PANEL.lightened(0.1), 10, 14))
	_theme.set_stylebox("hover", "Button", flat(PANEL.lightened(0.2), 10, 14))
	_theme.set_stylebox("pressed", "Button", flat(ACCENT.darkened(0.2), 10, 14))
	var ring := flat(Color.TRANSPARENT, 10, 14)
	ring.set_border_width_all(3)
	ring.border_color = ACCENT
	_theme.set_stylebox("focus", "Button", ring)
	for state in ["font_color", "font_hover_color", "font_focus_color", "font_pressed_color"]:
		_theme.set_color(state, "Button", INK)
	_theme.set_constant("separation", "VBoxContainer", 14)
	return _theme

static func flat(color: Color, corner: int, pad: int) -> StyleBoxFlat:
	var box := StyleBoxFlat.new()
	box.bg_color = color
	box.set_corner_radius_all(corner)
	box.set_content_margin_all(pad)
	return box

## A title and buttons in the middle of the screen. actions: the words of each button and what it does.
static func menu(title: String, actions: Dictionary) -> Control:
	var back := ColorRect.new()
	back.color = Color(0, 0, 0, 0.55)
	back.set_anchors_preset(Control.PRESET_FULL_RECT)
	back.theme = theme()
	var middle := CenterContainer.new()
	middle.set_anchors_preset(Control.PRESET_FULL_RECT)
	back.add_child(middle)
	var panel := PanelContainer.new()
	middle.add_child(panel)
	var list := VBoxContainer.new()
	list.custom_minimum_size.x = 320
	panel.add_child(list)
	var head := Label.new()
	head.text = title
	head.theme_type_variation = "Title"
	head.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	list.add_child(head)
	for words: String in actions:
		var button := Button.new()
		button.text = words
		button.pressed.connect(actions[words])
		list.add_child(button)
	return back
```

- A full-screen control that only holds others needs `mouse_filter = MOUSE_FILTER_IGNORE`. Otherwise no click reaches the game.
- Somebody with a gamepad needs a focused button: `grab_focus()` whenever a menu opens (`menu.find_next_valid_focus().grab_focus()`), and a focus look that can be seen.
- Pause: `get_tree().paused = true` stops all whose `process_mode` is inherited. The menu itself needs `PROCESS_MODE_ALWAYS`. Set it back before changing the scene.
- Try 1280 x 720, 1920 x 1080 and a narrow window (`--resolution 800x900`): take a picture of each. No fixed widths for text: other languages are longer. Wrap with `autowrap_mode`. Write texts through `tr("KEY")` from the start if there may be more than one language.
- Text over the game needs a dark plate or an outline (`outline_size`, `font_outline_color`), and at least size 18. Never tell something by colour alone.
- Update a label when its signal comes, not every frame. Long lists: add rows once and change their text.
- `Control._draw()` with `draw_rect`, `draw_arc`, `draw_string` makes meters and maps without pictures; `queue_redraw()` when the value changed.

**lib/options_page.gd** shows all options, and waits for a new key when one is pressed. It needs `Look` and `Options`.
```gdscript
class_name OptionsPage
extends VBoxContainer
## Volumes, window and keys, ready to be put into a menu. Everything is kept by Options at once.

signal closed

var _waiting: Button  # the key that is being set
var _action := ""
var _rows := VBoxContainer.new()

func _ready() -> void:
	theme = Look.theme()
	var roll := ScrollContainer.new()  # many keys do not push "Back" out of the window
	roll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	roll.follow_focus = true
	var air := MarginContainer.new()
	air.size_flags_horizontal = SIZE_EXPAND_FILL
	air.add_theme_constant_override("margin_right", 20)
	air.add_child(_rows)
	roll.add_child(air)
	add_child(roll)
	for bus: String in Options.BUSES:
		var slider := HSlider.new()
		slider.max_value = 1.0
		slider.step = 0.05
		slider.value = Options.values["volume_" + bus]
		slider.value_changed.connect(func(value: float) -> void: Options.put("volume_" + bus, value))
		_row(bus, slider)
	var full := CheckButton.new()
	full.button_pressed = Options.values.fullscreen
	full.toggled.connect(func(on: bool) -> void: Options.put("fullscreen", on))
	_row("Fullscreen", full)
	for action in Options.actions():
		var button := Button.new()
		button.text = Options.key_name(action)
		button.pressed.connect(_ask.bind(button, String(action)))
		Options.changed.connect(func(_name: String) -> void: button.text = Options.key_name(action))
		_row(String(action).capitalize(), button)
	var back := Button.new()
	back.text = "Back"
	back.pressed.connect(closed.emit)
	add_child(back)
	(_rows.get_child(0).get_child(1) as Control).grab_focus.call_deferred()
	await get_tree().process_frame
	roll.custom_minimum_size.y = minf(_rows.get_combined_minimum_size().y, get_viewport_rect().size.y - 240.0)

func _row(words: String, what: Control) -> void:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 24)
	var label := Label.new()
	label.text = words
	label.size_flags_horizontal = SIZE_EXPAND_FILL
	what.custom_minimum_size.x = 260
	what.size_flags_vertical = SIZE_SHRINK_CENTER
	row.add_child(label)
	row.add_child(what)
	_rows.add_child(row)

func _ask(button: Button, action: String) -> void:
	_waiting = button
	_action = action
	button.text = "..."

func _input(event: InputEvent) -> void:
	if not _waiting or not event.is_pressed() or not (event is InputEventKey or event is InputEventMouseButton or event is InputEventJoypadButton):
		return
	get_viewport().set_input_as_handled()
	var button := _waiting
	_waiting = null
	if event.is_action("ui_cancel") and _action != "pause":
		button.text = Options.key_name(_action)
	else:
		Options.rebind(_action, event)
	button.grab_focus.call_deferred()
```

**lib/slot.gd** shows a `Stock` and lets things be dragged, from one to another too.
```gdscript
class_name Slot
extends PanelContainer
## One place of a Stock on the screen: drag it onto another one. Works for cards, tools and anything that is laid somewhere.

var stock: Stock
var index := 0
var picture_of: Callable  # func(kind: String) -> Texture2D
var _picture := TextureRect.new()
var _count := Label.new()

static func grid(from: Stock, columns: int, pictures: Callable) -> GridContainer:
	var made := GridContainer.new()
	made.columns = columns
	for i in from.places.size():
		var slot := Slot.new()
		slot.stock = from
		slot.index = i
		slot.picture_of = pictures
		made.add_child(slot)
	return made

func _ready() -> void:
	custom_minimum_size = Vector2(72, 72)
	add_theme_stylebox_override("panel", Look.flat(Look.PANEL, 10, 6))
	focus_mode = FOCUS_ALL
	_picture.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	_picture.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	_count.size_flags_horizontal = SIZE_SHRINK_END
	_count.size_flags_vertical = SIZE_SHRINK_END
	for part: Control in [_picture, _count]:
		part.mouse_filter = MOUSE_FILTER_IGNORE
		add_child(part)
	stock.changed.connect(show_it)
	show_it()

func show_it() -> void:
	var what: Variant = stock.places[index]
	_picture.texture = picture_of.call(what[0]) if what else null
	_count.text = str(what[1]) if what and what[1] > 1 else ""
	tooltip_text = tr(what[0]) if what else ""

func _get_drag_data(_at: Vector2) -> Variant:
	if stock.places[index] == null:
		return null
	var ghost := TextureRect.new()
	ghost.texture = _picture.texture
	ghost.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	ghost.size = size * 0.8
	set_drag_preview(ghost)
	return self

func _can_drop_data(_at: Vector2, what: Variant) -> bool:
	return what is Slot

func _drop_data(_at: Vector2, what: Variant) -> void:
	what.stock.move(what.index, stock, index)
```

`add_child(Slot.grid(stock, 5, func(kind: String) -> Texture2D: return load("res://things/%s.png" % kind)))`. Dragging needs the three functions `_get_drag_data`, `_can_drop_data` and `_drop_data`; with a gamepad "take" and "lay down" on the focused place do the same.

**Laying out a screen.** Think in boxes: what hangs at which edge, what grows, what stays. A `MarginContainer` over the whole screen with 3 to 5 % on all sides; in it a column; in it rows. What should grow has `size_flags_horizontal = SIZE_EXPAND_FILL`, and a share by `size_flags_stretch_ratio`. Empty growing controls push others to the edges. Panels are not wider than 60 letters of text. Everything that belongs together stands close, and groups have twice that distance.

- **One size does not fit all screens.** `canvas_items` with `expand` scales everything with the window; on phones in portrait put rows under each other instead: compare `size.x < size.y` in `resized`. Keep clear of notches: `DisplayServer.get_display_safe_area()`.
- **Lists of things**: a small scene for one row with a function `fill(data)`, and a loop. Above some hundred rows use `ItemList` or `Tree`.
- **Order of a menu**: the most likely thing first and focused, "quit" last. Back is always the same key and goes one step. Ask before what cannot be undone, with words for what will happen on the buttons ("Delete", "Keep"), not "Yes" and "No".
- **Names and bars over heads**: `Label3D` with `billboard`, or a control moved each frame to `camera.unproject_position(head)`, hidden when `camera.is_position_behind(head)`.
- **Text with colours and pictures**: `RichTextLabel` with `bbcode_enabled`, `[color=#ffcc66]`, `[img=24]res://key.png[/img]`, `[wave]`, `[shake]`, `[url=fact]` with the signal `meta_clicked`. What a user typed in is shown with `text.replace("[", "[lb]")`.
- **Movement of menus**: 0.15 to 0.25 s, from small to full size or in from an edge, and never so long that somebody waits for it. Move a child of the container's child, or set `pivot_offset` and change `scale`: containers put positions back.
- **Numbers that count up**, bars with a slow second bar behind them, and a small jump of the icon tell more than the number itself.



## 13. Talk and story

**lib/story.gd** reads talk from a text file that a writer can change.
```gdscript
class_name Story
extends RefCounted
## Talk, choices and small facts from a plain text that a writer can edit:
##  # start              a place to jump to
##     Ada: Hello {name}.   somebody says something; a line without a name is the teller
##     * Who are you? -> who       a choice, and where it leads
##     if met -> again      only when this fact is true (if not met -> ...)
##     set met = true       a fact; also numbers and sums: set gold = gold - 5
##     do open_door         tells the game to do something
##     -> start             goes there; "-> end" ends

signal asked(what: String)  # from "do"

var facts := {}
var _lines: Array[String] = []
var _places := {}
var _at := 0

func _init(text: String) -> void:
	for line in text.split("\n"):
		line = line.strip_edges()
		if line.begins_with("# "):
			_places[line.substr(2)] = _lines.size()
		elif line and not line.begins_with("//"):
			_lines.append(line)

func go(place: String) -> void:
	assert(place == "end" or _places.has(place), "The story has no place " + place)
	_at = _places.get(place, _lines.size())

## The next thing to show: {who, text, choices}, where choices are [words, place]. Empty at the end.
func next() -> Dictionary:
	while _at < _lines.size():
		var line := _lines[_at]
		_at += 1
		if line.begins_with("-> "):
			go(line.substr(3))
		elif line.begins_with("if "):
			var wish := line.substr(3).get_slice(" -> ", 0)
			if bool(work_out(wish)):
				go(line.get_slice(" -> ", 1))
		elif line.begins_with("set "):
			facts[line.substr(4).get_slice("=", 0).strip_edges()] = work_out(line.substr(line.find("=") + 1))
		elif line.begins_with("do "):
			asked.emit(line.substr(3))
		elif not line.begins_with("* "):
			var named := line.find(": ") > 0 and not " " in line.get_slice(": ", 0)
			return {"who": line.get_slice(": ", 0) if named else "", "text": (line.substr(line.find(": ") + 2) if named else line).format(facts), "choices": _choices()}
		else:  # choices without a sentence before them
			_at -= 1
			return {"who": "", "text": "", "choices": _choices()}
	return {}

func _choices() -> Array:
	var found := []
	while _at < _lines.size() and _lines[_at].begins_with("* "):
		var words := _lines[_at].substr(2)
		found.append([words.get_slice(" -> ", 0).format(facts), words.get_slice(" -> ", 1)])
		_at += 1
	return found

func work_out(sum: String) -> Variant:  # unknown facts count as false
	var names := RegEx.create_from_string("[A-Za-z_]\\w*").search_all(RegEx.create_from_string("\"[^\"]*\"").sub(sum, "", true)).map(func(m: RegExMatch) -> String: return m.get_string()).filter(func(n: String) -> bool: return n not in ["true", "false", "not", "and", "or"])
	var ask := Expression.new()
	if ask.parse(sum, names) != OK:
		push_error("Story: " + sum + ": " + ask.get_error_text())
		return false
	return ask.execute(names.map(func(n: String) -> Variant: return facts.get(n, false)))

## Every jump must lead somewhere: for a test.
func holes() -> Array[String]:
	var bad: Array[String] = []
	for line in _lines:
		if "-> " in line and line.get_slice("-> ", 1) != "end" and not _places.has(line.get_slice("-> ", 1)):
			bad.append(line)
	return bad
```

The scene asks `story.next()` and shows what comes: the name, the text letter by letter, and a button for each choice, which calls `story.go(choice[1])` and then the next one. Letter by letter: `label.visible_ratio = 0.0`, then a tween on `visible_ratio` to 1 over `label.get_total_character_count() / 45.0` seconds. The first press shows the whole text, the second goes on. `facts` goes into the save. Name the `.txt` files in `include_filter` when you export. A test walks through all places and asks `holes()`.

- People talk in short lines, two at a time on the screen, at most 60 letters wide. Somebody who wants to play must be able to skip; somebody who reads must be able to scroll back.
- Talk in the running game: small bubbles that need no press and vanish after `1 + letters / 15` seconds. Only one at a time, with a list of what waits.
- Tasks: a name, a state, and a list of conditions, which are facts. Look at the conditions when a fact changes, not in every frame.
- Scenes that play by themselves: an `AnimationPlayer` with tracks for cameras, figures and calls, or a list with `await`. They can always be skipped, and skipping leaves the same state as watching.

## 14. Languages, and people who see, hear and move differently

- Texts are keys: `tr("DOOR_LOCKED")`, in scenes the key itself as `text` (controls translate by themselves). The table is a `.csv`: first line `keys,en,de,fr`, then a line for each text; after `--import` name the made files in `internationalization/locale/translations`. Counting: `tr_n("APPLE", "APPLES", n) % n`. Names go in with `tr("HELLO").format({"name": name})`, never by gluing pieces: the order of words differs.
- Leave 40 % room. Try the longest language, and the `internationalization/pseudolocalization/use_pseudolocalization` setting, which shows texts that were forgotten. Fonts need the signs: a `FontFile` with `fallbacks`. Languages from right to left turn containers round by themselves (`layout_direction`).
- Dates, decimal commas and money are written by your own small functions, one place for all.
- **Seeing**: text from 18 pixels at 720 lines, with an option to make it bigger (`text_size` in `Options`); contrast of 4.5 to 1; shape or sign besides colour (red and green are the pair that fails most often); a strong outline as an option.
- **Hearing**: everything that matters is seen too: words for speech, a mark at the edge for sounds from outside the screen.
- **Moving**: all keys can be changed, holding can become pressing once, no quick hammering without another way, a slower game as an option (`Engine.time_scale`), everything with one hand if the kind allows it.
- **Reading and nerves**: pause at any time, no text that vanishes too early, flashing and shaking can be turned off, never more than three flashes a second.
- Screen readers: since 4.5 controls are announced; give pictures and bare buttons an `accessibility_name`.

## 15. Animation

| Need | Take |
|---|---|
| one value from here to there, once | `create_tween()` |
| several things in step, sounds and calls at exact moments | `AnimationPlayer` |
| pictures one after another | `AnimatedSprite2D` |
| a figure with bones that blends walking, turning, acting | `AnimationTree` |
| something that follows a value all the time | code in `_process` |

Tweens: `TRANS_BACK` or `TRANS_CUBIC` with `EASE_OUT` for what appears, `EASE_IN` for what leaves. `set_parallel()` runs all at once, `chain()` goes on afterwards, `tween_callback(queue_free)` ends it. A tween goes on when its reason is gone: keep it, and `kill()` it before a new one on the same property. Tweens of a node stop in the pause with that node.

**lib/clips.gd**
```gdscript
class_name Clips

## Clips out of a sheet whose pictures all have the same size. rows: {"run": [row, count, pictures per second, loops]}
static func sheet(texture: Texture2D, cell: Vector2i, rows: Dictionary) -> SpriteFrames:
	var made := SpriteFrames.new()
	made.remove_animation("default")
	for name: String in rows:
		made.add_animation(name)
		made.set_animation_speed(name, rows[name][2])
		made.set_animation_loop(name, rows[name][3])
		for i: int in rows[name][1]:
			var part := AtlasTexture.new()
			part.atlas = texture
			part.region = Rect2(Vector2(i, rows[name][0]) * Vector2(cell), cell)
			made.add_frame(name, part)
	return made

## Two clips blended by a number from 0 to 1, and a third one that can be laid over them. In the script of the figure:
## tree["parameters/move/blend_position"] = speed / top_speed
## tree["parameters/act/request"] = AnimationNodeOneShot.ONE_SHOT_REQUEST_FIRE
static func tree(player: AnimationPlayer, rest: String, move: String, act: String) -> AnimationTree:
	var blend := AnimationNodeBlendSpace1D.new()
	blend.min_space = 0.0
	blend.sync = true  # feet keep step while it blends
	blend.add_blend_point(clip(rest), 0.0, -1, "rest")
	blend.add_blend_point(clip(move), 1.0, -1, "move")
	var shot := AnimationNodeOneShot.new()
	shot.fadein_time = 0.08
	shot.fadeout_time = 0.15
	var graph := AnimationNodeBlendTree.new()
	graph.add_node("move", blend)
	graph.add_node("clip", clip(act))
	graph.add_node("act", shot)
	graph.connect_node("act", 0, "move")
	graph.connect_node("act", 1, "clip")
	graph.connect_node("output", 0, "act")
	var made := AnimationTree.new()
	made.tree_root = graph
	player.add_sibling(made)
	made.anim_player = made.get_path_to(player)
	made.active = true
	return made

## A machine of clips, where each pair says how long the crossing takes: machine(player, [["idle", "run", 0.15], ["run", "idle", 0.2]]).
## tree["parameters/playback"].travel("run") goes there, over others when there is no direct way.
static func machine(player: AnimationPlayer, ways: Array) -> AnimationTree:
	var graph := AnimationNodeStateMachine.new()
	for way: Array in ways:
		for name: String in [way[0], way[1]]:
			if not graph.has_node(name):
				graph.add_node(name, clip(name))
		var cross := AnimationNodeStateMachineTransition.new()
		cross.xfade_time = way[2]
		if not player.get_animation(way[0]).loop_mode:
			cross.switch_mode = AnimationNodeStateMachineTransition.SWITCH_MODE_AT_END  # what does not go round plays to its end
			cross.advance_mode = AnimationNodeStateMachineTransition.ADVANCE_MODE_AUTO
		graph.add_transition(way[0], way[1], cross)
	var made := AnimationTree.new()
	made.tree_root = graph
	player.add_sibling(made)
	made.anim_player = made.get_path_to(player)
	made.active = true
	made["parameters/playback"].start(ways[0][0])
	return made

static func clip(name: String) -> AnimationNodeAnimation:
	var made := AnimationNodeAnimation.new()
	made.animation = name
	return made
```

`play(name, 0.2)` fades from one clip to the next, and playing the same name again does not start it anew. Call functions from a track (`Animation.TYPE_METHOD`) for the moment of a hit or a step, and not with a timer beside it. An active `AnimationTree` rules the player: do not call `play()` then. When nothing moves although it plays, the paths of its tracks do not fit the scene: `track_get_path(i)`, relative to `root_node`.

`Clips.tree()` is for walking with an act over it; `Clips.machine()` for clearly separate clips. Both may be nested: a state of a machine can be a blend.

- **Legs and arms at work at once**: `AnimationNodeOneShot` or `AnimationNodeBlend2` with `filter_enabled` and `set_filter_path("Armature/Skeleton3D:chest", true)` for the bones above the hips.
- **Steps that do not slide**: play at `speed / speed_of_the_clip` (`AnimationNodeTimeScale`, or `player.speed_scale`). The speed of the clip comes from whoever made it: ask, or measure how far a foot moves while it is down.
- **The clip moves the body** (rolls, blows with a step): `root_motion_track` of the tree, and `velocity = basis * tree.get_root_motion_position() / delta`.
- **Bones by rule**: children of the `Skeleton3D` change the pose after the clip: `LookAtModifier3D` for heads and eyes with `use_angle_limitation`, `TwoBoneIK3D` for feet on uneven ground and hands on things, `SpringBoneSimulator3D` for hair, tails and cloaks, `PhysicalBoneSimulator3D` with `physical_bones_start_simulation()` for falling down limp. Their order among the children is the order of work.
- **Something in the hand**: `BoneAttachment3D` under the skeleton with `bone_name`, the thing below it, with an empty from the model as the grip.
- **Clips from elsewhere**: in the import settings of the skeleton a `BoneMap` with `SkeletonProfileHumanoid`; then clips of one figure fit another.
- **2D figures of parts**: `Skeleton2D` with `Bone2D` and `Polygon2D`, or simply pictures under each other, whose turning points lie at the joints. Many games need only four or five parts and a few tweens.
- **Without any clip**: stretch and squash by speed (`scale = Vector2(1 - s, 1 + s)` with the same volume), lean into the way, bob by `sin(way * 2 * PI / length_of_step)`, which follows the way and not the time. This looks alive long before there are drawings.

## 16. Sound

**autoload/sound.gd** answers from the first day, before there are files.
```gdscript
extends Node

const TONES := {  # from hertz, to hertz, seconds, share of noise
	"click": [700.0, 700.0, 0.04, 0.1], "good": [900.0, 1350.0, 0.12, 0.0], "bad": [440.0, 55.0, 0.5, 0.2],
	"start": [280.0, 620.0, 0.14, 0.0], "soft": [140.0, 60.0, 0.09, 0.5], "hard": [300.0, 70.0, 0.16, 0.6],
}
var _made := {}
var _voices: Array[AudioStreamPlayer] = []

func _ready() -> void:
	process_mode = Node.PROCESS_MODE_ALWAYS
	for i in 12:
		_voices.append(AudioStreamPlayer.new())
		add_child(_voices[i])

func play(what: String, loud := -8.0) -> void:
	if not _made.has(what):
		var path := "res://sounds/%s.ogg" % what
		_made[what] = load(path) if ResourceLoader.exists(path) else tone.callv(TONES.get(what, [440.0, 440.0, 0.1, 0.0]))
	for voice in _voices:
		if not voice.playing:
			voice.stream = _made[what]
			voice.volume_db = loud
			voice.pitch_scale = randf_range(0.94, 1.06)  # never twice exactly the same
			voice.play()
			return

func tone(from: float, to: float, seconds: float, noise: float) -> AudioStreamWAV:
	var rate := 22050
	var count := int(seconds * rate)
	var data := PackedByteArray()
	data.resize(count * 2)
	var phase := 0.0
	for i in count:
		var t := i / float(count)
		phase += lerpf(from, to, t) / rate
		var wave := lerpf(signf(sin(phase * TAU)) * 0.5 + sin(phase * TAU) * 0.5, randf_range(-1, 1), noise)
		data.encode_s16(i * 2, int(wave * pow(1.0 - t, 2) * minf(1.0, i / 60.0) * 26000))
	var made := AudioStreamWAV.new()
	made.format = AudioStreamWAV.FORMAT_16_BITS
	made.mix_rate = rate
	made.data = data
	return made
```

**autoload/music.gd** fades between pieces.
```gdscript
extends Node
## Music that fades from one piece to the next, and steps back while somebody speaks.

var _players: Array[AudioStreamPlayer] = []
var _now := 0
var _fade: Tween

func _ready() -> void:
	process_mode = Node.PROCESS_MODE_ALWAYS
	for i in 2:
		_players.append(AudioStreamPlayer.new())
		_players[i].bus = "Music" if AudioServer.get_bus_index("Music") >= 0 else "Master"
		add_child(_players[i])

func play(piece: AudioStream, seconds := 1.5) -> void:  # null fades into silence
	if _players[_now].playing and _players[_now].stream == piece:
		return
	var old := _players[_now]
	_now = 1 - _now
	if _fade:
		_fade.kill()
	_fade = create_tween().set_parallel()
	_fade.tween_property(old, "volume_linear", 0.0, seconds)
	_fade.tween_callback(old.stop).set_delay(seconds)
	if piece:
		_players[_now].stream = piece
		_players[_now].volume_linear = 0.0
		_players[_now].play()
		_fade.tween_property(_players[_now], "volume_linear", 1.0, seconds)

func quieter(share := 0.35, seconds := 0.3) -> void:  # quieter(1.0) brings it back
	create_tween().tween_property(_players[_now], "volume_linear", share, seconds)
```

Short sounds are `.wav`, music is `.ogg`; whether it goes round is set on the stream: `stream.loop = true`. Sounds with a place use `AudioStreamPlayer2D/3D`. Vary pitch and choose among three or four recordings for what is heard often. Change music by fading two players across each other for a second. In a browser nothing is heard until the first click or key: begin with a title screen. You cannot hear it: say so, and leave all volumes in one place.

- **Layers that answer the game**: `AudioStreamSynchronized` plays several tracks of one piece exactly together; turn each up and down with `set_sync_stream_volume(i, db)`. `AudioStreamInteractive` goes from clip to clip on the beat (`add_transition`), by `player["parameters/switch_to_clip"] = "fight"`.
- **Variations**: `AudioStreamRandomizer` holds several recordings with random pitch.
- **Rooms**: a bus with `AudioEffectReverb`, and an `Area3D` with `reverb_bus_enabled`, or switch the `bus` of the players. Muffled behind a wall: `AudioEffectLowPassFilter` on a bus, or `attenuation_filter_cutoff_hz` on the player.
- **Distance**: `unit_size` is where it is at full strength, `max_distance` where it ends and costs nothing more.
- **Loudness**: effects around -12 dB at the peak, music 6 to 10 dB lower, speech on top, and an `AudioEffectHardLimiter` on "Master". At most three or four of the same sound at a time.
- What needs a sound first: the press of the player, the blow, the loss, the gain, the click in menus. Then steps and the quiet noise of the place, which makes silence believable.

## 17. Looks in 2D

- **Order**: later nodes are drawn over earlier ones; `z_index` breaks that order where needed; `y_sort_enabled` on the parent sorts figures by their feet; `CanvasLayer` puts whole planes in front or behind. Far backgrounds are `Parallax2D` with `scroll_scale` below 1 and `repeat_size`.
- **Pixel art**: `rendering/textures/canvas_textures/default_texture_filter` to 0, a small viewport such as 320 x 180 with the stretch mode `viewport`, `display/window/stretch/scale_mode` to `integer`, one size of pixel everywhere.
- **Placeholders that hold**: `Polygon2D`, `Line2D` and `_draw()` in three or four colours of one palette look better than mixed found pictures. Make the background calmer and darker or paler than what moves. Danger, help and the player each have a colour that nothing else has.
- **Light**: a `CanvasModulate` darkens all, `PointLight2D` with a soft round `GradientTexture2D` brings it back; shadows need `LightOccluder2D`.
- **Particles**: `CPUParticles2D/3D` work everywhere, `GPUParticles2D/3D` are for thousands. Single bursts need `one_shot`, `explosiveness = 1`, and `emitting = true` after they are in the tree.
- **Tiles**: a `TileSet` made in code, for maps from text, data or chance. `layer.set_cell(cell, 0, Vector2i(column, row))` places one, `local_to_map()` and `map_to_local()` convert. Edges that fit by themselves: terrains drawn in the editor, then `set_cells_terrain_connect()`.

**lib/tiles.gd**
```gdscript
class_name Tiles

## A tile set out of one picture. solid: cells of the picture that stop everything; ledges: those that stop only from above.
static func from_picture(picture: Texture2D, cell: Vector2i, solid: Array[Vector2i], ledges: Array[Vector2i] = []) -> TileSet:
	var made := TileSet.new()
	made.tile_size = cell
	made.add_physics_layer()
	var source := TileSetAtlasSource.new()
	source.texture = picture
	source.texture_region_size = cell
	made.add_source(source, 0)  # first into the set: only then do its tiles know the physics layer
	var half := Vector2(cell) / 2.0  # the middle of a tile is its zero
	for y in picture.get_height() / cell.y:
		for x in picture.get_width() / cell.x:
			var at := Vector2i(x, y)
			source.create_tile(at)
			if at in solid or at in ledges:
				var data := source.get_tile_data(at, 0)
				data.add_collision_polygon(0)
				data.set_collision_polygon_points(0, 0, [-half, Vector2(half.x, -half.y), half, Vector2(-half.x, half.y)])
				data.set_collision_polygon_one_way(0, 0, at in ledges)
	return made
```

Maps as text (`"##..=.."`, one letter for each cell) are easy to read, to change and to check for a way through.

- **One picture for many** (atlas) with 2 pixels between, same size of pixel everywhere, `texture_filter` by node where needed. Large pictures are imported with mipmaps when they are shown small, otherwise they glitter.
- **Depth without 3D**: three or four layers, the farther the paler, bluer and slower. A dark layer in front, out of focus, frames the picture. Shadows as a flat dark ellipse under everything that stands or flies tell where it is.
- **Hand-drawn lines by code**: `Line2D` with `width_curve`, `joint_mode` and `end_cap_mode` round; trails by adding a point each frame and taking the oldest away.
- **Hidden things**: a mask with `CanvasGroup` or `clip_children`; fog of war as a small picture with one pixel for each cell, drawn large with a soft filter.
- **Normal maps in 2D** (`CanvasTexture`) give drawn pictures light from a side; one is enough for a whole scene to come alive.
- **Worlds larger than a screen**: `TileMapLayer` draws only what is seen; things are switched off outside (`VisibleOnScreenEnabler2D`); the map is built in pieces of 32 x 32 cells around the player, two or three pieces a frame.

## 18. Looks in 3D

One unit is a metre, +Y is up, and **forward is -Z** for cameras and `look_at()`. A model made in Blender that looks along -Y there looks along **+Z** here: turn it with `atan2(way.x, way.z)`, or use `look_at(goal, Vector3.UP, true)`.

**lib/build.gd** makes surfaces, crowds of the same mesh, soft round lights, and a first light for the whole.
```gdscript
class_name Build

## A surface whose height comes from a function of x and z: ground, water, roads. create_trimesh_shape() gives its collision.
static func surface(size: Vector2, cells: Vector2i, height: Callable) -> ArrayMesh:
	var tool := SurfaceTool.new()
	tool.begin(Mesh.PRIMITIVE_TRIANGLES)
	for z in cells.y + 1:
		for x in cells.x + 1:
			var share := Vector2(x, z) / Vector2(cells)
			var at := (share - Vector2(0.5, 0.5)) * size
			tool.set_uv(share)
			tool.add_vertex(Vector3(at.x, height.call(at.x, at.y), at.y))
	for z in cells.y:
		for x in cells.x:
			var i := z * (cells.x + 1) + x
			for corner in [i, i + 1, i + cells.x + 1, i + 1, i + cells.x + 2, i + cells.x + 1]:  # clockwise is the front
				tool.add_index(corner)
	tool.generate_normals()
	tool.generate_tangents()
	return tool.commit()

## Thousands of the same mesh in one draw call.
static func many(mesh: Mesh, places: Array[Transform3D]) -> MultiMeshInstance3D:
	var node := MultiMeshInstance3D.new()
	node.multimesh = MultiMesh.new()
	node.multimesh.transform_format = MultiMesh.TRANSFORM_3D  # before the count
	node.multimesh.mesh = mesh
	node.multimesh.instance_count = places.size()
	for i in places.size():
		node.multimesh.set_instance_transform(i, places[i])
	return node

## A soft round light that always faces the camera: round lamps, pickups, sparks, magic. Looks like glow with every renderer.
static func halo(color: Color, size := 1.5) -> MeshInstance3D:
	var picture := GradientTexture2D.new()
	picture.gradient = Gradient.new()
	picture.gradient.colors = PackedColorArray([color, Color(color, 0.25), Color(color, 0.0)])
	picture.gradient.offsets = PackedFloat32Array([0.0, 0.35, 1.0])
	picture.fill = GradientTexture2D.FILL_RADIAL
	picture.fill_from = Vector2(0.5, 0.5)
	picture.fill_to = Vector2(1.0, 0.5)
	var light := StandardMaterial3D.new()
	light.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	light.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	light.blend_mode = BaseMaterial3D.BLEND_MODE_ADD
	light.billboard_mode = BaseMaterial3D.BILLBOARD_PARTICLES  # a setting of the material, not of the node
	light.albedo_texture = picture
	var node := MeshInstance3D.new()
	node.mesh = QuadMesh.new()
	node.mesh.size = Vector2(size, size)
	node.mesh.material = light
	node.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	return node

## Sun, sky, tone and haze: something to start from. Then change the colours and the angle until the mood is right.
static func light(under: Node3D, sun_color := Color("fff0d8"), sky := Color("4a86c5"), horizon := Color("c9dbe6")) -> void:
	var sun := DirectionalLight3D.new()
	sun.rotation_degrees = Vector3(-48, -40, 0)
	sun.light_color = sun_color
	sun.light_energy = 0.9
	sun.shadow_enabled = true
	sun.directional_shadow_max_distance = 60.0  # the shorter, the sharper
	under.add_child(sun)
	var above := ProceduralSkyMaterial.new()
	above.sky_top_color = sky
	above.sky_horizon_color = horizon
	above.ground_horizon_color = horizon
	var air := Environment.new()
	air.background_mode = Environment.BG_SKY
	air.sky = Sky.new()
	air.sky.sky_material = above
	air.ambient_light_source = Environment.AMBIENT_SOURCE_SKY
	air.ambient_light_energy = 0.35
	air.tonemap_mode = Environment.TONE_MAPPER_AGX
	air.fog_enabled = true
	air.fog_light_color = horizon
	air.fog_density = 0.008
	var world := WorldEnvironment.new()
	world.environment = air
	under.add_child(world)
```

- **The ground is calmer than what moves on it.** Two close tones for the floor, strong ones for the player, what hurts and what is wanted. Look at a picture with half-shut eyes: these three must be found first.
- **Light makes more of the look than models do**: one main light with shadows, a cooler sky that fills them, a tone curve, a little haze in the colour of the horizon. Burnt-out faces mean too much of it: sun and sky together should be about 1.2. Night is blue, not black, with warm lamps where one should go. Rooms need a lamp for each window and `ReflectionProbe` or baked light (`LightmapGI`); `glow_enabled` works with every renderer, also with `gl_compatibility`; `forward_plus` adds `ssao_enabled` and `sdfgi_enabled`. What is to shine keeps its colour with an emission of 1 to 1.5; above that it turns white, and the colour belongs into the glow or a `Build.halo()` round it, placed high enough that the floor does not cut it.
- **Materials**: `StandardMaterial3D` with `albedo_color`, `roughness`, and `metallic` 0 or 1. Painted vertex colours show with `vertex_color_use_as_albedo`. Foliage: `TRANSPARENCY_ALPHA_SCISSOR` rather than real transparency, which is slow and sorts badly.
- **Shadows** flicker or float: `shadow_bias` and `shadow_normal_bias` in small steps, a shorter `directional_shadow_max_distance`.
- **Models**: export `.glb`, put it into the project, run `--import`, and use it like a scene. Look inside first: `print_tree_pretty()` on the instance, `get_animation_list()` on its player. An empty becomes a `Node3D`: good for hands, muzzles and places to start. Endings of names made in Blender work at import:

| Name in Blender | In Godot |
|---|---|
| `wall-col` | the mesh, and a body with its exact shape (for what stands still) |
| `rock-convcol` | the mesh, and a body with a simple shape around it |
| `ramp-colonly`, `hull-convcolonly` | only the body, nothing to see |
| `ghost-noimp` | left out |
| `floor-navmesh` | a region with a navigation mesh |
| clip `run-loop` | goes round; without it `animation.loop_mode = Animation.LOOP_LINEAR` |

**Changing every model while it is imported** saves handwork. Name the script in the model's `.import` file, `import_script/path="res://tools/after_import.gd"`, or in the import settings, and import again:

**tools/after_import.gd**
```gdscript
@tool
extends EditorScenePostImport
## Changes every model of a folder in the same way while it is imported.

func _post_import(scene: Node) -> Object:
	for mesh: MeshInstance3D in scene.find_children("*", "MeshInstance3D"):
		mesh.visibility_range_end = 120.0
		for i in mesh.mesh.get_surface_count():
			var material := mesh.mesh.surface_get_material(i)
			if material is StandardMaterial3D and material.resource_name.begins_with("leaf"):
				material.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA_SCISSOR
				material.cull_mode = BaseMaterial3D.CULL_DISABLED
	return scene
```

| Time and place | Sun | Sky and air |
|---|---|---|
| noon | steep, `fff4e0`, 1.0 | blue, little haze |
| evening | 8 to 15 degrees, `ffb070`, 0.9 | orange at the horizon, violet above, haze in the colour of the sun |
| grey day | weak 0.2, soft shadow | light grey from everywhere, 0.8 |
| night | from behind, `9db8ff`, 0.15 | dark blue 0.15, warm lamps with a range of 4 to 8 m |
| inside | through windows as `SpotLight3D` | sky off in rooms, lamps, a probe for each room |
| under water, fog | from above, weak | thick fog in one colour, 10 to 20 m of sight |

- **Lights that stand still** can be baked with `LightmapGI`: a second UV layer (import option), `gi_mode` static on what stays. It needs the editor and a graphics card, so prepare it and tell the user. On weak machines it gives the best picture for the least cost.
- **Dirt, cracks, signs, blood**: `Decal`, a box that prints its picture on what is inside (not in `gl_compatibility`).
- **Far away**: models get their own simpler versions at import; `visibility_range_begin` and `_end` exchange them for boxes or flat pictures; fog hides the end of the world. Large worlds are cut into squares of 64 to 128 m, loaded with `ResourceLoader.load_threaded_request` and put in one at a time. Beyond some 5 km from the middle numbers become coarse: move the world back to the middle.
- **Walls and floors from a set**: `GridMap` with a `MeshLibrary`, or instances placed by code from a map. Blockouts: `CSGBox3D` and its relatives, which are slow and are replaced by meshes later.
- **Grass and leaves**: `Build.many` in squares of 10 to 20 m, each its own node, so that what is behind the camera is left out.
- **Particles in 3D** are flat pictures: soft round ones, few and large for smoke, many and small for sparks. `draw_passes` with a `QuadMesh` whose material has `billboard_mode = BILLBOARD_PARTICLES`.

## 19. Shaders

**shaders/sprite.gdshader** for 2D has an outline, a white flash and dissolving. `instance uniform` values belong to one sprite alone: `sprite.set_instance_shader_parameter("flash", 1.0)`. The picture needs an empty edge as wide as the line.
```glsl
shader_type canvas_item;

instance uniform float flash : hint_range(0.0, 1.0) = 0.0;
instance uniform float gone : hint_range(0.0, 1.0) = 0.0;
uniform vec4 line : source_color = vec4(0.08, 0.06, 0.1, 1.0);
uniform float width : hint_range(0.0, 8.0) = 2.0;

float hash(vec2 p) { return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453); }

void fragment() {
	vec4 own = texture(TEXTURE, UV);
	float near = 0.0;
	for (int i = 0; i < 8; i++) {
		float a = float(i) * TAU / 8.0;
		near = max(near, texture(TEXTURE, UV + vec2(cos(a), sin(a)) * width * TEXTURE_PIXEL_SIZE).a);
	}
	COLOR = mix(vec4(line.rgb, near * line.a), vec4(own.rgb, 1.0), own.a);
	COLOR.rgb = mix(COLOR.rgb, vec3(1.0), flash);
	COLOR.a *= step(gone, hash(floor(UV / TEXTURE_PIXEL_SIZE / 3.0)) * 0.999 + 0.001);
}
```

**shaders/surface.gdshader** for 3D has patches by the place in the world, a bright rim and swaying, all without a texture.
```glsl
shader_type spatial;

uniform vec3 low : source_color = vec3(0.25, 0.28, 0.32);
uniform vec3 high : source_color = vec3(0.38, 0.41, 0.42);
uniform float patches = 0.6;  // per metre
uniform float rim : hint_range(0.0, 1.0) = 0.2;
uniform float sway = 0.0;  // metres at the height of one metre
varying vec3 world;

vec2 hash(vec2 p) {
	p = vec2(dot(p, vec2(127.1, 311.7)), dot(p, vec2(269.5, 183.3)));
	return fract(sin(p) * 43758.5453) * 2.0 - 1.0;
}

float noise(vec2 p) {  // slopes at the corners, not values: no squares to be seen
	vec2 i = floor(p), f = fract(p);
	vec2 u = f * f * (3.0 - 2.0 * f);
	return 0.5 + 0.7 * mix(mix(dot(hash(i), f), dot(hash(i + vec2(1, 0)), f - vec2(1, 0)), u.x),
		mix(dot(hash(i + vec2(0, 1)), f - vec2(0, 1)), dot(hash(i + vec2(1, 1)), f - vec2(1, 1)), u.x), u.y);
}

void vertex() {
	world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	VERTEX.x += sin(TIME * 1.7 + world.x + world.z) * sway * VERTEX.y * VERTEX.y;  // the foot stays
}

void fragment() {
	vec2 at = world.xz * patches + world.y * 0.7;
	mat2 turn = mat2(vec2(1.6, 1.2), vec2(-1.2, 1.6));  // twice as fine and turned, so that no layer repeats another
	float n = noise(at) * 0.5 + noise(turn * at) * 0.3 + noise(turn * turn * at) * 0.2;
	ALBEDO = mix(low, high, smoothstep(0.3, 0.7, n));
	ROUGHNESS = 0.9;
	EMISSION = high * rim * pow(1.0 - clamp(dot(NORMAL, VIEW), 0.0, 1.0), 4.0);
}
```

**shaders/toon.gdshader** has light in steps, with a shaded side that is a colour and not black; **shaders/line.gdshader** draws an outline of the same width near and far. Set it as `next_pass` of the first.
```glsl
shader_type spatial;
render_mode ambient_light_disabled;  // the dark side is a colour of its own

uniform vec3 color : source_color = vec3(0.8, 0.45, 0.3);
uniform sampler2D picture : source_color, hint_default_white, filter_linear_mipmap;
uniform int steps : hint_range(1, 5) = 2;
uniform vec3 shade : source_color = vec3(0.45, 0.4, 0.6);  // what the dark side is multiplied by
uniform float rim : hint_range(0.0, 1.0) = 0.3;

void fragment() {
	ALBEDO = color * texture(picture, UV).rgb;
	ROUGHNESS = 1.0;
	SPECULAR = 0.0;
}

void light() {
	float lit = max(dot(NORMAL, LIGHT), 0.0) * ATTENUATION * float(steps);
	float level = (floor(lit) + smoothstep(0.45, 0.55, fract(lit))) / float(steps);  // soft only on the line itself
	float edge = smoothstep(0.6, 0.7, (1.0 - dot(NORMAL, VIEW)) * level) * rim;
	DIFFUSE_LIGHT += mix(LIGHT_IS_DIRECTIONAL ? shade : vec3(0.0), vec3(1.0), clamp(level, 0.0, 1.0)) * LIGHT_COLOR / PI + edge * LIGHT_COLOR;
}
```

**shaders/line.gdshader**
```glsl
shader_type spatial;
render_mode unshaded, cull_front, shadows_disabled;

uniform vec4 color : source_color = vec4(0.07, 0.05, 0.1, 1.0);
uniform float pixels = 3.0;

void vertex() {
	vec4 at = PROJECTION_MATRIX * (MODELVIEW_MATRIX * vec4(VERTEX, 1.0));
	vec2 way = normalize((PROJECTION_MATRIX * vec4(mat3(MODELVIEW_MATRIX) * NORMAL, 0.0)).xy + vec2(1e-5));
	at.xy += way * pixels * 2.0 / VIEWPORT_SIZE * at.w;  // the same width near and far
	POSITION = at;
}

void fragment() {
	ALBEDO = color.rgb;
}
```

Hard edges tear the line open, since each side goes its own way: give such meshes smooth normals in the colours, or round their edges.

**shaders/water.gdshader** on a `PlaneMesh` with a point every 30 to 50 cm has waves, depth, foam at the shore and what lies below.
```glsl
shader_type spatial;
render_mode cull_disabled;

uniform vec3 shallow : source_color = vec3(0.25, 0.62, 0.62);
uniform vec3 deep : source_color = vec3(0.03, 0.14, 0.25);
uniform float clear_to = 3.0;  // metres of water until nothing is seen below
uniform float foam = 0.35;  // metres of depth with foam at the shore
uniform float height = 0.12;
uniform float long = 5.0;  // metres from wave to wave
uniform sampler2D depth : hint_depth_texture, filter_nearest;
uniform sampler2D screen : hint_screen_texture, filter_linear_mipmap;
varying vec3 world;

float waves(vec2 p) {
	float k = TAU / long;
	return (sin(p.x * k + TIME * 1.3) + sin((p.x * 0.6 + p.y * 0.8) * k * 1.7 - TIME * 1.7) * 0.5 + sin((p.y - p.x * 0.3) * k * 2.9 + TIME * 2.3) * 0.25) * height;
}

void vertex() {
	world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	VERTEX.y += waves(world.xz);
}

void fragment() {
	float e = 0.1;
	vec3 up = normalize(vec3(waves(world.xz - vec2(e, 0)) - waves(world.xz + vec2(e, 0)), 2.0 * e, waves(world.xz - vec2(0, e)) - waves(world.xz + vec2(0, e))));
	NORMAL = normalize((VIEW_MATRIX * vec4(up, 0.0)).xyz);
	float d = texture(depth, SCREEN_UV).r;
#if CURRENT_RENDERER == RENDERER_COMPATIBILITY
	d = d * 2.0 - 1.0;
#endif
	vec4 ground = INV_PROJECTION_MATRIX * vec4(SCREEN_UV * 2.0 - 1.0, d, 1.0);
	float through = max(VERTEX.z - ground.z / ground.w, 0.0);
	float murk = 1.0 - exp(-through * 3.0 / clear_to);
	vec3 below = textureLod(screen, SCREEN_UV + NORMAL.xy * 0.03 * murk, 0.0).rgb;
	float shore = 1.0 - smoothstep(0.0, foam, through + waves(world.xz * 3.0));
	ALBEDO = mix(mix(shallow, deep, murk) * murk, vec3(0.95), shore);
	EMISSION = below * (1.0 - murk) * (1.0 - shore);
	ROUGHNESS = mix(0.06, 0.8, shore);
}
```

What swims asks the same sum in GDScript, with the same time: set a uniform for the time yourself and use it in both.

**shaders/screen.gdshader** changes the finished picture.
```glsl
shader_type canvas_item;
// On a ColorRect over everything, in a CanvasLayer of its own, with mouse_filter = IGNORE.

uniform sampler2D screen : hint_screen_texture, repeat_disable, filter_linear;
uniform float blocks = 0.0;  // size of a pixel; 0 is off
uniform float lens : hint_range(0.0, 0.02) = 0.0;  // colours part at the edge
uniform float dark : hint_range(0.0, 1.0) = 0.25;  // corners
uniform float color : hint_range(0.0, 2.0) = 1.0;
uniform float contrast : hint_range(0.5, 1.5) = 1.0;
uniform vec3 tint : source_color = vec3(1.0);
uniform vec2 shock = vec2(0.5);  // a ring that runs outwards: animate size from 0 to 1.5
uniform float size = 0.0;

void fragment() {
	vec2 uv = SCREEN_UV;
	if (blocks > 0.0) {
		uv = (floor(uv / SCREEN_PIXEL_SIZE / blocks) + 0.5) * blocks * SCREEN_PIXEL_SIZE;
	}
	vec2 wide = vec2(SCREEN_PIXEL_SIZE.y / SCREEN_PIXEL_SIZE.x, 1.0);
	vec2 away = (uv - shock) * wide;
	float ring = smoothstep(0.1, 0.0, abs(length(away) - size)) * step(0.001, size) * max(0.0, 1.0 - size);
	uv -= normalize(away + 1e-5) * ring * 0.04;
	vec2 middle = uv - 0.5;
	vec2 part = middle * dot(middle, middle) * lens * 4.0;
	vec3 c = vec3(texture(screen, uv + part).r, texture(screen, uv).g, texture(screen, uv - part).b);
	c = mix(vec3(dot(c, vec3(0.2126, 0.7152, 0.0722))), c, color);
	c = (c - 0.5) * contrast + 0.5;
	COLOR = vec4(c * tint * (1.0 - dark * smoothstep(0.3, 0.9, length(middle) * 1.3)), 1.0);
}
```

**Pieces to build others from**

| Wanted | Line |
|---|---|
| move a picture | `UV + vec2(TIME * 0.1, 0.0)` with `repeat_enable` on the sampler |
| waves, heat | `UV.x += sin(UV.y * 20.0 + TIME * 3.0) * 0.01` |
| round mask, ring | `smoothstep(r, r - 0.01, length(UV - 0.5))`; ring: the difference of two |
| dissolving with a glowing edge | `float n = noise(UV * 20.0); if (n < gone) discard; EMISSION = glow * smoothstep(gone + 0.05, gone, n);` |
| rim of light | `pow(1.0 - clamp(dot(NORMAL, VIEW), 0.0, 1.0), 3.0)` |
| force field where things touch | depth as in the water, `1.0 - smoothstep(0.0, 0.3, through)` |
| snow, moss on top | world normal: `(INV_VIEW_MATRIX * vec4(NORMAL, 0.0)).y`, then `smoothstep(0.5, 0.8, y)` |
| picture from three sides, without UVs | `render_mode world_vertex_coords`, three samples by `world.yz`, `world.xz`, `world.xy`, mixed by the squared normal |
| colours by brightness | `texture(ramp, vec2(grey, 0.5))` with a `GradientTexture1D` |
| exchange a colour | `mix(c, new, step(distance(c.rgb, old), 0.1))` |
| wipe between scenes | `step(progress, texture(pattern, UV).r)` |
| blades of grass bent by the player | pass its place as a uniform, push `VERTEX.xz` away by distance, times `UV.y` |

- `shader_type canvas_item` for 2D (`COLOR`, `UV`, `TEXTURE`, `SCREEN_UV`), `spatial` for 3D (`ALBEDO`, `ROUGHNESS`, `EMISSION`, `NORMAL`, `VERTEX`).
- The screen is read through `uniform sampler2D screen : hint_screen_texture, filter_linear;` and `texture(screen, SCREEN_UV)` (the old `SCREEN_TEXTURE` is gone): on a `ColorRect` in front of the scene that makes water, heat, blur and colour changes. Colours as uniforms need `: source_color`.
- `VERTEX` in `fragment()` of a 3D shader is seen from the camera. For a place in the world hand it over from `vertex()` in a `varying`, as above.
- `1` is not a float: write `1.0`. Avoid `if` over whole effects: use `step`, `smoothstep` and `mix`.
- Mistakes in a shader may show only when it is drawn: take a picture. `material.set_shader_parameter("name", value)` with a misspelt name says nothing.

## 20. Finding the way and deciding

- A `NavigationRegion2D/3D` holds the mesh, a `NavigationAgent2D/3D` under the body asks for the path, and `Motion.way(agent, goal)` gives the direction to walk in. The mesh takes the children of its region; bake again when they change (`bake_navigation_mesh()`). `agent_radius` of the mesh is a little more than the body and a multiple of `cell_size`.
- **The baked mesh floats above the floor**, often by 0.25 to 0.5 m, and the distance to the next point counts height. If that is more than `path_desired_distance`, the first point, at its own feet, is never reached, and the figure stands still for ever. Print `agent.get_next_path_position()` once, and put its height above the floor into `path_height_offset`.
- In the first frame there is no map yet: paths are empty. Wait for one `physics_frame`. On a grid `AStarGrid2D` is simpler than a mesh.
- **Seeing**: distance first, then the angle (`forward.dot(way) > 0.5`), then a ray. Ask five times a second, not sixty, and not all in the same frame: `if (Engine.get_physics_frames() + number) % 12 == 0`.
- **Deciding**: states with clear times are enough for most. With many choices give each a value from 0 to 1 and take the highest, with a little added for what is being done now, so that it does not waver.
- Make intentions visible: a sign before every blow (0.3 to 0.6 s), a look before a chase, giving up after a while. An opponent that loses in an interesting way is better than a clever one.
- Groups: each keeps a distance to its neighbours, only one or two act at a time, the others wait where they can be seen.

**lib/steer.gd** has ways of moving that can be added together.
```gdscript
class_name Steer
## Ways to move, as wishes from 0 to 1 long. Add them with weights, limit the sum, and give it to a body: for swarms, chasers, traffic.

static func toward(from: Vector2, goal: Vector2, slow := 80.0) -> Vector2:  # slows down within `slow`
	return ((goal - from) / slow).limit_length()

static func away(from: Vector2, danger: Vector2, reach := 200.0) -> Vector2:
	var way := from - danger
	return way.normalized() * clampf(1.0 - way.length() / reach, 0.0, 1.0)

static func meet(from: Vector2, goal: Vector2, its_velocity: Vector2, my_speed: float) -> Vector2:  # where it will be, not where it is
	return toward(from, goal + its_velocity * (from.distance_to(goal) / maxf(my_speed, 1.0)))

static func apart(from: Vector2, others: Array, room := 50.0) -> Vector2:
	var sum := Vector2.ZERO
	for other: Vector2 in others:
		sum += away(from, other, room) if other != from else Vector2.ZERO
	return sum.limit_length()

static func stroll(time: float, number: int) -> Vector2:  # calm wandering, different for each number
	return Vector2.from_angle(sin(time * 0.7 + number * 12.9) * 2.0 + sin(time * 0.31 + number * 4.1) * 3.0)

## Out of eight or more directions the one that leads best toward the wish and is free. blocked: func(way: Vector2) -> bool, mostly a ray.
static func around(wish: Vector2, blocked: Callable, ways := 12) -> Vector2:
	var best := Vector2.ZERO
	var most := -INF
	for i in ways:
		var way := wish.normalized().rotated(TAU * i / ways)
		var good := way.dot(wish.normalized())
		if good > most and not blocked.call(way):
			most = good
			best = way
	return best * wish.length()
```

A swarm is `Steer.toward(me, goal) + Steer.apart(me, neighbours) * 1.5 + Steer.stroll(time, number) * 0.3`, limited to 1. Hundreds toward one goal do not each need a path: `Maps.reach()` from the goal gives the steps for every cell, once for all, and each goes to the neighbour with fewer.

**Choosing by value**: `var worth := {"flee": 1.0 - health, "attack": near * health, "wait": 0.2}`, add 0.1 to what is being done now, take the greatest, and keep to it for at least half a second. Print the table while you adjust it.

- **On a grid**: `AStarGrid2D` with `region`, `cell_size`, `update()`, then `set_point_solid(cell)` and `get_point_path(from, to)`. Dearer ground with `set_point_weight_scale`. Diagonals: `DIAGONAL_MODE_ONLY_IF_NO_OBSTACLES`.
- **Jumps and ladders**: `NavigationLink2D/3D` between two places; on `link_reached` of the agent the figure does its act.
- **Not walking through each other**: `avoidance_enabled`, give the wish to `agent.velocity`, and move with what `velocity_computed` returns.
- **Memory**: where the player was last seen, until when it is believed. Go there, look round, give up, go back. Sound is an area with a radius for a moment.
- **Fair**: the first shot misses, blows come from where one looks, a slower turn than the player's. Give each kind one clear weakness.
- **Board games**: try every move on a copy of the rules and rate the position; two or three moves ahead with the worst answer assumed (minimax) beats most people in simple games. Weaken it by sometimes taking the second best.
- **Test them without pictures**: put two sides into an empty room, run 60 seconds with twenty seeds, and count who wins and who got stuck. Stuck is: has a goal, and moved less than half a metre in two seconds; then choose another place.

## 21. Chance and making things by rule

- `RandomNumberGenerator` with its own `seed` for everything that must come out the same again; the global functions for sparks and sounds. Save the seed, not the world.
- `FastNoiseLite` gives -1 to 1: one slow noise for the large form, a faster and weaker one on top. Use the same noise for height, colour and plants, and they fit together.
- Places without clumps: throw a place, and drop it when another is nearer than the distance. Draw without repeats from a shuffled bag instead of rolling each time.
- Make it in order: first what must be there and the way through, then the large, then the small. **Check every result in code** (Can the goal be reached? Is the start free?) and take the next seed when it fails. Run a hundred seeds in a test.

**lib/maps.gd** makes caves, rooms and places, and tells what can be reached.
```gdscript
class_name Maps
## Maps as dictionaries of the free cells: {Vector2i: true}. Always the same for the same dice.

## Winding caves: chance, smoothed a few times, and only the largest part that hangs together.
static func cave(size: Vector2i, dice: RandomNumberGenerator, open := 0.55, rounds := 4) -> Dictionary:
	var free := {}
	for y in range(1, size.y - 1):
		for x in range(1, size.x - 1):
			if dice.randf() < open:
				free[Vector2i(x, y)] = true
	for i in rounds:
		var next := {}
		for y in range(1, size.y - 1):
			for x in range(1, size.x - 1):
				var count := 0
				for dy in [-1, 0, 1]:
					for dx in [-1, 0, 1]:
						count += int(free.has(Vector2i(x + dx, y + dy)))
				if count >= 5:
					next[Vector2i(x, y)] = true
		free = next
	var largest := {}
	var left := free.duplicate()
	while left:
		var part := reach(free, left.keys()[0])
		for cell: Vector2i in part:
			left.erase(cell)
		if part.size() > largest.size():
			largest = part
	return largest

## Rooms joined by corridors. Gives the free cells; `rooms` is filled with the rectangles, the first and the last far from each other.
static func rooms(size: Vector2i, count: int, dice: RandomNumberGenerator, rooms: Array[Rect2i], least := 4, most := 9) -> Dictionary:
	var free := {}
	for attempt in count * 20:
		if rooms.size() == count:
			break
		var box := Rect2i(Vector2i.ZERO, Vector2i(dice.randi_range(least, most), dice.randi_range(least, most)))
		box.position = Vector2i(dice.randi_range(1, size.x - box.size.x - 2), dice.randi_range(1, size.y - box.size.y - 2))
		if not rooms.any(func(other: Rect2i) -> bool: return other.grow(1).intersects(box)):
			rooms.append(box)
	rooms.sort_custom(func(a: Rect2i, b: Rect2i) -> bool: return a.position.x + a.position.y < b.position.x + b.position.y)
	for i in rooms.size():
		for y in rooms[i].size.y:
			for x in rooms[i].size.x:
				free[rooms[i].position + Vector2i(x, y)] = true
		if i:
			var at := rooms[i - 1].get_center()
			var goal := rooms[i].get_center()
			var first := dice.randi() % 2  # along x first, or along y
			for axis: int in [first, 1 - first]:
				while at[axis] != goal[axis]:
					at[axis] += signi(goal[axis] - at[axis])
					free[at] = true
	return free

## Steps from the start to every cell that can be reached: for checking a map, and for a flow that many can follow downhill.
static func reach(free: Dictionary, start: Vector2i) -> Dictionary:
	var steps := {start: 0}
	var next: Array[Vector2i] = [start]
	while next:
		var line := next
		next = []
		for cell in line:
			for way: Vector2i in [Vector2i.UP, Vector2i.DOWN, Vector2i.LEFT, Vector2i.RIGHT]:
				if free.has(cell + way) and not steps.has(cell + way):
					steps[cell + way] = steps[cell] + 1
					next.append(cell + way)
	return steps

## Places in an area that are never nearer to each other than `apart`, without clumps and holes.
static func scatter(area: Rect2, apart: float, dice: RandomNumberGenerator) -> PackedVector2Array:
	var places: PackedVector2Array = []
	var grid := {}
	var cell := apart / sqrt(2.0)
	var missed := 0
	while missed < 400:
		var at := area.position + Vector2(dice.randf(), dice.randf()) * area.size
		var box := Vector2i((at / cell).floor())
		var clear := true
		for y in range(-2, 3):
			for x in range(-2, 3):
				if grid.has(box + Vector2i(x, y)) and at.distance_to(grid[box + Vector2i(x, y)]) < apart:
					clear = false
		missed = 0 if clear else missed + 1
		if clear:
			grid[box] = at
			places.append(at)
	return places
```

**lib/bag.gd** draws by weight.
```gdscript
class_name Bag
extends RefCounted
## Draws without long rows of bad or good luck. Weights: {"stone": 6, "gold": 1}.

var _what: Dictionary
var _left := []
var _dice: RandomNumberGenerator

func _init(what: Dictionary, dice := RandomNumberGenerator.new()) -> void:
	_what = what
	_dice = dice

## As from a bag that is filled again when it is empty: in every seven draws exactly one is gold.
func draw() -> Variant:
	if _left.is_empty():
		for one: Variant in _what:
			for i in int(_what[one]):
				_left.append(one)
		for i in range(_left.size() - 1, 0, -1):
			var j := _dice.randi_range(0, i)
			var keep: Variant = _left[i]
			_left[i] = _left[j]
			_left[j] = keep
	return _left.pop_back()

## Pure chance with weights: gold may come twice in a row, or not for a long time.
func roll() -> Variant:
	return _what.keys()[_dice.rand_weighted(PackedFloat32Array(_what.values()))]
```

From cells to a level: `for cell in free: layer.set_cell(cell, 0, FLOOR)`, walls where a neighbour of a free cell is not free, in 3D one `Build.many` for each kind. Then place by distance, which `Maps.reach()` knows: start at 0, the goal at the largest number, treasure in dead ends (cells with one free neighbour), opponents not within ten steps of the start, and a key always nearer to the start than its door. With the door closed, reach again: everything needed before it must still be in there.

- **Pieces instead of chance**: ten rooms made by hand, joined at matching doors, look better than any formula. Chance chooses and turns them.
- **Order of a run**: a curve of tension with two or three rises, and a quiet place after each. Take the pieces by their difficulty, not blindly.
- **Names and words** by chance: two or three lists of syllables or adjectives; check against what was used already.
- The world must not fall apart when the player comes back: seed for each place from the seed of the world and the place, `hash([world_seed, cell])`, and only the changes are saved.

## 22. Feedback

**autoload/juice.gd**
```gdscript
extends Node
## Small answers to what the player does.

var _shake := 0.0

func _process(delta: float) -> void:
	_shake = maxf(0.0, _shake - delta * 1.8)
	var much := _shake * _shake  # squared: small ones hardly move it
	var flat := get_viewport().get_camera_2d()
	var deep := get_viewport().get_camera_3d()
	if flat:
		flat.offset = Vector2(randf_range(-1, 1), randf_range(-1, 1)) * much * 22.0
	if deep:
		deep.h_offset = randf_range(-1, 1) * much * 0.3
		deep.v_offset = randf_range(-1, 1) * much * 0.3

func shake(strength: float) -> void:  # 0.2 light, 0.5 strong, 1 the strongest
	_shake = minf(1.0, _shake + strength)

func freeze(seconds := 0.06) -> void:  # the game holds its breath
	Engine.time_scale = 0.05
	await get_tree().create_timer(seconds, true, false, true).timeout  # the last true: real time
	Engine.time_scale = 1.0

func flash(what: Node) -> void:  # a flat thing, or a mesh in space
	if what is CanvasItem:
		what.modulate = Color(4, 4, 4)
		what.create_tween().tween_property(what, "modulate", Color.WHITE, 0.15)
		return
	var white := StandardMaterial3D.new()
	white.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	white.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	what.material_overlay = white
	what.create_tween().tween_property(white, "albedo_color:a", 0.0, 0.15)

func pop(what: Node, size := 1.25) -> void:  # for anything with a scale
	var full: Variant = what.get_meta("full", what.scale)
	what.set_meta("full", full)
	what.scale = full * size
	what.create_tween().tween_property(what, "scale", full, 0.25).set_trans(Tween.TRANS_BACK).set_ease(Tween.EASE_OUT)

func burst(under: Node, at: Variant, color: Color, many := 18) -> void:  # at is a Vector2, or a Vector3 in space
	var deep := at is Vector3
	var bits: Node = CPUParticles3D.new() if deep else CPUParticles2D.new()
	bits.one_shot = true
	bits.explosiveness = 1.0
	bits.amount = many
	bits.lifetime = 0.5
	bits.spread = 180.0
	bits.initial_velocity_min = 2.0 if deep else 120.0
	bits.initial_velocity_max = 5.0 if deep else 320.0
	bits.scale_amount_min = 0.5 if deep else 3.0
	bits.scale_amount_max = 1.2 if deep else 7.0
	bits.color = color
	bits.position = at
	if deep:
		bits.mesh = Build.halo(color, 0.3).mesh
	bits.finished.connect(bits.queue_free)
	under.add_child(bits)  # not under what is freed in this moment
	bits.emitting = true
```

Every act gets an answer to eye and ear within a tenth of a second, as strong as it is important: a small one for a step, a big one for a victory. If everything shakes, nothing counts. Use two or three means together (movement, sound, light), and give options to turn shaking and flashing off: some people get ill from them. Show what changed where the eyes are, not in a corner. After failing, let the player try again at once.

| Happening | Enough | Too much |
|---|---|---|
| a step, a click | a soft sound, two pixels | shaking, light |
| a blow that lands | flash, push, sound, 0.04 s of stillness, a few bits | each blow as strong as the last one |
| being hit | the edge of the screen, a lower sound, a moment without harm | the picture is hidden |
| a gain | it flies to its counter, the counter jumps, a rising note | the game stops for it |
| a great moment | slow for 0.3 s, the camera nearer, all else silent | more than once a minute |
| failing | a clear reason, a second of rest, again with one press | long animation, loss of much |

Work from the rule: preparation, act, echo. A sign before (anticipation), a quick act, and something that goes on a moment longer (dust, swinging, a fading note).

## 23. Numbers, difficulty, and how somebody learns it

You cannot play it for fun, but you can count. Put the numbers that matter into one resource, and let code play.

- **The heart first.** What is done every few seconds must please with plain shapes and no reward. If it does not, more content will not help. Ask what the interesting decision is: two good choices, each with a price, and enough to see to choose between them.
- **Time is the currency.** For every opponent: how long until it falls (`health / damage a second`), how long the player lives against it. 1 to 3 seconds for small ones, 5 to 15 for strong ones, 60 to 180 for a great fight. For every purchase: how many minutes of play it costs.
- **A curve, not a line**: a new thing in safety, then with pressure, then together with an old one, then a breather. Growth by a fixed share (`base * pow(1.12, level)`) feels even; adding the same amount feels ever smaller.
- **Chance**: below 20 % people feel cheated, above 80 % they feel sure. Show odds honestly, and help quietly after a row of bad luck (`Bag.draw`). Prefer chance before the decision (what is offered) to chance after it (does it hit).
- **Help without talk**: the first room can only be solved by doing the one new thing. One sentence at the place where it is needed, with the key as it is set now (`Options.key_name`), and gone as soon as it was done. Nobody reads two sentences.
- **Losing** teaches when the reason was seen. Little is lost, and the next try begins within two seconds.
- **Levels of difficulty** change time and tolerance (speed of shots, harm taken, room for mistakes) rather than the health of opponents.
- **Sources and drains**: list where each good comes from and where it goes, for each ten minutes. If nothing drains it, it is worthless after an hour.
- **Let it play itself**: a small script steers with simple rules, `Engine.time_scale` stays 1 and `--fixed-fps 60 --headless` runs minutes in seconds. Twenty seeds: how long, how far, what killed it, which choice always won. What always wins is too good; what is never taken is too weak or not understood.
- Say clearly what these numbers cannot tell: whether it is fun. Ask the user to play for five minutes, and ask them three things: where did you wait, where were you lost, what did you want to do and could not?

## 24. In a project that exists

- Look for the version in `config/features`, for autoloads, input map and layers in `project.godot`, for `addons/`, and for how scenes are changed and things are saved. Run it once before you change anything, and note the errors that are there already.
- Keep the `uid://` lines and the ids in scenes. Edit the lines you need, and do not write the whole file anew. When you move or rename a file, take its `.import` and `.uid` along and correct every `res://` path: search for the name in `*.tscn`, `*.tres`, `*.gd` and `project.godot`.
- Opening a project in a newer Godot changes its files: only on a copy or a branch, and only when asked.
- Add-ons are other people's work: do not change them, and ask before you add one.
- C# projects need the .NET build of Godot and `dotnet build`; the rules here are the same, with `PascalCase` names and `partial` classes.
- `@tool` scripts run in the editor too: guard with `Engine.is_editor_hint()`, and never free or save there what you did not make.
- **Small steps in a strange house**: one change, `check`, run, compare the picture with the one before. Use git if it is there, and commit nothing that was not asked for.
- **Where is it?** Who sends a signal: search `name.emit` and `signal="name"` in scenes. Who calls a function by text: search the name in quotes. What an animation changes: the `tracks/` lines of the scene.
- **Scenes of two people** do not merge well. Tell who works in which, and cut large scenes into smaller ones.
- **From Godot 3**: convert a copy with `godot --path copy --convert-3to4`, then go through the errors from the top; tweens, tile maps, shaders and `yield` need handwork.
- **Warnings** can be made strict in `debug/gdscript/warnings/untyped_declaration`, but not in somebody else's project without asking.

## 25. Tools inside the editor

When the user does something by hand again and again, give them a button.

**addons/helper/plugin.cfg**
```ini
[plugin]

name="Helper"
description="Small helpers for this project"
author="You"
version="1.0"
script="plugin.gd"
```

**addons/helper/plugin.gd**
```gdscript
@tool
extends EditorPlugin

const WORDS := "Centre the chosen nodes on the grid"

func _enter_tree() -> void:
	add_tool_menu_item(WORDS, _snap)

func _exit_tree() -> void:  # everything that was added goes again
	remove_tool_menu_item(WORDS)

func _snap() -> void:
	var undo := get_undo_redo()  # without it the user cannot step back
	undo.create_action(WORDS)
	for node in EditorInterface.get_selection().get_selected_nodes():
		if node is Node2D:
			undo.add_do_property(node, "position", node.position.snapped(Vector2(16, 16)))
			undo.add_undo_property(node, "position", node.position)
	undo.commit_action()
```

It is switched on in the project settings, or in `project.godot` under `[editor_plugins]` with `enabled=PackedStringArray("res://addons/helper/plugin.cfg")`. Try it with `godot --headless --editor --path . --quit-after 60` and read the errors; what it looks like only the user sees.

- A panel: `add_control_to_dock(DOCK_SLOT_LEFT_UR, control)` and `remove_control_from_docks(control)`, or at the bottom with `add_control_to_bottom_panel`. Your own fields for a class: `EditorInspectorPlugin`. Handles in the 3D view: `EditorNode3DGizmoPlugin`. Own file types: `EditorImportPlugin`.
- A script to run once: `@tool extends EditorScript` with `func _run()`, started from the script editor. From the terminal a `-s` script is simpler, and can do everything but the editor's own windows.
- **`@tool` on a scene** shows its effect while it is edited: `@export var width := 3: set(v): width = v; rebuild()`, and `rebuild()` only when `is_node_ready()`. `_get_configuration_warnings()` tells what is missing. A button in the inspector: `@export_tool_button("Build") var build := rebuild`.
- Every change goes through `get_undo_redo()`. Nodes that should be saved with the scene need `owner = get_tree().edited_scene_root`.

## 26. Playing together over a network

Decide it at the start; putting it in later means rewriting. One machine, the host, decides everything that counts; the others say what they press and show what they are told.

**autoload/net.gd** finds the players together.
```gdscript
extends Node
## Playing together. One hosts, the others join; everybody has a number, and 1 is the host.

signal joined(id: int)
signal left(id: int)
signal ended(why: String)  # for the one who is thrown back to the menu

const PORT := 8910
const VERSION := 1  # those with another version are sent away
var players := {}  # number: what each one said about itself
var me := {"name": "Player"}

func _ready() -> void:
	multiplayer.peer_connected.connect(func(id: int) -> void: _hello.rpc_id(id, VERSION, me))
	multiplayer.peer_disconnected.connect(func(id: int) -> void:
		if players.erase(id):
			left.emit(id))
	multiplayer.connection_failed.connect(leave.bind("No answer from there"))
	multiplayer.server_disconnected.connect(leave.bind("The host has gone"))

func host(port := PORT, most := 8) -> Error:
	var peer := ENetMultiplayerPeer.new()
	var error := peer.create_server(port, most - 1)
	if error == OK:
		_start(peer)
	return error

func join(address: String, port := PORT) -> Error:
	var peer := ENetMultiplayerPeer.new()
	var error := peer.create_client(address, port)
	if error == OK:
		_start(peer)
	return error

func _start(peer: MultiplayerPeer) -> void:
	multiplayer.multiplayer_peer = peer
	players = {multiplayer.get_unique_id(): me}
	joined.emit(multiplayer.get_unique_id())

func leave(why := "") -> void:
	multiplayer.multiplayer_peer = OfflineMultiplayerPeer.new()
	players.clear()
	ended.emit(why)

@rpc("any_peer", "reliable")
func _hello(version: int, about: Dictionary) -> void:
	var id := multiplayer.get_remote_sender_id()
	if version != VERSION:
		if multiplayer.is_server():
			multiplayer.multiplayer_peer.disconnect_peer(id)
		return
	players[id] = {"name": str(about.get("name", "?")).left(20)}  # never trust what comes from outside
	joined.emit(id)
```

**lib/shared.gd** shares a body that moves by itself, such as a `Walker2D` with `func act(input: Dictionary) -> void: wish = input.get("way", Vector2.ZERO)`.
```gdscript
class_name Shared
extends Node
## Under a body that all machines show. Its player sends what is pressed, the host moves it, all others glide after it.
## The body has act(input: Dictionary), which takes the presses, and moves itself as always. Its name must be the same everywhere.

@export var player := 1  # who steers it
var input := {}
var _goal: Variant
var _count := 0

func mine() -> bool:
	return player == multiplayer.get_unique_id()

func give(presses: Dictionary) -> void:  # by the one who steers, in every physics frame
	input = presses
	if not multiplayer.is_server():
		_send.rpc_id(1, presses)

@rpc("any_peer", "unreliable_ordered")
func _send(presses: Dictionary) -> void:
	if multiplayer.get_remote_sender_id() == player:  # nobody steers somebody else
		input = presses

@rpc("authority", "unreliable_ordered")
func _tell(place: Variant, speed: Variant, turn: Variant) -> void:
	_goal = place
	get_parent().velocity = speed
	if not mine():
		get_parent().rotation = turn

func _physics_process(delta: float) -> void:
	var body := get_parent()
	if multiplayer.is_server():
		body.act(input)
		_count += 1
		if _count % 3 == 0 and multiplayer.get_peers():  # twenty times a second is enough
			_tell.rpc(body.position, body.velocity, body.rotation)
		return
	if mine():
		body.act(input)  # at once, without waiting for the answer
	else:
		body.set_physics_process(false)
		body.position += body.velocity * delta
	if _goal != null:
		_goal += body.velocity * delta
		var far: float = body.position.distance_to(_goal)
		body.position = _goal if far > (200.0 if body is Node2D else 4.0) else Motion.follow(body.position, _goal, 0.1, delta)
```

- **All machines need the same node paths and names.** The host makes things, and the others get them through a `MultiplayerSpawner` with `spawn_path` and `spawn_function` (`spawner.spawn({"id": id, "at": at})`, the function builds and returns the node), or through an `@rpc` that makes them with a fixed name.
- **`@rpc("any_peer", "call_local", "reliable")`**: who may call, whether it runs here too, and how surely it arrives. `reliable` for what happens once (chat, doors, points), `unreliable_ordered` for places, twenty times a second. `name.rpc(...)` goes to all, `name.rpc_id(1, ...)` to the host.
- **Trust nobody.** In every `any_peer` function ask `multiplayer.get_remote_sender_id()`, check the type and range of each value, and ask whether this one may do that now. Never send paths of files, scripts or objects.
- **Delay** of 50 to 150 ms is normal. The own figure moves at once and is corrected softly (as in `Shared`), others are shown a little late, blows are checked by the host with some tolerance. What must be the same everywhere (chance, rules) is decided once, by the host, and sent as a result.
- `MultiplayerSynchronizer` keeps properties the same without code: enough for slow things. Interests (`set_visibility_for`) save lines and hide secrets.
- **Browsers** take `WebSocketMultiplayerPeer` or WebRTC and cannot host. Over the internet somebody needs an open port (UPNP: `UPNP.new().discover()`), a server of their own with `--headless`, or a relay such as the one of a game shop: tell the user that this costs money or an account, and let them decide.
- **Turns** need none of this: send the move, let the host check it, and send the new state to all.
- **Try it** with two processes on one machine: one script run with `-- host`, a second with `-- guest`, both headless, which print the places of all after the same moves. Then also: a guest comes late, a guest vanishes, the host vanishes, a wrong version. Say that real lines were not tried.

## 27. Fast enough

Measure first: `Performance.get_monitor(Performance.TIME_PROCESS)` and `TIME_PHYSICS_PROCESS`, and the draw calls that the shot tool prints. Some 2000 are fine on a desktop, a few hundred on a phone or in a browser. Then change the largest cost, and measure again.

**lib/pool.gd** uses nodes again; **lib/swarm.gd** moves thousands as plain numbers.
```gdscript
class_name Pool
extends RefCounted
## Things that come and go many times a second are hidden and used again. They need a function wake(), which sets everything to its start.

var _scene: PackedScene
var _under: Node
var _free: Array[Node] = []

func _init(scene: PackedScene, under: Node, ready := 32) -> void:
	_scene = scene
	_under = under
	for i in ready:
		give(_make())

func take() -> Node:
	var node: Node = _free.pop_back() if _free else _make()
	node.process_mode = Node.PROCESS_MODE_INHERIT
	node.show()
	node.wake()
	return node

func give(node: Node) -> void:  # instead of queue_free()
	node.hide()
	node.process_mode = Node.PROCESS_MODE_DISABLED  # also takes its body out of physics
	_free.append(node)

func _make() -> Node:
	var node := _scene.instantiate()
	_under.add_child(node)
	return node
```

**lib/swarm.gd**
```gdscript
class_name Swarm
extends MultiMeshInstance2D
## Thousands of simple moving things in one node: shots, sparks, insects. They are numbers, not nodes.

signal gone(index: int)

var at: PackedVector2Array = []
var speed: PackedVector2Array = []
var life: PackedFloat32Array = []
var _cells := {}
const CELL := 64.0

func _init(picture: Texture2D, size := Vector2(8, 8), most := 4096) -> void:
	texture = picture
	multimesh = MultiMesh.new()
	multimesh.transform_format = MultiMesh.TRANSFORM_2D
	multimesh.use_colors = true
	multimesh.mesh = QuadMesh.new()
	multimesh.mesh.size = size
	multimesh.instance_count = most
	multimesh.visible_instance_count = 0

func add(place: Vector2, velocity: Vector2, seconds: float, color := Color.WHITE) -> void:
	if at.size() == multimesh.instance_count:
		return
	multimesh.set_instance_color(at.size(), color)
	at.append(place)
	speed.append(velocity)
	life.append(seconds)

func remove(i: int) -> void:  # the last one takes its place, so walk through them backwards
	var last := at.size() - 1
	multimesh.set_instance_color(i, multimesh.get_instance_color(last))
	at[i] = at[last]
	speed[i] = speed[last]
	life[i] = life[last]
	at.resize(last)
	speed.resize(last)
	life.resize(last)

func _physics_process(delta: float) -> void:
	_cells.clear()
	for i in range(at.size() - 1, -1, -1):
		at[i] += speed[i] * delta
		life[i] -= delta
		if life[i] <= 0.0:
			gone.emit(i)
			remove(i)
	multimesh.visible_instance_count = at.size()
	for i in at.size():
		multimesh.set_instance_transform_2d(i, Transform2D(speed[i].angle(), at[i]))
		_cells.get_or_add(Vector2i((at[i] / CELL).floor()), []).append(i)

## The numbers of those within a circle, without asking all of them. Valid until the next physics frame or remove().
func near(place: Vector2, radius: float) -> Array[int]:
	var found: Array[int] = []
	var low := Vector2i(((place - Vector2.ONE * radius) / CELL).floor())
	var high := Vector2i(((place + Vector2.ONE * radius) / CELL).floor())
	for y in range(low.y, high.y + 1):
		for x in range(low.x, high.x + 1):
			for i: int in _cells.get(Vector2i(x, y), []):
				if i < at.size() and at[i].distance_squared_to(place) < radius * radius:
					found.append(i)
	return found
```

- Many of the same: `Build.many`. Below some fifty new things a second `instantiate()` and `queue_free()` are good enough; beyond that `Pool`; hundreds of simple ones `Swarm`, where the player asks `swarm.near(position, 12.0)`. 3000 cost about 2 ms.
- No `get_node`, `get_nodes_in_group` or `load` in `_process`: keep them in variables, `preload` what is known.
- Lights with shadows, real transparency and effects over the whole screen are dear. Small things in large worlds: `visibility_range_end`. What is out of sight sleeps with a `VisibleOnScreenEnabler2D/3D`.
- A jerk when something appears for the first time is loading or a shader being built: load early, and show each effect once behind the loading picture.

| The measure says | Try |
|---|---|
| much time in scripts | do it less often, spread over frames, typed arrays; the profiler in the editor names the function |
| much time in physics | fewer shapes, simple shapes, masks, things asleep; bodies that only look need none |
| many draw calls | one material for many, atlas, `Build.many`, join still meshes, shorter `visibility_range_end` |
| few calls, still slow | pixels: smaller `scaling_3d_scale`, fewer full-screen effects, less transparency over each other, smaller shadows |
| memory grows | nodes without a parent (`Node.print_orphan_nodes()`), arrays that are never emptied, signals that hold `RefCounted` in a ring |
| jerks now and then | loading, `instantiate` of large scenes, many things freed at once, the first use of a shader |

On phones heat makes it slow after ten minutes: aim at half of what a cold device can do, and offer 30 frames a second (`Engine.max_fps`).

## 28. Handing it over

**export_presets.cfg**
```ini
[preset.0]

name="Linux"
platform="Linux"
runnable=true
export_filter="all_resources"
include_filter=""
exclude_filter="tests/*, tools/*, shots/*"
export_path="build/game.x86_64"

[preset.0.options]

binary_format/embed_pck=true
binary_format/architecture="x86_64"
```

`mkdir -p build && godot --headless --path . --export-release Linux`. For others add `[preset.1]` with `platform="Web"` and a path such as `build/web/index.html`, or `platform="Windows Desktop"` and `build/game.exe`. It needs the export templates of exactly this version (editor: Editor, Manage Export Templates); fetching them is a large download: ask first. Each preset needs `include_filter` and `exclude_filter`, even empty. Files that Godot does not know (`.json`, `.txt`) are left out unless `include_filter` names them. Start the finished program once with `--quit-after 120` and look at its output: paths with wrong letters and files left out show only here. A web build must come from a server (`python3 -m http.server -d build/web`) and runs with `gl_compatibility` only. Phones and macOS need signing, which only the user can do.

- **Name, picture, version**: `application/config/name`, `application/config/icon` (a square of 256 pixels or more), `application/config/version`, and the picture at the start under `application/boot_splash`. Show the version in the menu.
- **Smaller**: leave out what is not used with `exclude_filter`; pictures as `.webp`, music as `.ogg` at 96 to 128 kbit; for the web the compressed size counts, which most servers do by themselves. A web build begins at some 10 MB compressed.
- **Web**: needs a click before sound and before the mouse is captured; `user://` lives in the browser and can be wiped; threads only with special headers from the server, so leave thread support off; no quitting, hide the button (`OS.has_feature("web")`).
- **Phones**: `display/window/handheld/orientation`, `input_devices/pointing/emulate_touch_from_mouse` for trying it at the desk, pausing on `NOTIFICATION_APPLICATION_PAUSED`, and the back key as `NOTIFICATION_WM_GO_BACK_REQUEST`. Save when the program goes to the background: it may never come back.
- **For each platform a difference in code** with `OS.has_feature("mobile")`, and settings with an ending: `rendering/renderer/rendering_method.mobile`.
- **Licences**: Godot itself (`Engine.get_license_text()`) and every font, sound and picture belong in a credits page. Ask where files came from that you did not make.
- **What the user gets**: the folder with the program, how to start it, which systems were tried and which only built, size, and the version of Godot.

## 29. When something is wrong

| What you see | Look here |
|---|---|
| Grey or black picture | `--headless` was on; no `Camera3D`; the scene had an error; import was not finished |
| 3D is black | no light and no `WorldEnvironment`; faces turned inside out |
| Falls through the floor | mask and layer; no shape; a shape that is too thin: make it a metre thick |
| Shakes or hangs on edges | a box for a shape; the body is scaled; moved in `_process` |
| A key does nothing | the control has another name; an interface element took it; the game is paused |
| A click does nothing | a full-screen control lies above: `mouse_filter` |
| "null instance" at `$Name` | wrong path, or used before `_ready`; the name in the scene is not the same |
| Changes in a scene file are gone | the editor had it open and saved over it |
| Everything hangs without a word | a loop without `await`; a `-s` script that met an error |
| One changes and all change | a shared resource: `duplicate()` |
| Only the finished game fails | big and small letters in paths; files not exported; writing to `res://` |
| Right at 60 frames, wrong at 144 | something without `delta`, or `lerp` with a fixed share |
| `Invalid call. Nonexistent function 'x' in base 'Nil'` | the thing before the dot is empty: print it one line above |
| `Parse Error: Could not resolve class` | two scripts that need each other, or a fault in the other file: check that one first |
| `Can't change this state while flushing queries` | `set_deferred`, `call_deferred` in a signal of physics |
| A signal comes twice | connected in the scene and in code, or the node was added twice |
| A signal never comes | connected after it was sent; `monitoring` is off; the other object is freed |
| It trembles while it follows | body in `_physics_process`, camera in `_process`, without interpolation |
| The jump is different each time | moved in `_process`, or the press is asked in `_physics_process` with `just_pressed` of an event that came between: use `Grace` |
| Turns the wrong way round | `lerp` instead of `lerp_angle`; the model looks along +Z |
| Everything is too bright or washed out | two lights too many, `glow`, `tonemap_mode`, colours without `source_color` |
| Transparent things in the wrong order | sorted by their middle: `render_priority`, `sorting_offset`, or scissor |
| Pixels shiver | fractions in the camera place, filter on, odd window size |
| A tween does nothing | its node is not in the tree, the property has another name, a second tween pulls back |
| The scene is changed and it crashes | an `await` came back to a freed node; a callable of the old scene in an autoload |
| Texts are missing letters | the font lacks the signs: fallbacks |
| Only the first gamepad works | `device` of the events: -1 is all |
| The test passes and the game fails | the test sets something that the scene does not: start the real scene in the test |

Read the **first** `ERROR` and its line, and change one thing. Do not guess twice: print the values. If you are not quite sure of a name, ask Godot itself with `tools/ask.gd`. Or: `ClassDB.class_has_method("TileMapLayer", "set_cell")`, `ClassDB.class_get_property_list("Camera2D")`, or `godot --headless --doctool docs/` for everything as text.

**Finding it systematically.** Make it happen every time, with the fewest steps: a scene of its own, a fixed seed, `monkey` with the seed that found it. Halve: switch off one half of the things, and see on which side the fault is. Compare what you believe with what is: print at the place where the value is made, not where it is used. Then write the test that fails, and mend it until it passes. If you changed three things and it works, take two of them back.

## 30. Tests worth having

**tests/states.gd** shows the form: a class with `func test_...(t)`.
```gdscript
extends RefCounted

func test_states_change_once(t) -> void:
	var log: Array[String] = []
	var states := States.new()
	states.add(&"wait", func(_delta: float) -> Variant: return &"work" if states.time > 0.5 else null)
	states.add(&"work", func(_delta: float) -> Variant: return null, func() -> void: log.append("enter"), func() -> void: log.append("leave"))
	states.go(&"wait")
	for i in 60:
		states.run(1.0 / 60.0)
	t.ok(states.now == &"work", "goes on by itself after half a second")
	t.near(states.time, 0.48, 0.05, "time in the new state")
	states.go(&"wait")
	t.ok(log == ["enter", "leave"], "enters and leaves once")
```

With scenes: `t.add("res://x.tscn")`, `await t.frames(30)`, `await t.hold("right", 60)`, `await t.until(func() -> bool: return body.is_on_floor())`, `t.near(got, want, by, "what")`. Test what numbers promise, what must never happen (falling out of the world, ending twice, going on after the end), saving and loading, and each fault once it is corrected. Chance needs `seed(1)`. Time that is waited for needs a limit.

| Worth a test | How |
|---|---|
| a jump reaches the next step | greatest height over 60 frames against the number promised |
| every level can be finished | `Maps.reach()` from start to goal; for puzzles a search over the rules |
| nobody falls out of the world | 30 s of `monkey`, then `position` within the level |
| saving | `collect()`, change, `spread()`, compare; a broken file; a file of the version before |
| menus with keys alone | `ui_down`, `ui_accept`, and what has focus (`get_viewport().gui_get_focus_owner()`) |
| balance | twenty seeds of a script that plays, within limits |
| all data is complete | every resource of a folder: picture there, number above zero, name known |
| all texts exist | each key used in code and scenes is in the table |
| the end happens once | two deaths in the same frame |

Tests run headless in seconds; keep them so, and run all after every change.

## 31. Before you say it is done

1. `setup`, `--import`, `check` and `test` all pass, and their last lines are in front of you.
2. You looked at pictures of the start, the middle, the end and each menu, at two window sizes.
3. It can be begun, paused, lost or finished, begun again and quit, with keys and with a gamepad.
4. Nothing prints an error in 300 frames.
5. Someone who knows nothing sees within ten seconds what to do.
6. `monkey` with five seeds finds nothing, `bench` shows nothing that grows.
7. No left-over `print`, no unused files; the finished program was started once.
8. You say how to start it (`godot --path .`), which numbers to turn for the feel, and what was not tried.

# Blender asset creation

How to work with Blender so that what comes out holds up in a game, a render or a print, whatever it is you are asked to make. You write Python that Blender runs, and look at pictures of what came out. This text gives ways of working, tools and facts, not designs: what the thing looks like comes from the user, from references and from you. Every program here was run in Blender 5.3; it is written for 4.2 and newer.

## 1. Rules that decide the result

1. **Look at it.** After every stage render the contact sheet (section 5), open the picture with your tool for viewing images, and say what is wrong with it. Never call an asset done, good or fixed without having looked at its newest picture.
2. **Scripts, not single commands.** One file per asset, such as `build_<name>.py`, that builds it from nothing and can be run again. To change something, change the script and run it.
3. **Shape before detail, detail before colour.** A wrong proportion is never saved by a texture.
4. **Real metres.** 1 unit is 1 metre, Z is up, the front looks along -Y, and the thing stands on z = 0 in the middle. Put a person beside it to judge the scale.
5. **No primitive stays as it came.** A cube, a cylinder and a sphere stuck together look like a cube, a cylinder and a sphere. Taper, bend, bevel, cut, and vary them until each part says what it is.
6. **Every hard edge gets a bevel.** Nothing real has a perfectly sharp edge, and the thin line of light on a bevel is most of what makes an object look solid. Two or three segments, 1 to 3 % of the size of the part.
7. **Parts go into one another.** Let a part sink a few millimetres to centimetres into the one that carries it. Parts that only touch show gaps, and two faces in the same plane flicker.
8. **Data, not operators.** Prefer `bpy.data`, `bmesh` and modifiers. `bpy.ops` depends on what is selected and active and is the source of most errors. Where only an operator will do, set selection and active object right before it.
9. **Colours come as hex through `rgb()`.** Blender's numbers are linear. Typing sRGB numbers in gives pale, milky colours.
10. **Measure before you hand over**, with `check()`, `fit()`, `export()` and `same()` from sections 16 and 17. A number you did not measure is a guess: say so.
11. **The user's scene is the user's.** Build in a collection of your own. Delete, rename or overwrite nothing you did not make, and keep other versions of a `.blend` that is there.

## 2. From the wish to a plan

Write the plan in a few lines before the first script, and show it when the user may want a say. Ask only what it is for, and about the style when nothing hints at it. Choose the rest, say what you chose, and go on.

- **Use**: game (which engine, seen from how far), still picture, film, print.
- **Size**: width, depth, height in metres, from the table or from what you know of the real thing.
- **Silhouette**: name the two or three features that make it *this* thing even as a black outline, and exaggerate them a little.
- **Parts**: list every part with its size as a share of the whole, what it is made of, and what it is attached to.
- **Words of the wish**: for every word about the look (worn, cosy, heavy, hand-made, alien, clean) write down what one will SEE of it and the tool that makes it. Worn: rubbed edges, grime in corners and near the floor, uneven colour: `age()`. Hand-made: no two parts quite alike, slightly turned and bowed: `random` in lengths and angles of 1 to 4 %. Heavy: thick parts, wide foot, low middle. Cosy: round edges, warm hues, soft light. Nobody sees a word that stands only in the plan.
- **Materials**: three to five, with one that dominates (about 60 %), one that supports it (30 %) and one accent (10 %).
- **Budget**: triangles, number of materials, texture size.
- **Motion**: what turns, slides or bends, and about which point. Each moving part is its own object with its origin there, or has its own bone.

If there is a reference picture, measure it: take the height as 1 and write down the other lengths as fractions, for each part. Work from these numbers, and compare your render by the same fractions later. `match()` in section 21 does the comparing for you, with an overlay and ten widths. Several pictures of one thing rarely agree: decide which one leads. Without a picture, describe the real thing to yourself first, by what it is for, how it is made, what carries what and where hands or ground touch it; that gives most of the parts.

Sizes to judge others by, in metres: an adult is 1.75 tall with the eyes at 1.63 and shoulders 0.45 wide; a hand is 0.19 long and closes round 0.03 to 0.04; a seat is at 0.45, a table at 0.74, a door is 0.9 x 2.05, a step 0.17 high and 0.29 deep, a storey 2.8 to 3.0, a railing 1.0. A corridor is 1.2 to 1.5 wide, a worktop 0.9 high, a bed 2.0 x 0.9 or 1.6, a car 4.5 x 1.8 x 1.5, a lorry 2.55 wide and up to 4 high, a lane 3 to 3.5, a pavement 2, a brick 0.24 x 0.115 x 0.07, a bottle 0.3, a mug 0.1, a phone 0.15 x 0.07, a grown tree 10 to 25, a shrub 1 to 3, blades of grass 0.05 to 0.3. For anything else think of what it stands beside, or look it up.

| Triangles | far or many | normal | near or held |
|---|---|---|---|
| small prop | 50 to 300 | 300 to 1500 | 2000 to 8000 |
| medium, as large as a person | 200 to 600 | 800 to 3000 | 5000 to 15000 |
| large, natural | 300 to 1000 | 1500 to 6000 | 10000 to 30000 |
| figure that moves | 800 to 2500 | 5000 to 15000 | 20000 to 80000 |
| building | 500 to 2000 | 3000 to 15000 | by modules |

Phones and web take a third of this, with textures up to 1024 and one or two materials to a thing; a desktop allows 4096 and six. Each material is one more draw call for each object, and often costs more than triangles do. A print or a still picture has no such limit.

**Work in passes, and look after each.** (1) Blockout: only the big masses at the right size, in grey, with the person beside it. Go on only when the outline is right from the front and the side. (2) Shape: tapers, curves, the real joints between parts. (3) Detail: seams, fittings, cuts, gathered in a few places with calm areas between them, about 70 % calm to 30 % busy. (4) Surface: colours and roughness, wear. (5) Finish: check, origin, names, export. In each pass fix the worst fault you see, then look again; three to five rounds are normal. If a part is still wrong after two tries, build it by another method.

**From an idea to a method.** Say the idea in one sentence, then ask of each part: what would I measure on the real one, what would I tell a workman? The answer is the numbers and the technique. If you have two ideas for a form and cannot decide, build both roughly in one file, side by side in one picture, and choose by looking; three rough designs cost less than one finished wrong one. Write at the top of the script, as names, the numbers that several parts share (height of the shoulder, radius of the wrist, width of the door): then parts that must meet are made from the same number and not from two that were equal once.

**Keep the order**: what changes the number of points comes first (form, cuts, loops for bending), then UVs, then baking, then weights, then shape keys and clothes, then clips, then the file. Going back makes the later ones void, so finish each with its check and save a version.

**Which section for which wish**

| The user wants | Read |
|---|---|
| one solid thing | 4 to 7, 10, 16, 17 |
| a set of parts, a place, a landscape | 6, 11, then 10 for shared pictures |
| a figure or an animal that moves | 6, 7, 9, 12, 13, 14, 16, 17 |
| something from a scan, or a model of somebody else | 8, 9, 10, 16, 21 |
| a clip, a mechanism, a better animation | 12, 15, 17 |
| a picture or a film | 18 to 21 |
| sprites, icons, sheets for a 2D game | 21 |
| cheaper, or broken in the engine | 16, 17, 23 |
| many files, a button in Blender, order in a file | 22 |

**What proves each step**, so that nothing is only claimed: for a form the picture from four sides; for proportions `match()` or the fractions; for a closed mesh `check()`; for UVs the numbers of `uvs()`; for a baked picture the picture; for weights `stress()` and its worst pose; for a loop `seam()`; for a file `same()`. What you could not test, such as the look in an engine that is not there, goes into your last message as not tested.

## 3. Running Blender

Look for it first: `command -v blender`; on Linux also `flatpak run org.blender.Blender`, `snap run blender` or an unpacked folder; on macOS `/Applications/Blender.app/Contents/MacOS/Blender`; on Windows `C:\Program Files\Blender Foundation\Blender 5.x\blender.exe`. Ask for its version at the start with `blender --version`. If it is not there, ask; do not install it unasked.

```bash
blender --background --factory-startup --python-exit-code 1 --python build_part.py -- models
```

- `--background` has no window. `--factory-startup` leaves the user's settings out, so the script gives the same result everywhere. Without `--python-exit-code 1` Blender ends with success after an error in your script. Blender reads its arguments in order, so a `.blend` to open comes before `--python`. Your own arguments follow `--`: `sys.argv[sys.argv.index("--") + 1:]`.
- Blender does not put the folder of the script on the path. Begin with `import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))`.
- Relative paths are relative to where Blender was started, and `//` to the `.blend`. Use absolute ones.
- Read the output. An operator that fails often only prints a warning.
- To look something up, ask Blender and not your memory: `blender -b --factory-startup --python-expr "import bpy; print([p.identifier for p in bpy.types.BevelModifier.bl_rna.properties])"`. For operators: `bpy.ops.wm.stl_export.get_rna_type().properties`.
- Save a file the user can open: `bpy.ops.wm.save_as_mainfile(filepath=os.path.abspath("asset.blend"))`.

**Without a graphics card**, as in a sandbox, render with Cycles on the processor: a small picture takes a second or less. EEVEE and Workbench then draw in software, and EEVEE needs twenty seconds and more for the same picture. So use Cycles for all your checks.

**When Blender is open and you have tools for it** (names such as `execute_blender_code`, `get_objects_summary`, `get_screenshot_of_area_as_image`, `render_viewport_to_path`), you work in the user's own session:
- First read what is there. Never call `read_factory_settings`, `read_homefile` or `open_mainfile`: they throw away the user's work and the connection to you.
- Put the files of this skill into the project folder all the same and import them in the code you send. Blender keeps a module it has loaded, so after changing one: `import importlib, assetkit; importlib.reload(assetkit)`.
- The user's Blender stands still while your code runs. Keep each call short, and render big pictures in the background on a saved copy.
- After a stage, `bpy.ops.ed.undo_push(message="what was done")` lets the user step back.
- A mesh in edit mode does not show its changes in `obj.data`. Go to object mode first: `if bpy.context.object and bpy.context.object.mode != "OBJECT": bpy.ops.object.mode_set(mode="OBJECT")`.

### What changed in the Python interface

Most code in books and on the web is for 2.8 to 3.6 and fails today. Write the right column.

| Old | Now |
|---|---|
| `mesh.use_auto_smooth`, `calc_normals_split()` | gone since 4.1: `mesh.shade_smooth()` and `mesh.set_sharp_from_angle(angle=radians)` |
| Principled inputs `Specular`, `Subsurface`, `Transmission`, `Clearcoat`, `Sheen`, `Emission` | `Specular IOR Level`, `Subsurface Weight`, `Transmission Weight`, `Coat Weight`, `Sheen Weight`, `Emission Color` with `Emission Strength` (default 0) |
| `nodes["Principled BSDF"]` | the name is translated; search by `node.type == "BSDF_PRINCIPLED"` |
| `material.blend_method`, `shadow_method` | `material.surface_render_method = "DITHERED"` or `"BLENDED"` |
| `material.use_nodes = True` | needed before 5.0; from 5.0 every material has nodes and the property only warns |
| engine `BLENDER_EEVEE` | `BLENDER_EEVEE_NEXT` in 4.2 to 4.5, `BLENDER_EEVEE` again from 5.0; `use_bloom`, `use_ssr`, `use_gtao` are gone |
| `group.inputs.new(...)` | `group.interface.new_socket("Count", in_out="INPUT", socket_type="NodeSocketInt")` |
| `modifier["Socket_2"] = 8` for an input of Geometry Nodes | `getattr(modifier.properties.inputs, "Socket_2").value = 8` in 5.3; the identifier comes from the socket of `group.interface` |
| `ShaderNodeMixRGB`, `ShaderNodeTexMusgrave` | `ShaderNodeMix` with `data_type="RGBA"` (its colours are inputs 6 and 7, its result output 2); Musgrave is part of `ShaderNodeTexNoise` |
| `bpy.ops.x(context_dict)` | `with bpy.context.temp_override(active_object=o, selected_editable_objects=[...]): bpy.ops.x()` |
| `action.fcurves` | gone in 5.0: `action.layers[0].strips[0].channelbag(action.slots[0]).fcurves` |
| `export_scene.obj`, `export_mesh.stl`, `import_scene.obj` | `wm.obj_export`, `wm.stl_export`, `wm.obj_import`, `wm.stl_import`, `wm.ply_export` |
| boolean solver `FAST` | `FLOAT` from 5.0; `EXACT` works everywhere |
| sky type `NISHITA` | `MULTIPLE_SCATTERING`; from 5.3 the disc of the sky lights the scene too: `sun_disc = False` beside a sun lamp |
| `scene.node_tree` of the compositor | 5.0: `scene.compositing_node_group`; 5.3: a stack, `scene.compositor_effects.new("name").node_group = tree`, in which the input of the group is the picture so far |
| options of compositor nodes (`glare_type`) | inputs of the node: `node.inputs["Type"].default_value = "Bloom"` |
| `image_settings.file_format = "FFMPEG"` | set `image_settings.media_type = "VIDEO"` (or `"IMAGE"`, `"MULTI_LAYER_IMAGE"`) first |
| `bone.layers`, `bone.select` | `armature.collections`, `pose_bone.select` |
| strips: `frame_final_end`, `sequences` | `strip.right_handle` (the frame after the last), `sequence_editor.strips` |
| `brush.sculpt_tool` | `brush.sculpt_brush_type` |
| names of render passes `DiffCol`, `Z` | `Diffuse Color`, `Depth` |

Ask for what a build can do rather than for its number: `hasattr(scene, "compositor_effects")`. 5.3.0 has faults that 5.3.1 mended (colours of pictures read in Geometry Nodes, persistent data in Cycles, driven shape keys): of 5.3 use 5.3.1.

### How the Python interface thinks

- **An object is a place, its mesh is the form.** `o.name` and `o.data.name` are two names. Several objects may share one mesh; a change in the mesh shows in all.
- **Names are not promises.** A second `Part` becomes `Part.001`. Keep the object that a call gives you, and ask for it by name only between two scripts.
- **A name you hold can die.** After deleting, joining, undo or opening a file the old Python object is a husk. Inside a bmesh the same: after an operator fetch faces anew, or use what the operator returns (`["faces"]`, `["geom"]`), and call `bm.faces.ensure_lookup_table()` before using an index.
- **Lists change while you walk over them.** Take `list(o.modifiers)` before you remove from it.
- **Two states of everything.** `o.data` is the mesh without modifiers. What one sees is `e = o.evaluated_get(bpy.context.evaluated_depsgraph_get())`, then `e.to_mesh()` and `e.to_mesh_clear()`. To keep it: `bpy.data.meshes.new_from_object(e)`.
- **Values arrive late.** After setting a place, a parent or a constraint, `bpy.context.view_layer.update()` before you read `matrix_world`. After changing points, `mesh.update()`.
- **Edit mode has its own copy.** Use `bmesh.from_edit_mesh` and `bmesh.update_edit_mesh` there, or leave it.
- **Angles are radians**, in `rotation_euler` and in modifiers, and the order of turning is X, Y, Z. For more than one axis use matrices or quaternions: `Matrix.Rotation(a, 4, "Z")`, `v.to_track_quat("-Z", "Y")` to look somewhere. Matrices go right to left: `move @ turn @ size`.
- **A parent** moves the child at once unless `matrix_parent_inverse` is set; see section 22.
- **Hidden is not excluded**: `hide_viewport`, `hide_render`, `hide_set()` and the exclusion of a collection are four different things. An operator ignores what is hidden; a render looks only at `hide_render` and the exclusion.
- **Handlers and timers** of your own stay after the script in an open Blender. Remove them.

| Slow | Fast |
|---|---|
| `bpy.ops.mesh.primitive_cube_add` in a loop of thousands | one mesh, then `bpy.data.objects.new(name, mesh)` and a link for each |
| `for v in mesh.vertices: a.append(v.co)` | `a = np.empty(n * 3, np.float32); mesh.vertices.foreach_get("co", a)` and back with `foreach_set` |
| a modifier applied in every step | all modifiers once at the end |
| searching the nearest point by comparing all | `mathutils.kdtree.KDTree`, `mathutils.bvhtree.BVHTree.FromObject` |
| `im.pixels[i] = x` | `im.pixels.foreach_set(array)` |
| rendering 1000 x 1000 to judge a shape | 400 x 400, 16 to 24 samples, with denoising |

Print little, but print numbers: counts, sizes, lowest point, time. They tell you whether to look at the picture at all.

## 4. The kit

These files carry the work, so that a script says what the thing is made of and nothing else. **They lie ready in the folder that is named at the top of this skill: copy all `.py` files from there into the folder of your scripts with one command, and import them.** Only when no folder is named, write those you need word for word, together with the files they import. What stands in a file you need not read twice: its name, its first lines and the text here say what it does.

| File | Section | For |
|---|---|---|
| `assetkit.py`, `look.py`, `finish.py` | 4, 5, 16 | everything: building, looking, checking |
| `edit.py`, `keys.py` | 8, 9, 13 | changing meshes; even new meshes, faces |
| `form.py` | 7 | bodies with things worn on them, stuck to them, let into them |
| `surface.py` | 10 | UVs, masks, baking, textures, clear shells |
| `palette.py`, `stencil.py` | 10 | one small picture for all models; prints, signs, dents drawn by numbers |
| `patterns.py` | 10 | wood, stone, bricks, cloth, cracks, relief, without pictures |
| `age.py` | 10 | grain, rubbed edges and grime on finished models, baked into one set |
| `grow.py` | 11 | branches, rows along a path, bending and twisting, broken pieces |
| `nodes.py`, `ground.py` | 11 | strewing, node trees, land, sets |
| `rig.py`, `motion.py` | 12, 15 | bones, weights, machines, clips, tests of them, falling and cloth |
| `play.py` | 12 | clips of figures: hands and feet at places, steps, holding things |
| `dress.py` | 14 | clothes, hair, fur |
| `deliver.py` | 16, 17 | hidden faults, cost, lighter copies, testing the file |
| `stage.py`, `film.py` | 18 to 21 | camera, light, weather, drawn looks, films |
| `sheet.py` | 21 | comparing with a reference, sprites, icons |
| `batch.py` | 22 | the same job for many files |

```python
# assetkit.py: build assets from Python. Blender 4.2 and newer, with or without a window.
import bpy, bmesh, math, os, random, sys
from mathutils import Matrix, Vector as V, noise

COL = None

def start(name="Asset"):
    """An empty collection to build in. A second run replaces what the first one made, and nothing else."""
    global COL
    if bpy.app.background and not bpy.data.filepath and name not in bpy.data.collections:
        for o in list(bpy.data.objects): bpy.data.objects.remove(o)  # cube, lamp and camera of the startup file
    old = bpy.data.collections.get(name)
    if old:
        drop(*old.all_objects); bpy.data.collections.remove(old)
    COL = bpy.data.collections.new(name)
    bpy.context.scene.collection.children.link(COL); bpy.context.view_layer.update()
    return COL

def made():
    """Everything built since start()."""
    return list(COL.objects)

def drop(*objs):
    for o in objs:
        data = o.data; bpy.data.objects.remove(o)
        if data and data.users == 0: bpy.data.batch_remove([data])
    bpy.context.view_layer.update()

def put(name, bm, mat=None, smooth=35):
    """A bmesh becomes an object. Edges sharper than smooth (degrees) stay hard; None leaves it faceted."""
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    me = bpy.data.meshes.new(name); bm.to_mesh(me); bm.free()
    o = bpy.data.objects.new(name, me)
    (COL or bpy.context.scene.collection).objects.link(o)
    if mat: me.materials.append(mat)
    return o if smooth is None else shade(o, smooth)

def shade(o, smooth=35):
    o.data.shade_smooth(); o.data.set_sharp_from_angle(angle=math.radians(smooth))
    return o

def place(o, at=(0, 0, 0), rot=(0, 0, 0), scale=(1, 1, 1)):
    """Scale, turn (degrees, X then Y then Z, about the world origin) and move the mesh itself. The object stays clean."""
    turn = Matrix.Rotation(math.radians(rot[2]), 4, "Z") @ Matrix.Rotation(math.radians(rot[1]), 4, "Y") @ Matrix.Rotation(math.radians(rot[0]), 4, "X")
    o.data.transform(Matrix.Translation(at) @ turn @ Matrix.Diagonal((*scale, 1)))
    if scale[0] * scale[1] * scale[2] < 0: o.data.flip_normals()
    return o

# Shapes. They stand on z = 0 over the origin; place() takes them where they belong.

def bevelled(bm, width, seg):
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bmesh.ops.bevel(bm, geom=bm.edges[:], offset=width, segments=seg, profile=.5, affect="EDGES", clamp_overlap=True)

def box(name, size, mat=None, bevel=0.0, seg=2, taper=(1, 1), smooth=35):
    """Stands on z = 0, as all shapes do: place() says where its BOTTOM goes. taper scales the top, which turns a plain box into a designed one."""
    bm = bmesh.new(); bmesh.ops.create_cube(bm, size=1)
    for v in bm.verts:
        t = taper if v.co.z > 0 else (1, 1)
        v.co = V((v.co.x * size[0] * t[0], v.co.y * size[1] * t[1], (v.co.z + .5) * size[2]))
    if bevel: bevelled(bm, bevel, seg)
    return put(name, bm, mat, smooth)

def span(name, low, high, mat=None, bevel=0.0, seg=2, smooth=35):
    """A box from one corner to the other, where it belongs: no middle to work out."""
    low, high = V(low), V(high)
    return place(box(name, high - low, mat, bevel, seg, smooth=smooth), ((low.x + high.x) / 2, (low.y + high.y) / 2, low.z))

def bar(name, a, b, size, mat=None, bevel=0.0, seg=2, taper=(1, 1), into=0.0):
    """A straight beam from a to b, size (wide, deep): legs, struts, posts, handles. into lets both ends run on into what they meet."""
    a, b = V(a), V(b); way = (b - a).normalized(); o = box(name, (*size, (b - a).length + 2 * into), mat, bevel, seg, taper)
    o.data.transform(Matrix.Translation(a - way * into) @ way.to_track_quat("Z", "Y").to_matrix().to_4x4()); return o

def prism(name, outline, depth, mat=None, bevel=0.0, seg=2, smooth=35):
    """A silhouette of (x, z) points with a thickness along Y."""
    bm = bmesh.new()
    face = bm.faces.new([bm.verts.new((x, -depth / 2, z)) for x, z in outline])
    new = bmesh.ops.extrude_face_region(bm, geom=[face])["geom"]
    bmesh.ops.translate(bm, verts=[v for v in new if isinstance(v, bmesh.types.BMVert)], vec=(0, depth, 0))
    if bevel: bevelled(bm, bevel, seg)
    return put(name, bm, mat, smooth)

def skin(name, rings, mat=None, smooth=35, closed=False):
    """A surface through rings with the same number of points. A ring of one point is a tip."""
    bm = bmesh.new()
    rows = [[bm.verts.new(p) for p in r] for r in rings]
    for a, b in list(zip(rows, rows[1:])) + ([(rows[-1], rows[0])] if closed else []):
        n = max(len(a), len(b))
        for i in range(n):
            j = (i + 1) % n
            bm.faces.new(dict.fromkeys([a[i % len(a)], a[j % len(a)], b[j % len(b)], b[i % len(b)]]))
    for r in () if closed else (rows[0], rows[-1]):
        if len(r) > 2: bm.faces.new(r)
    return put(name, bm, mat, smooth)

def lathe(name, profile, sides=24, mat=None, smooth=35):
    """Turn (radius, height) points about Z. Radius 0 closes an end; for a hollow thing
    go up the outside and down the inside."""
    return skin(name, [[V((r * math.cos(i * math.tau / sides), r * math.sin(i * math.tau / sides), z)) for i in range(sides if r > 1e-6 else 1)] for r, z in profile], mat, smooth)

def tube(name, path, radius, sides=10, mat=None, smooth=50, flat=1.0, closed=False):
    """A round section along a path. radius is one number, or several that are
    spread evenly from start to end, 0 for a tip. flat below 1 makes straps and leaves."""
    p = [V(q) for q in path]; n = len(p)
    rad = list(radius) if hasattr(radius, "__len__") else [radius] * 2
    at = [i * (len(rad) - 1) / max(1, n - 1) for i in range(n)]
    rad = [rad[int(a)] + (rad[min(int(a) + 1, len(rad) - 1)] - rad[int(a)]) * (a - int(a)) for a in at]
    way = [((p[(i + 1) % n] if closed or i + 1 < n else p[i]) - (p[i - 1] if closed or i else p[i])).normalized() for i in range(n)]
    side = way[0].orthogonal().normalized() if abs(way[0].z) > .9 else way[0].cross(V((0, 0, 1))).normalized()
    rings = []
    for i in range(n):
        if i: side = way[i - 1].rotation_difference(way[i]) @ side  # carried along, so that it does not twist
        up = way[i].cross(side)
        rings.append([p[i] + (side * math.cos(a) + up * math.sin(a) * flat) * rad[i] for a in (k * math.tau / sides for k in range(sides if rad[i] > 1e-6 else 1))])
    return skin(name, rings, mat, smooth, closed)

def ball(name, radius, mat=None, detail=3, scale=(1, 1, 1), smooth=180):
    """Centred on the origin. detail 1 or 2 with smooth=None is a low poly rock or crown; 3 and 4 are round."""
    bm = bmesh.new(); bmesh.ops.create_icosphere(bm, subdivisions=detail, radius=radius, matrix=Matrix.Diagonal((*scale, 1)))
    return put(name, bm, mat, smooth)

def curve(points, steps=6, closed=False):
    """A smooth path through the points, for tube() and for profiles."""
    p = [V(q) for q in points]; n = len(p); out = []
    at = lambda i: p[i % n] if closed else p[max(0, min(n - 1, i))]
    for i in range(n if closed else n - 1):
        a, b, c, d = at(i - 1), at(i), at(i + 1), at(i + 2)
        out += [.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t + (3 * b - a - 3 * c + d) * t ** 3) for t in (k / steps for k in range(steps))]
    return out if closed else out + [p[-1]]

def step(low, high, x):
    """0 below low, 1 above high, a soft way between: for weights, masks, blends."""
    t = max(0.0, min(1.0, (x - low) / (high - low))); return t * t * (3 - 2 * t)

def line(keys, loop=False):
    """A smooth function through [(x, value or tuple), ...] that never swings beyond its keys: outlines, paths of time. loop: the last key is the first again."""
    xs = [k[0] for k in keys]; one = not hasattr(keys[0][1], "__len__"); ys = [(k[1],) if one else tuple(k[1]) for k in keys]; n = len(xs); m = []
    for i in range(n):
        a, b = (n - 2, 1) if loop and i in (0, n - 1) else (i - 1, i + 1)
        if n < 3 or a < 0 or b >= n: m.append((0.0,) * len(ys[0]) if loop or n < 3 else None); continue
        da, db = (xs[-1] - xs[a], xs[b] - xs[0]) if loop and i in (0, n - 1) else (xs[i] - xs[a], xs[b] - xs[i]); row = []
        for p, q, r in zip(ys[a], ys[i], ys[b]): s, t = (q - p) / da, (r - q) / db; row.append(0.0 if s * t <= 0 else math.copysign(min(3 * abs(s), 3 * abs(t), abs(s * db + t * da) / (da + db)), s))
        m.append(tuple(row))
    m = [v or (0.0,) * len(ys[0]) for v in m]
    def at(x):
        x = xs[0] + (x - xs[0]) % (xs[-1] - xs[0]) if loop and n > 1 else max(xs[0], min(xs[-1], x)); i = max(0, min(n - 2, sum(v <= x for v in xs) - 1))
        if n == 1: return keys[0][1]
        h = xs[i + 1] - xs[i]; u = (x - xs[i]) / h; c = ((1 + 2 * u) * (1 - u) ** 2, u * (1 - u) ** 2 * h, u * u * (3 - 2 * u), u * u * (u - 1) * h); v = tuple(c[0] * p + c[1] * s + c[2] * q + c[3] * t for p, s, q, t in zip(ys[i], m[i], ys[i + 1], m[i + 1]))
        return v[0] if one else v
    return at

# Changing shapes.

def mod(o, kind, **props):
    """Add a modifier: mod(o, "SOLIDIFY", thickness=.02). apply(o) makes it real."""
    m = o.modifiers.new(kind.title(), kind)
    for key, value in props.items(): setattr(m, key, value)
    return o

def apply(o):
    bpy.context.view_layer.update()
    graph = bpy.context.evaluated_depsgraph_get()
    old, name = o.data, o.data.name
    new = bpy.data.meshes.new_from_object(o.evaluated_get(graph), preserve_all_data_layers=True, depsgraph=graph)
    o.modifiers.clear(); o.data = new
    if old.users == 0: bpy.data.meshes.remove(old)
    new.name = name
    return o

def cut(o, *tools, how="DIFFERENCE"):
    """Boolean with DIFFERENCE, UNION or INTERSECT; the tools are used up. Let them stick out, never end level with a face."""
    soft = o.data.polygons[0].use_smooth
    for t in tools:
        if o.data.materials and not t.data.materials: t.data.materials.append(o.data.materials[0])  # else the cut face has none
        apply(mod(o, "BOOLEAN", object=t, operation=how, solver="EXACT")); drop(t)
    return shade(o) if soft else o  # the new edges must be hard too

def copy(o, name=None):
    c = o.copy(); c.data = o.data.copy(); c.name = name or o.name
    (COL or bpy.context.scene.collection).objects.link(c)
    return c

def ring(o, count, radius=0.0):
    """count of them around Z, moved out by radius. Gives the list, o included."""
    place(o, (radius, 0, 0))
    return [o] + [place(copy(o), rot=(0, 0, 360 * i / count)) for i in range(1, count)]

def join(name, *objs):
    """One object of many, each with its materials. Takes lists too."""
    flat = [x for o in objs for x in (o if isinstance(o, (list, tuple)) else [o])]
    here = list(bpy.data.objects); gone = [i for i, x in enumerate(flat) if x not in here]
    assert not gone, "%s: parts %s are gone: joined or cut away before" % (name, gone)
    arm = next((m.object for x in flat for m in x.modifiers if m.type == "ARMATURE"), None)
    if len(flat) > 1:
        with bpy.context.temp_override(active_object=flat[0], object=flat[0], selected_objects=flat, selected_editable_objects=flat): bpy.ops.object.join()
    o = flat[0]; o.data.transform(o.matrix_world); o.matrix_world = Matrix()
    o.name = o.data.name = name
    if arm and not any(m.type == "ARMATURE" for m in o.modifiers):  # only the first keeps its modifiers
        o.modifiers.new("Armature", "ARMATURE").object = arm; o.parent = arm; o.matrix_parent_inverse = arm.matrix_world.inverted()
    return o

def fuse(name, *objs, voxel=.03, smooth=4, faces=None):
    """Melt overlapping parts into one skin. voxel is the finest detail that stays,
    faces how many triangles to keep. Materials are lost: colour it with paint()."""
    o = apply(mod(mod(join(name, *objs), "REMESH", mode="VOXEL", voxel_size=voxel, use_smooth_shade=True), "SMOOTH", factor=.5, iterations=smooth))
    if faces: apply(mod(o, "DECIMATE", ratio=min(1, faces / sum(len(p.vertices) - 2 for p in o.data.polygons))))
    return shade(o, 180)

def roughen(o, amount, size=1.0, seed=0):
    """Push the points along their normals by smooth noise whose bumps are about size metres wide."""
    ways = [v.normal.copy() for v in o.data.vertices]
    for v, n in zip(o.data.vertices, ways): v.co += n * noise.fractal(v.co / size + V((seed * 17.3, seed * 5.1, seed * 9.7)), 1.0, 2.0, 3) * amount
    return o

def pivot(o, point):
    """Put the origin where the thing turns or stands. The mesh stays in its place."""
    o.data.transform(Matrix.Translation(-V(point))); o.location = point
    return o

# Colour.

def rgb(hexa):
    """'C8642B' as Blender wants it: linear, with alpha."""
    c = [int(hexa.lstrip("#")[i:i + 2], 16) / 255 for i in (0, 2, 4)]
    return (*[x / 12.92 if x <= .04045 else ((x + .055) / 1.055) ** 2.4 for x in c], 1.0)

def blend(a, b, t):
    """Between two hex colours, t from 0 to 1."""
    return tuple(x + (y - x) * max(0, min(1, t)) for x, y in zip(rgb(a), rgb(b)))

def mat(name, color="808080", rough=.6, metal=0.0, glow=0.0, alpha=1.0, attribute=None):
    """A Principled material, made once and changed when called again. attribute: a colour attribute instead of color."""
    m = bpy.data.materials.get(name) or bpy.data.materials.new(name)
    if not m.node_tree: m.use_nodes = True
    b = next(n for n in m.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    b.inputs["Base Color"].default_value = m.diffuse_color = rgb(color)
    b.inputs["Roughness"].default_value, b.inputs["Metallic"].default_value = rough, metal
    b.inputs["Emission Color"].default_value, b.inputs["Emission Strength"].default_value = rgb(color), glow
    b.inputs["Alpha"].default_value = alpha
    m.surface_render_method = "BLENDED" if alpha < 1 else "DITHERED"
    if attribute:
        n = m.node_tree.nodes.new("ShaderNodeVertexColor"); n.layer_name = attribute
        m.node_tree.links.new(n.outputs["Color"], b.inputs["Base Color"])
    return m

def paint(o, color_of, rough=.8):
    """Colour every point with color_of(position, normal), a hex or the result of blend(). Needs no UVs and no texture."""
    me = o.data
    layer = me.color_attributes.get("Color") or me.color_attributes.new("Color", "FLOAT_COLOR", "POINT")
    for v in me.vertices:
        c = color_of(v.co, v.normal)
        layer.data[v.index].color = rgb(c) if isinstance(c, str) else (*c[:3], 1)
    me.color_attributes.active_color = layer
    me.materials.clear(); me.materials.append(mat(o.name + "_paint", rough=rough, attribute="Color"))
    return o
```

**Where shapes stand: every shape stands ON z = 0 and is not centred in height; `place()` says where its bottom goes.** Better than working out middles: `span("lid", (-.3, -.2, .36), (.3, .2, .44))` is a box from corner to corner, and `bar("leg", foot, top, (.04, .04), into=.01)` a beam from point to point. Write the heights that several parts share as names (`SEAT = .44`) and build from them, so that parts meet because they use the same number.

**Do not check in your head whether parts touch.** Run the script as soon as the first rough version stands, and let `fit()` say what floats and the picture say what is wrong: that takes seconds, and reckoning through every part takes longer and misses more.

What to reach for: flat-sided things are `box`, `span` and `prism`; straight legs and struts are `bar`; anything round about an axis is `lathe`; anything long is `tube`; bodies with a changing section are `skin`; soft living things are balls and tubes melted with `fuse`; holes and sockets are `cut`; repetition is `ring` or a loop with `copy`. Keep the parts as a list and `join` them last. Section 7 says more.

Other edits go through `bmesh`: `bm = bmesh.new(); bm.from_mesh(o.data)`, then `bmesh.ops.inset_individual`, `extrude_discrete_faces`, `bisect_plane`, `bridge_loops`, `subdivide_edges`, then `bm.to_mesh(o.data); bm.free(); o.data.update()`. Pick faces by place and direction, `[f for f in bm.faces if f.normal.z > .9]`, never by number: numbers change with every edit.

**Moves that come up in everything.** Each is a technique; sizes and places are yours.

```python
from assetkit import *
from edit import panel, weigh
from grow import bow, finer
hard, soft = mat("hard", "8E9399", .4, 1.0), mat("soft", "7A3B34", .85); start("moves")
body = box("body", (.6, .3, .4), hard, .01, 3)
# Slots, ribs, vents, windows: one cutter many times, all in one cut.
cut(body, *[place(box("slot", (.3, .1, .012)), (0, -.15, -.06 + .03 * i)) for i in range(5)])
# Fittings: sunk by a third, each turned by chance, gathered at corners and joints.
bolt = lathe("bolt", [(0, .006), (.007, .005), (.01, 0), (.01, -.004), (0, -.004)], 12, hard)
for x in (-.27, .27): place(copy(bolt), (x, -.15, .17), (90, 0, 0))
# A hollow thing: up the outside, over the rim, down the inside.
cup = lathe("cup", [(0, 0), (.04, 0), (.045, .005), (.05, .1), (.047, .1), (.042, .008), (0, .008)], 24, hard)
# Coils, threads, springs, cables: a tube along a formula.
coil = tube("coil", [(.05 * math.cos(a), .05 * math.sin(a), .004 * a) for a in [i * .35 for i in range(120)]], .006, 8, hard)
rope = tube("rope", [(x, 0, .1 * (x * x - 1)) for x in [i / 8 - 1 for i in range(17)]], .008, 8, soft)  # hangs between two points
# Teeth, flutes, grips: cutters in a ring round a turned body.
grip = lathe("grip", [(0, 0), (.03, 0), (.032, .003), (.032, .05), (.028, .055), (0, .055)], 32, hard)
cut(grip, *ring(tube("flute", [(0, 0, .008), (0, 0, .07)], .004, 8), 12, .034))
# Padding and upholstery: a coarse body, creased where the seam runs, then subdivided.
pad = box("pad", (.5, .5, .12), soft); finer(pad, .18); weigh(pad, lambda e: abs(e.calc_face_angle(0)) > .5, crease=.6); mod(pad, "SUBSURF", levels=2); apply(pad)
# Sheet that was bent, folded or rolled: points first, then the bend.
sheet = finer(box("sheet", (.2, .4, .004), hard), .05); place(sheet, rot=(0, 0, 0)); rail = finer(box("rail", (.03, .03, .6), hard, .004), .05); bow(rail, 60)
# A badge, a patch, a strap that follows a curved body.
dome = ball("dome", .3, soft, 4); patch = finer(box("patch", (.15, .15, .001), hard), .02); place(patch, (0, 0, .35))
mod(patch, "SHRINKWRAP", target=dome, offset=.003, wrap_method="PROJECT", use_project_z=True, use_negative_direction=True, use_positive_direction=True); mod(patch, "SOLIDIFY", thickness=.004, offset=1); apply(patch)
# Chips and dents on edges: uneven balls that only graze.
chip = roughen(ball("chip", .03, None, 3), .01, .03); cut(body, place(chip, (.3, -.15, .2)))
```

## 5. Looking at it

```python
# look.py: see an asset from several sides in one picture. Cycles on the processor, no graphics card needed.
import bpy, bmesh, math, os, tempfile
import numpy as np
from mathutils import Vector

WAYS = {"front": (0, -1, .12), "side": (1, 0, .12), "left": (-1, 0, .12), "back": (0, 1, .12), "top": (0, -.02, 1), "three": (.75, -1, .5), "low": (-.7, -1, .05), "close": (.5, -1, .35)}

def nodes_of(block, kind):
    if not block.node_tree: block.use_nodes = True
    return next(n for n in block.node_tree.nodes if n.type == kind)

def look(objs, path, views=("front", "side", "back", "three"), size=420, samples=24, clay=False, person=False):
    """clay hides the colours and shows the form. person puts a figure of 1.75 m beside it."""
    objs = [o for o in objs if o.type in {"MESH", "CURVE", "FONT"}]
    bpy.context.view_layer.update()
    sc, mine = bpy.data.scenes.new("look"), []
    sc.frame_set(bpy.context.scene.frame_current)
    for o in objs: sc.collection.objects.link(o)
    pts = [o.matrix_world @ Vector(c) for o in objs for c in o.bound_box]
    lo, hi = Vector(map(min, zip(*pts))), Vector(map(max, zip(*pts)))

    def add(name, data, at=(0, 0, 0)):
        o = bpy.data.objects.new(name, data); o.location = at; sc.collection.objects.link(o); mine.append(o); return o
    def grey(name, value):
        m = bpy.data.materials.new(name); b = nodes_of(m, "BSDF_PRINCIPLED")
        b.inputs["Base Color"].default_value, b.inputs["Roughness"].default_value = (value, value, value, 1), .8
        return m
    def solid(name, op, at, value, **how):
        bm = bmesh.new(); op(bm, **how); me = bpy.data.meshes.new(name); bm.to_mesh(me); bm.free()
        me.materials.append(grey(name, value)); add(name, me, at)

    if person:
        x, y, z = hi.x + .5, hi.y + .5, lo.z                  # beside it from the front and from the side
        solid("body", bmesh.ops.create_cone, (x, y, z + .725), .5, cap_ends=True, segments=20, radius1=.15, radius2=.23, depth=1.45)
        solid("head", bmesh.ops.create_uvsphere, (x, y, z + 1.625), .5, u_segments=20, v_segments=12, radius=.125)
        hi = Vector((x + .25, y + .25, max(hi.z, z + 1.75)))
    mid, big = (lo + hi) / 2, max((hi - lo).length, .01)
    if not clay: solid("floor", bmesh.ops.create_grid, (mid.x, mid.y, lo.z - big * .0005), .32, x_segments=1, y_segments=1, size=big * 30)
    for way, power, wide in (((-.6, -.75, .9), 3.2, 12), ((.9, -.5, .35), .9, 60), ((.3, 1, .7), 2.2, 20)):  # key, fill, rim
        lamp = add("sun", bpy.data.lights.new("sun", "SUN"))
        lamp.data.energy, lamp.data.angle, lamp.rotation_euler = power, math.radians(wide), Vector(way).to_track_quat("Z", "Y").to_euler()
    sc.world = bpy.data.worlds.new("look"); back = nodes_of(sc.world, "BACKGROUND"); back.inputs[1].default_value = .35 if clay else .7
    tree = sc.world.node_tree  # a sky that is darker above, so that metal has something to mirror
    coord, split, ramp = (tree.nodes.new("ShaderNode" + k) for k in ("TexCoord", "SeparateXYZ", "ValToRGB"))
    for a, b in ((coord.outputs["Generated"], split.inputs[0]), (split.outputs["Z"], ramp.inputs[0]), (ramp.outputs[0], back.inputs[0])): tree.links.new(a, b)
    ramp.color_ramp.elements[0].color, ramp.color_ramp.elements[1].color = (.5, .53, .58, 1), (.12, .17, .26, 1)
    cam = sc.camera = add("cam", bpy.data.cameras.new("cam"))
    cam.data.lens, cam.data.clip_start, cam.data.clip_end = 70, big / 100, big * 100
    r, cy = sc.render, sc.cycles
    r.engine, r.resolution_x, r.resolution_y, r.image_settings.file_format = "CYCLES", size, size, "PNG"
    cy.device, cy.samples, cy.use_denoising = "CPU", samples, True
    if clay: sc.view_layers[0].material_override = grey("clay", .5)

    shots, tmp = [], os.path.join(tempfile.mkdtemp(), "view.png")
    for view in views:
        way = Vector(WAYS[view]).normalized(); turn = way.to_track_quat("Z", "Y"); cam.rotation_euler = turn.to_euler()
        corners = [turn.inverted() @ (Vector((x, y, z)) - mid) for x in (lo.x, hi.x) for y in (lo.y, hi.y) for z in (lo.z, hi.z)]
        cam.location = mid + way * max(max(abs(c.x), abs(c.y)) / math.tan(cam.data.angle / 2) + c.z for c in corners) * (.55 if view == "close" else 1.12)
        r.filepath = tmp; bpy.ops.render.render(write_still=True, scene=sc.name)
        im = bpy.data.images.load(tmp); px = np.empty(size * size * 4, np.float32); im.pixels.foreach_get(px); bpy.data.images.remove(im)
        px = px.reshape(size, size, 4); px[:, :2] = .1; shots.append(px)
    wide = 2 if len(shots) in (2, 4) else min(3, len(shots))
    while len(shots) % wide: shots.append(np.zeros_like(shots[0]))
    sheet = np.concatenate([np.concatenate(shots[i:i + wide], 1) for i in range(0, len(shots), wide)][::-1], 0); sheet[..., 3] = 1
    out = bpy.data.images.new("sheet", sheet.shape[1], sheet.shape[0]); out.pixels.foreach_set(sheet.ravel())
    out.filepath_raw, out.file_format = os.path.abspath(path), "PNG"; out.save(); bpy.data.images.remove(out)
    for o in mine:
        data = o.data; bpy.data.objects.remove(o); bpy.data.batch_remove([data])
    bpy.data.worlds.remove(sc.world); bpy.data.scenes.remove(sc)
    print("LOOK", os.path.abspath(path), ", ".join(views), "left to right, top row first")
```

`look([o], "view.png")` takes a few seconds. For the blockout use `clay=True, person=True`; for details `views=("close", "three")` with `size=700`. Then view the file and go through these questions, in this order, and answer them honestly:

1. **Would somebody who was not told know what it is?** If not, the features of the outline are missing or too small. All else can wait.
2. **Proportions**: compare the fractions of your plan with the picture. Usual faults: thin parts too thin, handles too thick for a hand, everything the same size, the important part too small.
3. **Does it hold together?** Look for parts that hover, gaps at joints, feet through the floor.
4. **Does light run along the edges?** If edges look cut from paper, the bevels are missing or too narrow for this distance.
5. **Dark or wavy blotches on smooth areas** mean shading across a hard edge: lower the angle in `shade()`, or bevel the edge. Black faces are inside out.
6. **Is there a place to rest the eye and one to look at?**
7. **Do the materials differ** in how they shine, not only in their colour?
8. **The back and the top** are part of it.

Say what you see in plain words before you change something: "the upper part is as wide as the base, so nothing leads the eye". After a change render the same views again and compare.

**Look at the right thing.** Form: `clay=True`, since colour hides faults. Edges and seams: `"close"`, `size=700`, and light from the side. Undersides and insides: `"low"`, `"top"`. At use: a picture as large as the thing will be on the screen later, which is often only 60 pixels; what is not seen there needs no triangles. Against the plan: `match()`.

**A picture can lie.** Too dark or too bright is the light and not the material: compare with the grey floor. Spots in small pictures are noise: more samples before you repair anything. A soft stain that moves with the camera is a reflection, one that stays is shading. What looks flat from the front may only be lit from the front.

**Order of repair.** Write down all faults you see, then repair only the one that the eye goes to first: usually outline, then proportion, then joints, then edges, then material. Three rounds that each repair one thing get further than one that turns everything over. Keep the picture of the round before; if the new one is worse, go back.

## 6. Making forms that convince

**Three sizes of form.** Big masses first, that is the outline. Then middle forms, a tenth to a third of the whole: frames, handles, panels, muscles. Then small ones, a hundredth to a twentieth: screws, seams, chips. Keep the sizes clearly apart: thick beside thin, long beside short. Three equal parts in a row look dull; 1 : 2 : 5 looks designed.

**Build it the way it is made.** Ask how the real thing comes about: cast, sawn, folded, sewn, grown, worn down. Boards have ends and gaps and lie on a frame, sheet metal has folds and seams, living things are thick where a muscle is and thin at a joint. Details that have a job are believed, others look glued on.

**Break the perfection**, by little and with a fixed seed (`dice = random.Random(7)`): what is made by hand differs by 2 to 5 % in width and 1 to 2 degrees in angle, what grows or weathers by far more. Machine work stays exact.

**Curves.** Real outlines are seldom straight and seldom circular. Give a profile a fast part and a slow part.

**Round enough, not rounder.** Sides by size on the screen: tiny things 6, thin ones 8, medium ones 16 to 24, large ones 32. Flat areas need no points at all. Spend triangles on the outline.

**Styles**
- *Low poly*: `smooth=None`, big facets, few flat colours with clear steps of brightness, no textures. Facets must look chosen: vary their size, avoid long thin ones.
- *Stylised*: proportions pushed by 20 to 40 %, wide bevels (3 to 6 %), tapers and slight bends on everything straight, painted gradients from dark below to light above.
- *Realistic*: measured proportions, narrow bevels, several roughness values, wear where hands and ground touch, textures baked from a dense model.
Choose one and hold it in every asset of a set: the same width of bevel, the same texture density, one palette.

**Topology.** For things that do not bend only the shading and the count matter; flat faces with many corners are fine. What bends needs at least three rings of points at each joint.

**Shape says what it is like.** Round forms read as friendly and soft, square ones as heavy and safe, pointed ones as quick and dangerous. Let one of them lead in the whole thing and a second one contrast. Mass low makes it stable, mass high makes it threatening; a lean gives direction. Repeat the leading angle or curve in small parts.

**Colour.** First make it work in grey: squint at the clay picture with values instead of colours; background, body and accent need clear steps. Then hues: neighbours on the colour wheel for calm, one opposite for the accent. Lit sides lean warm and shaded ones cool, or the other way round, never both alike. Dark colours are seldom grey but tinted. Small steps between parts of one material (5 to 10 % brighter or darker, a little warmer) make it look made and not poured. For a set write the palette down once as names, and take every colour from there.

**What makes each kind of thing believable**

| Kind | Look at | Typical fault |
|---|---|---|
| furniture, woodwork | boards 18 to 30 mm thick, legs inset from the edge, joints, gaps of 2 mm round doors, grain along the length | everything one thickness; grain across |
| machines, tools | housings of few big forms, split lines where it opens, screws where it is held, cables that go somewhere | detail spread evenly; nothing that can be opened |
| vehicles | wheels first: size, distance, and the room round them; glass thin and set in; the body touches the ground nowhere | wheels too small, body too high |
| buildings | base, wall, edge of the roof; windows set in by 0.1 to 0.2; sills, gutters, a door that fits a person | flat walls without depth; storeys too low |
| rooms | skirting, frames, thickness of walls in openings, things pushed to the walls, lamps | bare corners; everything parallel |
| plants | fewer but larger leaves, in groups at the ends; thick below, thin above; gaps through which one sees sky | a ball of leaves; branches like sticks |
| rock, ruins, ground | big flat breaks first, then edges, then small bits at the foot; layers run through all pieces alike | noise all over, like dough |
| soft things, cloth, bags | weight pulls down, folds begin where something holds, seams | even thickness, no folds at the bend |
| food | uneven shape, soft edges, wet or dry places, a cut side that shows the inside | too clean and too saturated |
| devices, screens | thin gaps, one radius everywhere, few ports, glass over a dark screen that glows a little | white screens; no thickness of glass |
| signs, letters | thickness, a frame, fixings; letters of a hand's height are read from 25 m | text in the same plane as the plate |

**People.** Measure in heads, of 0.22 to 0.23 m: a real adult is 7.5 heads tall, a hero 8 to 8.5, a stylised figure 5 to 7, a toy-like one 2 to 4. Half the height is at the crotch, the knee half-way from hip to sole. Elbows are at the waist, wrists at the crotch, fingertips at mid-thigh, and the span of the arms is the height. Shoulders are about 2 heads wide, hips 1.5. Eyes sit at half the height of the head, one eye apart; the ears reach from brow to nose; a hand covers the face, a foot is as long as the forearm. Women and men differ less in height than in the ratio of shoulder to hip; children have large heads (4 to 6 heads tall) and short legs.

- **A figure in this order.** (1) Write the heights down: sole, ankle, knee, crotch, waist, shoulder, chin, top of the head, hat. (2) Block every mass on its own (head, hat, neck, chest, hips, upper and lower arms, hands, thighs, shins, feet), not body, legs and head as three boxes, and look from the front and the side, at rest. (3) Judge three places: the chin stands clear of the collar with some neck below it, the line of the shoulders falls off from neck to arm, and there is air between arm and trunk. (4) Only then clothes: they follow these masses a centimetre or two outside, and never become a barrel that swallows neck and waist. (5) Eyes, brows and hat last, placed on the measured head (`span`), not by guess.
- **The body is not a stack of tubes.** Chest and hips are two boxes that tilt against each other, the belly lies between. Limbs taper from joint to joint, with the calf highest at a third, the forearm thickest just below the elbow. Seen from the side the leg is an S, the back a longer one. The neck leans forward.
- **Hands**: the palm is a flat box as long as the middle finger; the fingers begin on a curve, the thumb low and to the side, turned by 60 degrees. For games one piece for four fingers is often enough. **Feet** are wedges, high at the ankle, with a heel that sticks out behind.
- **The face** has planes: forehead, sides, cheeks, the block of the mouth. Eyes lie deep, are balls of 24 mm, and the upper lid covers a part of the iris. Nose, mouth and ears are blocked in as forms of their own before they are melted in.

**Animals.** Take the same kind of measures from a side view, by the joints: height at the shoulder is 1, then length of trunk, neck, head, and the height of knee and heel. They have the same bones as people: what looks like a knee turned backward is the heel, high above the ground in dogs, cats and horses. The chest is deep and narrow, the belly is drawn up in runners. The shoulder blade lies flat on the side of the chest and has no joint with the trunk. Birds: the body is an egg, tilted, the legs begin in its middle, and the wings fold in a Z. Insects have all six legs at the middle part. Fantasy creatures convince when their weight does: big bodies need thick legs near under them, wings need a big breast.

## 7. Choosing how to build a form

Take the thing apart in your head, and ask of each part what gave it its form. The answer names the method:

| The part has | Build it with | Mind |
|---|---|---|
| flat sides | `box` with `taper`, `prism` for any outline | bevels; no long box without a break in it |
| the same outline all round an axis | `lathe` | two points close together at each edge |
| a round or flat section along a path | `tube` over `curve` | radius that changes; ends sunk into the next part |
| a section that changes along its length | `skin` through five to nine rings | equal number of points, same starting point and direction in each ring |
| soft masses that flow into each other | balls and tubes that overlap by a third, then `fuse` | nothing thinner than two voxels |
| a soft form with a few hard lines | a coarse cage, `SUBSURF`, and `weigh(crease=1)` on the lines | four-sided faces; as few points as will do |
| recesses, seams, windows, raised plates | `panel` | on flat faces; push by 3 to 30 mm, by the size of the thing |
| holes, slots, arches, sockets | `cut` | the tool sticks out; closed meshes only |
| one thin layer | a grid or outline, bent, then `SOLIDIFY` | real thickness, seldom under 2 mm in a game |
| the same piece many times | `ring`, or `copy` in a loop, each a little different | share the mesh (`o.copy()` alone) when nothing differs |
| no rule at all: broken, grown, weathered | `roughen` in two sizes, then a few big cuts | a fixed seed; keep the outline readable |
| wide uneven ground | a grid lifted by `noise.fractal` | flat where somebody walks or something stands |
| letters | a `FONT` curve with `body`, `size`, `extrude`; `bpy.data.meshes.new_from_object(o)` | many triangles |
| a surface lying on another one | a grid with `SHRINKWRAP` to the target, `offset` 2 mm, then `SOLIDIFY` | enough points to bend |
| much that lies on one body: clothes, straps, buttons, eyes, plates | `Form`, below | everything asks the same rule |

**A body as a rule.** When several things must fit one body, do not model them one against the other. Write the body as a function, and let each thing ask it where the surface is and which way leads out:

```python
# form.py: a body written as a rule. What is worn on it, stuck to it or let into it asks the same rule, and so it fits.
from assetkit import *

class Form:
    """sizes: [(z, half width, half depth), ...] from bottom to top, width 0 closes an end. middle: [(z, x, y), ...] bends the axis.
    shape: f(z, angle) -> factor, for bulges and flat sides. Angles in degrees: 0 is the front (-Y), 90 its left side (+X), 180 the back."""
    def __init__(self, sizes, middle=None, shape=None):
        self.low, self.high = sizes[0][0], sizes[-1][0]; self.size = line([(s[0], s[1:]) for s in sizes]); self.mid = line([(m[0], m[1:]) for m in middle or [(0, 0, 0)]]); self.shape = shape or (lambda z, a: 1)

    def bare(self, z, a):
        z = max(self.low, min(self.high, z)); w, d = self.size(z); x, y = self.mid(z); k = self.shape(z, a); r = math.radians(a)
        return V((x + math.sin(r) * w * k, y - math.cos(r) * d * k, z))

    def out(self, z, a):
        """The way that leads straight out of the surface."""
        e = (self.high - self.low) * 1e-3; n = (self.bare(z, a + .5) - self.bare(z, a - .5)).cross(self.bare(z + e, a) - self.bare(z - e, a))
        return n.normalized() if n.length > 1e-12 else V((0, 0, 1 if z > (self.low + self.high) / 2 else -1))

    def at(self, z, a, off=0.0):
        """A place on the surface, or off metres above it. off may be a function of (z, angle): folds, puffs, a skirt that flares."""
        return self.bare(z, a) + self.out(z, a) * (off(z, a) if callable(off) else off)

    def mesh(self, name, mat=None, low=None, high=None, off=0.0, thick=0.0, rim=None, rows=24, sides=40):
        """The body itself, or a garment: from low to high, off metres above it, open at both ends with a thickness. rim: f(angle) -> metres that the upper edge goes up or down."""
        a, b = self.low if low is None else low, self.high if high is None else high; rings = []
        for i in range(rows + 1):
            t = i / rows; t = t if low is not None or high is not None else .5 - .5 * math.cos(math.pi * t); ring = []
            for j in range(sides):
                w = 360 * j / sides; ring.append(self.at(a + (b + (rim(w) if rim else 0) - a) * t, w, off))
            rings.append(ring[:1] if max((p - ring[0]).length for p in ring) < 1e-5 else ring)
        if not thick: return skin(name, rings, mat, 60)
        bm = bmesh.new(); rows_ = [[bm.verts.new(p) for p in r] for r in rings]
        for p, q in zip(rows_, rows_[1:]):
            for j in range(sides): bm.faces.new((p[j], p[(j + 1) % sides], q[(j + 1) % sides], q[j]))
        return shade(apply(mod(put(name, bm, mat, 60), "SOLIDIFY", thickness=thick, offset=1)), 60)

    def patch(self, name, z, a, mat=None, off=.001, thick=.004, steps=(10, 8), bevel=0.0):
        """A piece that follows the surface: pocket, badge, strip, plate. z and a are (from, to)."""
        bm = bmesh.new(); g = [[bm.verts.new(self.at(z[0] + (z[1] - z[0]) * i / steps[0], a[0] + (a[1] - a[0]) * j / steps[1], off)) for j in range(steps[1] + 1)] for i in range(steps[0] + 1)]
        for p, q in zip(g, g[1:]):
            for j in range(steps[1]): bm.faces.new((p[j], p[j + 1], q[j + 1], q[j]))
        bm.normal_update(); o = put(name, bm, mat, 50)
        if (o.data.polygons[0].normal - self.out(z[0], a[0])).length > 1: o.data.flip_normals()
        o = apply(mod(o, "SOLIDIFY", thickness=thick, offset=1)); return shade(apply(mod(o, "BEVEL", width=bevel, segments=2, limit_method="ANGLE")) if bevel else o, 50)

    def seat(self, o, z, a, off=0.0, roll=0.0):
        """Lay a part that was built standing on z = 0 onto the surface: its foot touches, its top looks outward, its back (+Y) looks up."""
        n = self.out(z, a); up = V((0, 0, 1)) - n * n.z; up = up.normalized() if up.length > 1e-3 else V((0, 1, 0)); x = up.cross(n)
        o.data.transform(Matrix.Translation(self.at(z, a, off)) @ Matrix((x, up, n)).transposed().to_4x4() @ Matrix.Rotation(math.radians(roll), 4, "Z")); return o

def gaps(parts, body, deep=.0, high=.004):
    """Does everything sit? For each part, in mm, how deep it goes into the body and how far its nearest point is from it."""
    from mathutils.bvhtree import BVHTree
    dg = bpy.context.evaluated_depsgraph_get(); tree = BVHTree.FromObject(body, dg); inv = body.matrix_world.inverted(); bad = []
    for o in parts:
        d = []
        for v in o.data.vertices:
            p = inv @ (o.matrix_world @ v.co); q, n, _, far = tree.find_nearest(p); d.append(-far if (p - q).dot(n) < 0 else far)
        says = "FLOATS" if min(d) > high else "BURIED" if max(d) < 0 else "too deep" if deep and min(d) < -deep else "sits"; bad += [o] if says != "sits" else []
        print("SEAT %-16s %6.1f .. %5.1f mm  %s" % (o.name, min(d) * 1000, max(d) * 1000, says))
    return bad
```

```python
from form import *
fabric, bone = mat("fabric", "5B6F5A", .9), mat("bone", "E8E0CC", .5)
hull_ = Form([(0, 0, 0), (.02, .12, .10), (.20, .19, .16), (.40, .13, .12), (.50, .06, .06), (.52, 0, 0)], middle=[(0, 0, 0), (.3, .01, 0), (.52, -.02, 0)], shape=lambda z, a: 1 + .05 * math.cos(math.radians(a - 60)))
body = hull_.mesh("body", mat("body", "B98A5E", .7))
wrap = hull_.mesh("wrap", fabric, .06, .33, off=lambda z, a: .006 + .012 * step(.14, .06, z), thick=.004, rim=lambda a: .01 * math.sin(math.radians(3 * a)))
strap = hull_.patch("strap", (.05, .32), (-9, 9), fabric, off=.012, thick=.005, bevel=.0015)
studs = [hull_.seat(lathe("stud", [(0, 0), (.011, 0), (.011, .004), (.006, .008), (0, .008)], 14, bone), z, 0, .0165) for z in (.1, .17, .24)]
gaps(studs + [strap], wrap)
```

- Order from inside to outside, each layer with its own `off`: skin 0, cloth 8 mm, coat 20, straps and pockets on top of that. Keep 3 mm between layers, more where it bends.
- Delete skin that is always covered, but leave it 3 cm beyond each edge. What is not there cannot poke through.
- **Joints between parts that were built apart** always overlap: the arm begins inside the sleeve, the sleeve ends in a rolled hem (a `tube` along `at(z, a)`), the leg goes deep into the boot. A hem, a collar or a cuff hides the seam and makes the edge thick, which is what makes it look sewn.
- **Melting parts together** (`fuse`, `quads`): thin lips tear, round rolls survive. Sink a part by at least two voxels, and make nothing thinner than three. After it lay the surface back onto the rule where it must fit: `v.co = hull_.at(z, a, off)`.
- `gaps()` measures what the eye misses: a button that hovers by 2 mm, an eye that is buried.

**Geometry, normal map or colour?** What changes the outline or is deeper than a hundredth of the thing is geometry. What only catches light (fine grooves, weave, pores) is a normal map. What neither sticks out nor catches light is colour.

**Hard things.** Mass first, then large cuts, then panels, then edges, then small fittings. Bevel late and all at once: a `BEVEL` modifier with `limit_method="ANGLE"` or with weights from `weigh`, so that its width stays one number that can be changed. Let widths repeat: one for big edges, half of it for small ones.

**Soft and living things.** Lay out the joints or the bending points first, as a list of places in metres seen from the side; put masses between them; fuse; only then colour and small separate parts of harder stuff. Look at the blockout as an outline from two sides before you fuse. What will bend needs its points in rings round the joint.

**Symmetry.** Build one half or one quarter, `even()` or a copy with `place(copy(o), scale=(-1, 1, 1))`, then break it on purpose in one or two places.

**Variants.** Write the script as a function with the numbers that may change (`def build(width=1.2, rows=4, seed=1)`), and call it several times side by side.

**Hard surfaces, when the light shows faults:**

| You see | Do |
|---|---|
| a gradient over a flat plate | the normals of the bevel pull at the face: add `WEIGHTED_NORMAL` with `keep_sharp=True` last, or `harden_normals=True` on the bevel |
| a bevel stops or pinches near a cut | the shortest edge there is the limit: move the cut, make the corner simpler, or the bevel narrower |
| slivers after a boolean | the tool grazes a face: push it through clearly; `EXACT` for difficult cases, `MANIFOLD` (4.5+) is fast for closed bodies |
| dents under `SUBSURF` | points with more or fewer than four edges lie in a bend: move them to a flat place |
| a round edge looks faceted | a circle of n sides is off by r x (1 - cos(180°/n)): keep that under half a pixel at the size of the picture |

Lids and controls sit in a collar with a visible gap of 0.5 to 2 mm, openings have a rim and a darker inside, and what is made by one process has one radius.

**When to leave polygons.** Very soft, closed, organic masses: metaballs or `fuse`. Exact profiles that somebody will change later: curves with `bevel_depth` or `bevel_object`, kept live. Repetition with rules the user wants to play with: Geometry Nodes. Real mechanical parts to be manufactured: not Blender but a CAD program; say so.

**How many parts?** One mesh when it is one material and never comes apart. Parts of their own when something moves, is exchanged, breaks, or stands in several places. Inside one mesh the parts may simply stick into each other; they need not be welded unless it is printed, simulated or melted.

## 8. Changing what is there

```python
# edit.py: understand, change and repair meshes that are already there.
import bpy, bmesh, math
from contextlib import contextmanager
from assetkit import shade

@contextmanager
def edit(o):
    """with edit(o) as bm: ... the changes are written back at the end."""
    bm = bmesh.new(); bm.from_mesh(o.data)
    for part in (bm.verts, bm.edges, bm.faces): part.ensure_lookup_table()
    yield bm
    bm.normal_update(); bm.to_mesh(o.data); bm.free(); o.data.update()

def islands(bm):
    """The loose parts of a mesh, as lists of faces."""
    left, out = set(bm.faces), []
    while left:
        todo, part = [left.pop()], []
        while todo:
            f = todo.pop(); part.append(f)
            for g in {g for v in f.verts for g in v.link_faces} & left: left.discard(g); todo.append(g)
        out.append(part)
    return out

def report(objs):
    """What there is to know about a model somebody else made."""
    for o in objs:
        near = lambda v: tuple(round(x, 3) for x in v); words = [o.type.lower(), "size %s" % (near(o.dimensions),), "at %s" % (near(o.matrix_world.translation),)]
        if o.parent: words.append("under " + o.parent.name)
        if any(abs(s - 1) > 1e-4 for s in o.scale): words.append("SCALE %s" % (near(o.scale),))
        if o.type == "MESH":
            with edit(o) as bm: words.append("%d faces in %d loose parts, %d open edges, %d points on top of each other" % (len(bm.faces), len(islands(bm)), sum(e.is_boundary for e in bm.edges), len(bmesh.ops.find_doubles(bm, verts=bm.verts, dist=1e-5)["targetmap"])))
            words += ["used by %d objects" % o.data.users] * (o.data.users > 1) + ["uv " + u.name for u in o.data.uv_layers] + ["shape keys"] * bool(o.data.shape_keys) + ["groups %d" % len(o.vertex_groups)] * bool(o.vertex_groups)
            words.append("materials " + ", ".join(m.name if m else "EMPTY" for m in o.data.materials))
        words += ["modifier %s (%s)" % (m.name, m.type) for m in o.modifiers]
        if o.animation_data and o.animation_data.action: words.append("action " + o.animation_data.action.name)
        print("-", o.name + ":", "; ".join(words))

def clean(o, dist=1e-4):
    """Doubled points, faces without area and loose bits go, and all faces look outwards."""
    with edit(o) as bm:
        n = len(bm.verts)
        bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=dist)
        bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=dist)
        bmesh.ops.delete(bm, geom=[v for v in bm.verts if not v.link_faces], context="VERTS")
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        print("CLEAN %s: %d points gone" % (o.name, n - len(bm.verts)))
    return o

def panel(o, where, inset, depth, again=0):
    """Frame the faces for which where(face) is true and push them in (depth below 0) or out. Seams, screens, windows, plates."""
    with edit(o) as bm:
        faces = [f for f in bm.faces if where(f)]
        bmesh.ops.inset_individual(bm, faces=faces, thickness=inset, use_even_offset=True)
        for f in faces:
            way = f.normal.copy()
            new = bmesh.ops.extrude_discrete_faces(bm, faces=[f])["faces"][0]
            bmesh.ops.translate(bm, verts=new.verts, vec=way * depth)
    return shade(o) if o.data.polygons[0].use_smooth else o  # the new edges are hard

def weigh(o, where, bevel=None, crease=None):
    """Mark the edges for which where(edge) is true: bevel for a BEVEL modifier with limit_method="WEIGHT", crease for SUBSURF."""
    with edit(o) as bm:
        for name, value in (("bevel_weight_edge", bevel), ("crease_edge", crease)):
            if value is not None:
                layer = bm.edges.layers.float.get(name) or bm.edges.layers.float.new(name)
                for e in bm.edges:
                    if where(e): e[layer] = value
    return o

def even(o, axis="X"):
    """Keep the half with positive coordinates and mirror it: a lopsided mesh becomes exactly symmetrical."""
    with edit(o) as bm: bmesh.ops.symmetrize(bm, input=bm.verts[:] + bm.edges[:] + bm.faces[:], direction=axis, dist=1e-4)
    return o
```

**A model from somewhere else** (`bpy.ops.import_scene.gltf(filepath=p)`, `import_scene.fbx`, `wm.obj_import`, or a part of a `.blend` with `with bpy.data.libraries.load(path) as (there, here): here.objects = there.objects`). Objects from a library must be linked to a collection before they show. First `report()` and `look()`, then decide. The usual order of repair:

1. Scale and turn: `o.data.transform(o.matrix_world); o.matrix_world = Matrix()` for a mesh without a parent and without bones. With bones leave it, and set the scale at export.
2. `clean(o)`. If a seam must stay open (UV edges are fine, they are no double points), lower `dist`.
3. `shade(o)`. Faces that still look wrong are bent four-sided ones: `bmesh.ops.triangulate(bm, faces=...)`.
4. Too heavy: `apply(mod(o, "DECIMATE", ratio=.3))` for uneven scans and sculptures; `decimate_type="DISSOLVE", angle_limit=math.radians(3)` for flat hard things; `"UNSUBDIV"` for what was subdivided. Look at the outline after each halving.
5. Materials: merge those that look the same, give empty slots one, remove what no face uses with `bpy.ops.object.material_slot_remove_unused()`.

**Keep what others made.** Change a copy (`copy(o)`), or ask. A mesh used by several objects changes in all of them: `o.data = o.data.copy()` first if only one is meant. Applying a modifier is for good: in a file the user goes on working with, leave modifiers live and say which numbers to turn. Keep names, parents and collections.

**Modifiers work from top to bottom**, each on the result of the one before. This order is right nearly always: `MIRROR`, `ARRAY`, `BOOLEAN`, `SOLIDIFY`, `BEVEL`, `SUBSURF`, `SHRINKWRAP`, `DISPLACE`, `ARMATURE`, `WEIGHTED_NORMAL`, `TRIANGULATE`. A mirror after a bevel leaves a seam in the middle, and a solidify after a subdivision makes uneven walls. `MIRROR` needs `use_clip=True` and the origin in the plane of the mirror. Sizes of modifiers are in the units of the object, so a scale that is not applied distorts them.

**Picking parts of a mesh in code.** By direction (`f.normal.z > .9`), place (`f.calc_center_median()`), size (`f.calc_area()`), angle of an edge (`e.calc_face_angle(0)`), border (`e.is_boundary`), or material (`f.material_index`). Connected: start with one and follow `e.link_faces`. Seen from a side: a ray with `BVHTree`. By a picture the user marked: read the colour at the UV of each face. Show the user what you picked by giving it a loud colour in one render before you change it.

| What the user says | Usually means |
|---|---|
| "make it smoother" | the shading, not more triangles: `shade`, bevels, weighted normals |
| "it looks fake, cheap, like plastic" | one roughness everywhere, sharp edges, colours too strong |
| "more detail" | a few middle forms in the right place, not noise everywhere |
| "more realistic" | measured proportions, smaller bevels, several roughness values, wear with a reason, better light |
| "too heavy for the game" | often pictures and materials; measure with `cost()` before you touch the mesh |
| "fix the topology" | ask what for: bending, subdividing, baking or editing each want something else |
| "the same, but ..." | copy the script, change its numbers, keep everything not named |

## 9. Dense forms and new topology

**Sculpting without a hand.** Strokes of a brush need a window. In code move points by a function of their place. `with edit(o) as bm` and a fall-off such as `max(0, 1 - (v.co - centre).length / radius) ** 2` is a grab brush; along the normal it inflates; toward a plane it flattens; `roughen()` in two sizes gives the small relief. Work from large to small and remesh in between with `fuse(name, o, voxel=...)`.

- Large forms must read at the size of a thumbnail. Middle ones are planes first and soft afterwards. Small ones (pores, weave) are left to a map.
- Useful fields, with `warp()` from section 11: a swelling `p + n * a * max(0, 1 - d / r) ** 2`, a dent with the sign turned, a ridge by the distance to a line, a fold by `math.sin` of the distance, flattening by mixing toward a plane. Limit each by a fall-off, or the whole body moves.
- `VOXEL` remeshing makes even but blind points, `QUAD` (`quads`) follows curvature, `SHARP` keeps edges of hard things. `DISPLACE` with a texture, `SMOOTH` and `LAPLACIANSMOOTH` with a vertex group do in one step what many strokes would.
- `MULTIRES` keeps a clean base and adds levels (`bpy.ops.object.multires_subdivide(modifier=m.name)`), each four times the faces. Do not change the base afterwards.
- As a **source for baking** a mesh needs about one face to each pixel of the map, bevels of 0.5 to 2 mm on its edges, and no thin skins that cross each other. Loose bits that float just above it are fine.

**A new, even mesh over an old one** is needed when it must bend, be subdivided, or carry UVs without waste:

```python
# keys.py: an even new mesh over a dense one, and shape keys for faces and bodies.
import bmesh, bpy, math
import numpy as np
from mathutils.kdtree import KDTree
from assetkit import apply, copy, mod, shade

def quads(o, faces=2000, voxel=None, name=None):
    """A new mesh of even four-sided faces over an old one, laid onto it again. voxel closes holes and melts parts together first."""
    c = copy(o, name or o.name + "_low"); c.shape_key_clear() if c.data.shape_keys else None; c.vertex_groups.clear()
    if voxel: apply(mod(c, "REMESH", mode="VOXEL", voxel_size=voxel))
    for go in range(4):  # one face without area is enough for it to refuse the whole mesh, without an error
        b = bmesh.new(); b.from_mesh(c.data); bmesh.ops.dissolve_degenerate(b, dist=1e-5 * 5 ** go, edges=b.edges[:]); bmesh.ops.recalc_face_normals(b, faces=b.faces[:]); b.to_mesh(c.data); b.free()
        with bpy.context.temp_override(object=c, active_object=c, selected_objects=[c], selected_editable_objects=[c]): done = bpy.ops.object.quadriflow_remesh(mode="FACES", target_faces=faces, use_preserve_sharp=False)
        if done == {"FINISHED"}: break
    apply(mod(c, "SHRINKWRAP", target=o, wrap_method="NEAREST_SURFACEPOINT")); c.data.materials.clear(); four = sum(len(p.vertices) == 4 for p in c.data.polygons)
    print("QUADS %s: %s, %d faces, %d%% four-sided" % (c.name, *done, len(c.data.polygons), 100 * four / max(1, len(c.data.polygons)))); return shade(c, 180)

def key(o, name, move, amount=1.0):
    """A shape key. move(point) gives the way each point goes, or None. Small near the edge of the region, zero outside."""
    if not o.data.shape_keys: o.shape_key_add(name="Basis")
    k = o.data.shape_keys.key_blocks.get(name) or o.shape_key_add(name=name, from_mix=False); base = o.data.shape_keys.reference_key
    for a, b in zip(k.data, base.data): w = move(b.co); a.co = b.co + w * amount if w else b.co
    k.value = 0; o.data.update(); return k

def points(k): a = np.empty(len(k.data) * 3, np.float32); k.data.foreach_get("co", a); return a.reshape(-1, 3)

def split(o, name, left, right, soft=.01):
    """One key for both sides becomes two that add up to it. +X is the left of a figure that looks along -Y. soft: metres of overlap in the middle."""
    b = points(o.data.shape_keys.reference_key); d = points(o.data.shape_keys.key_blocks[name]) - b; t = np.clip(b[:, 0] / (2 * soft) + .5, 0, 1); t = (t * t * (3 - 2 * t))[:, None]
    for new, share in ((left, t), (right, 1 - t)): k = o.data.shape_keys.key_blocks.get(new) or o.shape_key_add(name=new, from_mix=False); k.data.foreach_set("co", (b + d * share).ravel().astype(np.float32)); k.value = 0

def flip(o, name, new, tol=1e-3):
    """The same expression on the other side, for a mesh that is the same on both."""
    b = points(o.data.shape_keys.reference_key); d = points(o.data.shape_keys.key_blocks[name]) - b; tree = KDTree(len(b)); [tree.insert(p, i) for i, p in enumerate(b)]; tree.balance(); lost = 0; out = b.copy()
    for i, p in enumerate(b): _, j, far = tree.find((-p[0], p[1], p[2])); lost += far > tol; out[i] += d[j] * (-1, 1, 1)
    k = o.data.shape_keys.key_blocks.get(new) or o.shape_key_add(name=new, from_mix=False); k.data.foreach_set("co", out.ravel().astype(np.float32)); k.value = 0; print("FLIP %s: %d points without a twin" % (new, lost)); return k

def both(o, fix, a, b):
    """The key fix comes on only when a and b are on together: repairs what two expressions do to each other."""
    d = o.data.shape_keys.key_blocks[fix].driver_add("value").driver; d.type, d.expression = "SCRIPTED", "a * b"
    for n, k in (("a", a), ("b", b)): v = d.variables.new(); v.name = n; v.targets[0].id_type = "KEY"; v.targets[0].id = o.data.shape_keys; v.targets[0].data_path = 'key_blocks["%s"].value' % k

def bones(o, key, arm, bone, axis="X", full=90):
    """The key follows the bend of a joint: 1 at full degrees. For elbows, knees and shoulders that lose their volume."""
    d = o.data.shape_keys.key_blocks[key].driver_add("value").driver; d.type, d.expression = "SCRIPTED", "min(max(r / %f, 0), 1)" % math.radians(full); v = d.variables.new(); v.name, v.type = "r", "TRANSFORMS"
    t = v.targets[0]; t.id, t.bone_target, t.transform_type, t.transform_space, t.rotation_mode = arm, bone, "ROT_" + axis, "LOCAL_SPACE", "SWING_TWIST_Y"
```

| Wanted | Take |
|---|---|
| even quads on a scan or a melted form | `quads(o, 2000)`; with `voxel=` when it has holes or parts that cross |
| fewer triangles on something uneven | DECIMATE with `ratio` |
| flat plates free of waste | DECIMATE with `DISSOLVE`, which respects sharp edges, seams and materials |
| a face, a hand, a joint | by plan: rings round the eyes and the mouth, a loop from nose round the mouth, three rings at each joint with the middle one on the crease; points with five edges go where nothing bends |

`quads` looks at the form and not at how it will move: bend it with `stress()` (section 12) before you bake. Thin walls and fingers that lie close melt together with a `voxel` that is larger than the gap.

## 10. Surfaces

Roughness tells materials apart more than colour does. Metallic is 0 or 1, never between, except for dust on metal. No colour of a non-metal is darker than `202020` or lighter than `F0F0F0`; pure red, green and blue do not exist outdoors.

| Material | color, rough, metal | | |
|---|---|---|---|
| steel, worn iron | `B8BBBE` .35 1, `4A4D55` .5 1 | gold, brass, copper | `E8BE6A` .3 1, `C79A45` .35 1, `D08A66` .35 1 |
| raw wood, varnished | `9A7248` .75, `6E4528` .35 | bark, leaves | `5E4632` .95, `5F8A3A` .7 |
| stone, concrete, brick | `8C8F96` .9, `A09C94` .9, `9A5540` .9 | soil, sand, snow | `6B4F38` 1, `CDB68A` .95, `E8EEF2` .8 |
| plastic, rubber | any .4, `262626` .9 | paint, ceramic | any .45, `E6E2D8` .15 |
| skin, fur, cloth | `D9A98A` .5, any .9, any .9 | glass, water | `DCE8EA` .05 alpha .25, `5B8A96` .05 |

Choose few hues, let neighbours differ in brightness, and keep the strongest colour for the smallest area.

**Three ways to colour, from cheap to rich.** (1) Plain `mat()` for each part: right for low poly and hard things. (2) `paint()` by position and direction: gradients, belly and back, moss on what looks up (`n.z > .6`), dirt near the ground. One material for the whole thing, no texture; it needs enough points, and it is exported as vertex colours. (3) Textures on UVs, for what is seen close.

Procedural nodes (noise, voronoi, bevel, ambient occlusion) exist only in Blender. An engine gets nothing of them: bake them into pictures first. This file has masks that fit themselves to any part, UVs and baking:

```python
# surface.py: UVs, baking and textured materials.
import bpy, math, os
import numpy as np
from assetkit import rgb
from look import nodes_of

def unwrap(o, px=1024, angle=60, seams=False):
    """UVs for a texture of its own, all parts at the same scale. Cuts by angle (hard things) or at marked seams."""
    view = bpy.context.view_layer
    for x in view.objects: x.select_set(False)
    o.select_set(True); view.objects.active = o
    bpy.ops.object.mode_set(mode="EDIT"); bpy.ops.mesh.select_all(action="SELECT")
    if seams: bpy.ops.uv.unwrap(method="ANGLE_BASED", margin=.01, correct_aspect=False)
    else: bpy.ops.uv.smart_project(angle_limit=math.radians(angle), island_margin=.01, correct_aspect=False)
    bpy.ops.uv.select_all(action="SELECT"); bpy.ops.uv.average_islands_scale()
    bpy.ops.uv.pack_islands(rotate=True, margin_method="FRACTION", margin=4 / px)
    bpy.ops.object.mode_set(mode="OBJECT")
    me, uv, flat, real = o.data, o.data.uv_layers.active, 0, 0
    me.calc_loop_triangles()
    for t in me.loop_triangles:
        a, b, c = (uv.data[i].uv for i in t.loops); flat += abs((b - a).cross(c - a)) / 2; real += t.area
    print("UV %s: fills %d%%, %d pixels per metre" % (o.name, flat * 100, px * math.sqrt(flat / real)))

def tile(o, size=1.0):
    """UVs for a repeating texture: size metres are one repeat, seen from the nearest of six sides."""
    me = o.data; uv = me.uv_layers.active or me.uv_layers.new(name="UVMap")
    for p in me.polygons:
        k = max(range(3), key=lambda i: abs(p.normal[i])); a, b = ((1, 2), (0, 2), (0, 1))[k]
        for i in p.loop_indices: c = me.vertices[me.loops[i].vertex_index].co; uv.data[i].uv = (c[a] / size, c[b] / size)

def bake(low, kind, path, high=None, px=1024, samples=32, reach=.02, cage=None):
    """kind: the name of an input of the Principled shader ("Base Color", "Roughness", "Metallic", "Alpha", "Emission Color"),
    or NORMAL, AO, POSITION, COMBINED (with light), or a mask as a function of the material: lambda m: edges(m).
    With high, its detail goes onto low; reach is how many metres the two may be apart. Gives the image, saved as PNG."""
    sc = bpy.context.scene; sc.render.engine, sc.cycles.device, sc.cycles.samples = "CYCLES", "CPU", samples
    wide = kind == "POSITION"; im = bpy.data.images.new(os.path.basename(path), px, px, float_buffer=wide)
    if kind not in ("Base Color", "Emission Color", "COMBINED"): im.colorspace_settings.name = "Non-Color"
    spots, back, emit = [], [], callable(kind) or not kind.isupper()
    for m in {m for o in ([high] if high and not isinstance(high, (list, tuple)) else high or [low]) for m in o.data.materials} if emit else ():
        out, t = nodes_of(m, "OUTPUT_MATERIAL").inputs["Surface"], m.node_tree; s = None if callable(kind) else nodes_of(m, "BSDF_PRINCIPLED").inputs[kind]
        v = kind(m) if s is None else s.links[0].from_socket if s.links else tuple(s.default_value) if hasattr(s.default_value, "__len__") else (s.default_value,) * 3 + (1,)
        back.append((t, out.links[0].from_socket, out)); t.links.new(node(m, "Emission", Color=v), out)
    for m in low.data.materials:  # Cycles bakes into the active image node of every material
        nodes = m.node_tree.nodes; n = nodes.new("ShaderNodeTexImage"); n.image = im; nodes.active = n; spots.append((nodes, n))
    many = list(high) if isinstance(high, (list, tuple)) else [high] * bool(high)
    for x in bpy.context.view_layer.objects: x.select_set(x is low or x in many)
    bpy.context.view_layer.objects.active = low
    how = dict(use_selected_to_active=True, cage_extrusion=reach, max_ray_distance=0 if cage else reach * 2) if high else {}
    if cage: how |= dict(use_cage=True, cage_object=cage.name)
    bpy.ops.object.bake(type="EMIT" if emit else kind, margin=max(4, px // 128), **how)
    im.filepath_raw, im.file_format = os.path.abspath(path), "OPEN_EXR" if wide else "PNG"; im.save()
    for nodes, n in spots: nodes.remove(n)
    for t, a, b in back: t.links.new(a, b)
    return im

def pack(path, *maps):
    """One picture of up to four grey ones, each a picture or a number: pack(p, ao, rough, metal) is what glTF, Godot and Unreal read."""
    px = next(m for m in maps if hasattr(m, "pixels")).size[0]; out = np.ones((px * px, 4), np.float32)
    for i, m in enumerate(maps):
        if hasattr(m, "pixels"): a = np.empty(px * px * 4, np.float32); m.pixels.foreach_get(a); m = a[::4]
        out[:, i] = m
    im = bpy.data.images.new(os.path.basename(path), px, px, alpha=len(maps) > 3); im.colorspace_settings.name = "Non-Color"; im.pixels.foreach_set(out.ravel())
    im.filepath_raw, im.file_format = os.path.abspath(path), "PNG"; im.save(); return im

def textured(name, color=None, normal=None, orm=None, rough=.7, metal=0.0, glow=None, alpha=False):
    """A material from pictures. orm: the packed one (red shade, green roughness, blue metal). alpha: holes from the alpha of color."""
    m = bpy.data.materials.new(name); b = nodes_of(m, "BSDF_PRINCIPLED"); link = m.node_tree.links.new
    b.inputs["Roughness"].default_value, b.inputs["Metallic"].default_value = rough, metal
    def read(im, data=True):
        if data: im.colorspace_settings.name = "Non-Color"  # only colour is colour
        return node(m, "TexImage", image=im).node
    if color:
        n = read(color, False); link(n.outputs["Color"], b.inputs["Base Color"])
        if alpha: link(n.outputs["Alpha"], b.inputs["Alpha"])
    if normal: link(node(m, "NormalMap", Color=read(normal).outputs[0]), b.inputs["Normal"])
    if glow: link(read(glow, False).outputs[0], b.inputs["Emission Color"]); b.inputs["Emission Strength"].default_value = 1
    if orm:
        s = node(m, "SeparateColor", i0=read(orm).outputs[0]).node; link(s.outputs[1], b.inputs["Roughness"]); link(s.outputs[2], b.inputs["Metallic"])
        g = bpy.data.node_groups.get("glTF Material Output")
        if not g:  # with all that the importer looks for
            g = bpy.data.node_groups.new("glTF Material Output", "ShaderNodeTree")
            for k in ("Occlusion", "Thickness", "Dispersion", "Iridescence Factor", "Iridescence Thickness Minimum"): g.interface.new_socket(k, socket_type="NodeSocketFloat")
        n = m.node_tree.nodes.new("ShaderNodeGroup"); n.node_tree = g; link(s.outputs[0], n.inputs[0])
    return m

def clear(name, tint="EAF2FF", rough=.03):
    """A clear shell with thickness: lids, visors, domes, bottles. One sees straight through, and only the rim and the lights shine; real refraction would
    bend what lies behind. Only walls that face the camera reflect, or the inner wall would turn into a mirror. A file takes along: pale colour, alpha .1, low roughness."""
    m = bpy.data.materials.get(name) or bpy.data.materials.new(name); m.use_nodes = True; nt = m.node_tree; nt.nodes.clear(); front = node(m, "Math", operation="SUBTRACT", i0=1, i1=node(m, "NewGeometry", "Backfacing"))
    shine = node(m, "Math", operation="MULTIPLY", i0=node(m, "Fresnel", IOR=1.45), i1=front); m.surface_render_method, m.use_backface_culling, m.diffuse_color = "BLENDED", True, (*rgb(tint)[:3], .15)
    node(m, "OutputMaterial", None, Surface=node(m, "MixShader", i0=shine, i1=node(m, "BsdfTransparent", Color=rgb(tint)), i2=node(m, "BsdfGlossy", Roughness=rough))); return m

def node(m, kind, out=0, **put):
    """Add a shader node and give its output: node(m, "TexNoise", Scale=8). Inputs go by name, or by number as i0, i1;
    a value may be the output of another node. What is no input is a setting of the node (operation, data_type)."""
    n = m.node_tree.nodes.new("ShaderNode" + kind)
    for key, v in sorted(put.items(), key=lambda p: hasattr(n, p[0])  and p[0] not in n.inputs, reverse=True):
        s = n.inputs[int(key[1:])] if key[0] == "i" and key[1:].isdigit() else n.inputs.get(key)
        if s is None: setattr(n, key, v)
        elif isinstance(v, bpy.types.NodeSocket): m.node_tree.links.new(v, s)
        else: s.default_value = v
    return n.outputs[out] if out is not None else n

def ramp(m, value, low, high):
    """0 below low, 1 above high, or the other way round when low is the bigger one: makes a clear mask out of soft values."""
    return node(m, "MapRange", Value=value, **{"From Min": low, "From Max": high})

def edges(m, width=.01):
    """Mask of the convex and concave edges: where paint rubs off."""
    return ramp(m, node(m, "VectorMath", "Value", operation="DOT_PRODUCT", i0=node(m, "Bevel", Radius=width), i1=node(m, "NewGeometry", "True Normal")), .99, .95)

def hollows(m, reach=.1):
    """Mask of corners and crevices: where dirt gathers."""
    return ramp(m, node(m, "AmbientOcclusion", "AO", Distance=reach), .8, .4)

def specks(m, size=.05, share=.5, soft=.1, stretch=(1, 1, 1)):
    """Mask of random patches about size metres wide that cover about that share. stretch along one axis gives grain and scratches."""
    at = node(m, "Mapping", i0=node(m, "TexCoord", "Object"), i3=stretch)
    return ramp(m, node(m, "TexNoise", i0=at, Scale=1 / size, Detail=4), .5 + (.5 - share) * .5 - soft / 2, .5 + (.5 - share) * .5 + soft / 2)

def up(m, low=.6, high=.8):
    """Mask of what looks upwards: where snow, dust and moss lie."""
    return ramp(m, node(m, "SeparateXYZ", 2, i0=node(m, "NewGeometry", "Normal")), low, high)

def over(m, name, mask, value):
    """Lay a value over what the input of the material has now, where the mask is 1: over(m, "Base Color", edges(m), rgb("B8BBBE"))."""
    s = nodes_of(m, "BSDF_PRINCIPLED").inputs[name]; old = s.links[0].from_socket if s.links else tuple(s.default_value) if hasattr(s.default_value, "__len__") else s.default_value
    new = node(m, "Mix", 2, data_type="RGBA", i0=mask, i6=old, i7=value) if name.endswith("Color") else node(m, "Mix", 0, i0=mask, i2=old, i3=value)
    m.node_tree.links.new(new, s)
    return m
```

Masks make a surface tell what happened to it. Build it in the order of its history: the raw stuff, its coating, then wear, then dirt.

```python
m = mat("painted", "2F6B5E", .45)
part = panel(box("part", (1, .6, .5), m, .02, 3), lambda f: f.calc_area() > .2, .08, -.04)
over(m, "Base Color", specks(m, .15, .4, .4), rgb("3E7F6C"))  # paint is never quite even
worn = node(m, "Math", operation="MULTIPLY", i0=edges(m, .02), i1=specks(m, .03, .7))  # edges, but not all along
over(m, "Base Color", worn, rgb("B8BBBE")); over(m, "Roughness", worn, .3); over(m, "Metallic", worn, 1.0)
over(m, "Base Color", hollows(m), rgb("2A241E")); over(m, "Roughness", hollows(m), .95)
unwrap(part, 1024)
color, *grey = [bake(part, k, "part_%s.png" % k.split()[0], samples=8) for k in ("Base Color", "AO", "Roughness", "Metallic")]
part.data.materials.clear(); part.data.materials.append(textured("part", color, orm=pack("part_orm.png", *grey)))
look([part], "part.png", ("three", "close"))
```

`specks(m, .04, .5, .5, (.08, 1, 1))` stretches the patches along X: wood grain, brushed metal, rain marks. `up(m)` is for dust, moss and snow.

**Clear shells** (visors, lids, bottles, domes): `clear("visor")` on a part with thickness. In the finished file it becomes plain transparency. Keep clear parts as a mesh of their own, apart from the solid ones: engines sort them by object.

**One picture for everything.** For sets, low poly and stylised things: each colour is a stripe that runs from light and warm to dark and cool, and a part is laid on its stripe. A whole world has one material and one picture of a few kilobytes, all models share their colours, and the soft run from top to foot makes plain forms look painted:

```python
# palette.py: one small picture for the colours of all models, each colour running from light and warm to dark and cool.
from assetkit import *
import numpy as np
_A = np.array(((.4122, .5363, .0515), (.2119, .6807, .1074), (.0883, .2817, .6300))); _B = np.array(((.2105, .7936, -.0041), (1.9780, -2.4286, .4506), (.0259, .7828, -.8087)))

def shades(hexa, t, strong=1.0):
    """The colour at places t of its run, 0 light to 1 dark, as linear numbers. It is mixed in OKLab, so that it neither greys nor jumps."""
    lab = np.cbrt(np.array(rgb(hexa)[:3]) @ _A.T) @ _B.T; t = np.asarray(t, float)[:, None]; up, down = strong * np.clip(1 - t / .4, 0, 1), strong * np.clip((t - .4) / .6, 0, 1); dim = min(1, lab[0] * 1.4)
    lab = np.hstack((lab[0] + up * (.05 + .08 * (1 - lab[0])) - down * lab[0] * .34, lab[1] + down * dim * .01, lab[2] + dim * (up * .02 - down * .035)))
    return np.clip((lab @ np.linalg.inv(_B).T) ** 3 @ np.linalg.inv(_A).T, 0, 1)

class Palette:
    """colours: {name: (hex, roughness, metal)}. New ones go to the end: then models that are made already stay right. Sixteen side by side, rows as needed."""
    def __init__(self, colours, path="palette", wide=16, tall=64, strong=1.0):
        self.names = list(colours); self.rows = -(-len(colours) // 16); W, H = 16 * wide, self.rows * tall; col, orm = np.ones((H, W, 4), np.float32), np.ones((H, W, 4), np.float32); self.tall = tall
        for i, (hexa, rough, metal) in enumerate(colours.values()):
            y, x = i // 16 * tall, i % 16 * wide; c = shades(hexa, np.linspace(1.06, -.06, tall).clip(0, 1), strong); col[y:y + tall, x:x + wide, :3] = np.where(c > .0031308, 1.055 * c ** (1 / 2.4) - .055, c * 12.92)[:, None]; orm[y:y + tall, x:x + wide, :3] = (1, rough, metal)
        self.mat = mat("palette"); self.mat["stripes"] = self.names; nt = self.mat.node_tree; b = next(n for n in nt.nodes if n.type == "BSDF_PRINCIPLED")
        for a, kind in ((col, "color"), (orm, "orm")):
            im = bpy.data.images.get("palette_" + kind) or bpy.data.images.new("palette_" + kind, W, H); im.scale(W, H); im.colorspace_settings.name = "sRGB" if kind == "color" else "Non-Color"; im.pixels.foreach_set(a.ravel()); im.filepath_raw = os.path.abspath("%s_%s.png" % (path, kind)); im.file_format = "PNG"; im.save()
            n = nt.nodes.get(kind) or nt.nodes.new("ShaderNodeTexImage"); n.name, n.image = kind, im
            if kind == "color": nt.links.new(n.outputs[0], b.inputs["Base Color"])
            else: s = nt.nodes.get("split") or nt.nodes.new("ShaderNodeSeparateColor"); s.name = "split"; nt.links.new(n.outputs[0], s.inputs[0]); nt.links.new(s.outputs[1], b.inputs["Roughness"]); nt.links.new(s.outputs[2], b.inputs["Metallic"])

    def on(self, name, *parts, run=None):
        """Give parts a colour, before they are joined. It runs from the top of each part to its foot; run=(low, high) in metres for one run through several parts,
        run=.3 for one even shade, or run=f(point) -> 0 light to 1 dark."""
        i = self.names.index(name); u = (i % 16 + .5) / 16
        for o in parts:
            me = o.data; z = [v.co.z for v in me.vertices]; lo, hi = run if isinstance(run, tuple) else (min(z), max(z)); me.materials.clear(); me.materials.append(self.mat); me.polygons.foreach_set("material_index", [0] * len(me.polygons)); uv = me.uv_layers.active or me.uv_layers.new(name="UVMap")
            t = [run(v.co) if callable(run) else run if isinstance(run, (int, float)) else (hi - v.co.z) / max(hi - lo, 1e-6) for v in me.vertices]; t = [max(0, min(1, x)) for x in t]
            s = me.attributes.get("stripe") or me.attributes.new("stripe", "INT", "FACE"); s.data.foreach_set("value", [i + 1] * len(me.polygons))  # so that age() knows what is wood
            for l in me.loops: uv.data[l.index].uv = (u, (i // 16 + .02 + .96 * (1 - t[l.vertex_index])) / self.rows)
        return parts[0] if len(parts) == 1 else parts
```

```python
from palette import *
pal = Palette({"wood": ("96683C", .7, 0), "iron": ("6A7078", .45, 1), "cloth": ("7A3B36", .9, 0)}, "palette")
legs = pal.on("wood", *[place(box("leg", (.05, .05, .42), None, .006, taper=(1.2, 1.2)), (x, y, 0)) for x in (-.2, .2) for y in (-.15, .15)], run=(0, .5))
seat_, band = pal.on("cloth", place(box("seat", (.5, .4, .07), None, .025, 3), (0, 0, .41))), pal.on("iron", place(box("band", (.47, .37, .02), None, .004), (0, 0, .395)), run=.5)
stool = join("stool", *legs, seat_, band)
```

Colour the parts before `join`. `run=(low, high)` gives one run through several parts; `run=lambda p: ...` lets you darken toward a corner or a wall. In the engine give all models the same material, so that only one copy of the picture is loaded. `check()` speaks of UVs that lie on each other: here that is meant.

**Drawn by numbers.** Prints, tyre marks, splats, cracks, warning signs, labels, dials, icons and the relief that belongs to them:

```python
# stencil.py: pictures drawn by numbers: prints, splats, signs, dents, icons. In metres, as sharp as you like, no drawing program.
import blf, bpy, imbuf, math, os
import numpy as np
from sheet import keep

class Sheet:
    """A sheet of wide x tall metres. x and y hold the place of every point, from the middle, y upward. All forms are distances to an
    edge: below 0 is inside. Join two with np.minimum, cut with np.maximum(a, -b), make it wider by a - .01, an outline by abs(a) - .002."""
    def __init__(self, wide, tall, px=512):
        self.w, self.h = px, max(1, round(px * tall / wide)); self.px = wide / px; self.x, self.y = np.meshgrid(((np.arange(px) + .5) / px - .5) * wide, ((np.arange(self.h) + .5) / self.h - .5) * tall)
    def disc(self, r, at=(0, 0)): return np.hypot(self.x - at[0], self.y - at[1]) - r
    def bar(self, a, b, r):
        """A line with round ends from a to b."""
        dx, dy = b[0] - a[0], b[1] - a[1]; t = np.clip(((self.x - a[0]) * dx + (self.y - a[1]) * dy) / max(dx * dx + dy * dy, 1e-12), 0, 1); return np.hypot(self.x - a[0] - t * dx, self.y - a[1] - t * dy) - r
    def slab(self, wide, tall, r=0.0, at=(0, 0), turn=0):
        """A box with round corners."""
        c, s = math.cos(math.radians(turn)), math.sin(math.radians(turn)); x, y = self.x - at[0], self.y - at[1]; x, y = abs(x * c + y * s) - wide / 2 + r, abs(y * c - x * s) - tall / 2 + r; return np.hypot(np.maximum(x, 0), np.maximum(y, 0)) + np.minimum(np.maximum(x, y), 0) - r
    def fill(self, d, soft=None):
        """0 to 1: 1 inside. soft in metres; without it one pixel, which is a clean edge."""
        s = soft or self.px; return np.clip(.5 - d / s, 0, 1)
    def blur(self, a, r):
        fy, fx = np.fft.fftfreq(self.h)[:, None], np.fft.fftfreq(self.w)[None]; return np.fft.ifft2(np.fft.fft2(a) * np.exp(-2 * (np.pi * r / self.px) ** 2 * (fx * fx + fy * fy))).real
    def lumps(self, size, seed=1):
        """Even noise about 0, mostly within -2 and 2, whose spots are about size metres wide: ragged edges, dirt, missing bits."""
        n = self.blur(np.random.default_rng(seed).normal(size=(self.h, self.w)), size / 3); return n / n.std()
    def words(self, text, tall, at=(0, 0), font=None):
        """Letters as 0 to 1, tall metres high from the foot to the top of an H. font: a file; nothing is the font of Blender."""
        f = blf.load(font) if font else 0; k = 4 * tall / self.px; blf.size(f, 100); blf.size(f, 100 * k / blf.dimensions(f, "H")[1]); w, h = (int(v) + 8 for v in blf.dimensions(f, text)); b = imbuf.new((w, int(h * 1.6)))
        with blf.bind_imbuf(f, b): blf.color(f, 1, 1, 1, 1); blf.position(f, 4, h * .3, 0); blf.draw_buffer(f, text)
        with b.with_buffer() as v: a = np.array(v, np.float32)[:, :, 3] / 255
        col, row = (self.x[0] - at[0]) / self.px * 4 + w / 2, (self.y[:, 0] - at[1]) / self.px * 4 + h * .3 + 2 * tall / self.px; out = np.zeros_like(self.x)
        for i in range(4):
            for j in range(4):
                c, r = (col + i - 1.5).astype(int), (row + j - 1.5).astype(int); ok = ((r >= 0) & (r < a.shape[0]))[:, None] & ((c >= 0) & (c < w)); out += a[np.clip(r, 0, a.shape[0] - 1)][:, np.clip(c, 0, w - 1)] * ok / 16
        return out
    def save(self, path, colour, alpha=None):
        """colour: three numbers from 0 to 1 as on the screen, or a picture h x w x 3."""
        a = np.ones((self.h, self.w, 4), np.float32); a[..., :3] = colour
        if alpha is not None: a[..., 3] = alpha
        keep(np.clip(a, 0, 1)[::-1], path)
    def relief(self, path, high, strong=1.0):
        """A normal map out of heights in metres (green up, as Blender, glTF and Godot want it)."""
        gy, gx = np.gradient(high, self.px); n = np.dstack((-gx * strong, -gy * strong, np.ones_like(high))); self.save(path, n / np.linalg.norm(n, axis=2, keepdims=True) * .5 + .5)

def lay(under, colour, much):
    """Lay a colour over a picture, as much as the mask says."""
    return under + (np.array(colour) - under) * much[..., None]
```

```python
from stencil import *
s = Sheet(.4, .4, 512)
ragged = s.disc(.13) + s.lumps(.05, 3) * .012; drops = np.minimum(s.disc(.012, (.15, .09)), s.disc(.018, (-.14, .12)))
mask = s.fill(np.minimum(ragged, drops)); s.save("splat_color.png", lay(np.ones((s.h, s.w, 3)) * (.35, .2, .1), (.2, .1, .05), s.fill(ragged + .03, .04)), mask)
s.relief("splat_normal.png", s.blur(mask, .004) * .003)
```

Put it on a small plane 1 to 2 mm above the ground, or give it to the engine as a decal. Write down the size in metres; it is part of the picture. For letters on a model `words()` is sharper and far lighter than modelled ones.

**Raw stuff by formula.** When plain colour is too plain and there are no photographs, this file makes the base layer, and the masks above age it:

```python
# patterns.py: materials out of numbers, in metres, without UVs or pictures. Each function gives a grey value from 0 to 1 that
# tone() turns into colour, over() into a mask and relief() into depth. Bake them before an export.
import bpy, math
from assetkit import rgb
from look import nodes_of
from surface import node, over, ramp

def at(m, stretch=(1, 1, 1), turn=(0, 0, 0), plane="XYZ"):
    """The place on the object in metres. turn in degrees. plane "XZY" lays a flat pattern on a wall that looks along Y, "YZX" along X."""
    p = node(m, "TexCoord", "Object")
    if plane != "XYZ": s = node(m, "SeparateXYZ", i0=p).node; p = node(m, "CombineXYZ", **{"i%d" % i: s.outputs["XYZ".index(k)] for i, k in enumerate(plane)})
    return node(m, "Mapping", i0=p, i2=tuple(math.radians(a) for a in turn), i3=stretch)

def math_(m, how, a, b=0.0, c=0.0): return node(m, "Math", operation=how, i0=a, i1=b, i2=c)

def clouds(m, size=.3, detail=4, warp=0.0, **where):
    """Soft uneven patches about size wide. warp pulls them into streaks and swirls, as in marble, smoke or worn paint."""
    return ramp(m, node(m, "TexNoise", i0=at(m, **where), Scale=1 / size, Detail=detail, Distortion=warp), .3, .7)

def cells(m, size=.1, **where):
    """A random value for each cell: pebbles, scales, patches, tiles without an order."""
    return node(m, "SeparateColor", 0, i0=node(m, "TexVoronoi", "Color", i0=at(m, **where), Scale=1 / size))

def cracks(m, size=.3, width=.01, rough=.3, **where):
    """1 in the lines between cells: cracks, dry earth, veins, joints of rough stone. rough makes the lines uneven."""
    p = at(m, **where); p = node(m, "Mix", 1, data_type="VECTOR", i0=rough * size, i4=p, i5=node(m, "VectorMath", operation="ADD", i0=p, i1=node(m, "TexNoise", "Color", i0=p, Scale=3 / size, Detail=3)))
    return ramp(m, node(m, "TexVoronoi", feature="DISTANCE_TO_EDGE", i0=p, Scale=1 / size), width / size, width / size * .4)

def rows(m, long=.25, high=.08, gap=.01, shift=.5, **where):
    """Bricks, tiles, planks. Gives (joint, tint): 1 in the joints, and a random value for each piece. Flat: choose the plane."""
    n = node(m, "TexBrick", i0=at(m, **where), i1=(0, 0, 0, 1), i2=(1, 1, 1, 1), offset=shift, Scale=1, **{"Mortar Size": gap / 2, "Mortar Smooth": .2, "Brick Width": long, "Row Height": high}).node
    return n.outputs[1], node(m, "SeparateColor", 0, i0=n.outputs[0])

def grain(m, ring=.02, wild=.3, **where):
    """Wood that grew along Z (turn it with turn=): rings round the axis, and fine fibres along it."""
    p = at(m, **where); q = node(m, "VectorMath", operation="MULTIPLY", i0=p, i1=(1, 1, .12))
    w = node(m, "TexWave", 1, wave_type="RINGS", rings_direction="Z", wave_profile="SAW", i0=q, Scale=.314 / ring, Distortion=wild * 10, Detail=2, **{"Detail Scale": 1.5})
    f = node(m, "TexNoise", i0=node(m, "VectorMath", operation="MULTIPLY", i0=p, i1=(1, 1, .03)), Scale=12 / ring, Detail=3)
    return math_(m, "MULTIPLY_ADD", w, .7, math_(m, "MULTIPLY", f, .3))

def weave(m, size=.004, **where):
    """Threads over and under each other, for cloth and baskets. Flat: choose the plane, or stretch it over UVs."""
    s = node(m, "SeparateXYZ", i0=at(m, **where)).node; k = math.pi / size; x, y = (math_(m, "SINE", math_(m, "MULTIPLY", s.outputs[i], k)) for i in (0, 1))
    over_ = math_(m, "GREATER_THAN", math_(m, "MULTIPLY", x, y), 0); return node(m, "Mix", 0, i0=over_, i2=math_(m, "ABSOLUTE", x), i3=math_(m, "ABSOLUTE", y))

def scratches(m, size=.15, share=.06, **where):
    """Fine lines in all directions, for roughness: metal, lacquer and plastic that were used."""
    out = 0.0
    for a in (12, 67, 128): out = math_(m, "MAXIMUM", out, ramp(m, node(m, "TexNoise", i0=at(m, (1, 60, 60), (a * .3, a * .7, a)), Scale=1 / size, Detail=2), .72 - share, .76 - share))
    return out

def tone(m, value, *colors, name="Base Color"):
    """Lay colours along a value: tone(m, clouds(m), "5A4632", "7C6248", "A08660"). For grey inputs give numbers instead of colours."""
    n = node(m, "ValToRGB", i0=value).node; e = n.color_ramp.elements
    while len(e) < len(colors): e.new(.5)
    for i, c in enumerate(colors): e[i].position = i / max(len(colors) - 1, 1); e[i].color = rgb(c) if isinstance(c, str) else (c, c, c, 1)
    m.node_tree.links.new(n.outputs[0], nodes_of(m, "BSDF_PRINCIPLED").inputs[name]); return m

def relief(m, height, depth=.002):
    """Depth without geometry: height 0 to 1 becomes depth metres. Several calls add up."""
    s = nodes_of(m, "BSDF_PRINCIPLED").inputs["Normal"]; n = node(m, "Bump", Height=height, Distance=depth, Strength=1)
    if s.links: m.node_tree.links.new(s.links[0].from_socket, n.node.inputs["Normal"])
    m.node_tree.links.new(n, s); return m
```

```python
from patterns import *
m = mat("planks", rough=.7); joint, each = rows(m, long=1.8, high=.14, gap=.004, plane="XZY")       # one value for each plank
tone(m, math_(m, "MULTIPLY_ADD", grain(m, .025, turn=(0, 90, 0)), .6, math_(m, "MULTIPLY", each, .4)), "3E2817", "7B5230", "B08A5C")
over(m, "Base Color", joint, rgb("1A120C")); relief(m, math_(m, "SUBTRACT", 1, joint), .003); relief(m, grain(m, .025, turn=(0, 90, 0)), .0008)
```

**Used things in one call.** Flat colours, a palette too, look new, like a toy or a diagram. When the wish says worn, old, realistic, rustic or hand-made, colour the parts as before, `join` them, and then let `age()` give the whole set its history. It needs about half a minute and replaces the materials by one set of pictures, which goes into the file:

```python
# age.py: things that were used. Grain, rubbed edges, grime and unevenness on finished models, baked into one set of pictures for all of them.
from assetkit import *
import numpy as np
from edit import islands
from look import nodes_of
from surface import unwrap, bake, pack, textured, node, ramp, edges, hollows, specks, over
from patterns import clouds, math_, relief

def age(objs, path="aged", px=1024, wear=.5, dirt=.5, wood=("wood", "plank", "oak", "timber"), samples=8):
    """objs: finished models, coloured with mat() or a Palette; they share one material afterwards. wear and dirt: 0 none, .5 used for years, 1 worn out.
    Materials and stripes with one of these words in their name get grain along each part. Clear and glowing parts stay as they are. Gives the material."""
    objs = list(objs); bpy.context.view_layer.update(); spare, twin, x = [], {}, 0
    solid = lambda m: (lambda b: b is not None and b.inputs["Alpha"].default_value > .99 and not (b.inputs["Emission Strength"].default_value and max(b.inputs["Emission Color"].default_value[:3]) > 0))(next((n for n in m.node_tree.nodes if n.type == "BSDF_PRINCIPLED"), None))
    for k, o in enumerate(objs):
        c = o.copy(); c.data = me = o.data.copy(); bpy.context.collection.objects.link(c); corner = [o.matrix_world @ V(p) for p in o.bound_box]; c.location.x += x - min(p.x for p in corner); x += max(p.x for p in corner) - min(p.x for p in corner) + .5  # side by side, so that none shades another
        for name, v in (("home", range(len(me.loops))), ("whose", [k] * len(me.loops))): me.attributes.new(name, "INT", "CORNER").data.foreach_set("value", list(v))
        stripe = me.attributes.get("stripe"); names = [(list(m.get("stripes", [])), m.name.lower()) for m in me.materials]; grainy = []
        for p in me.polygons: s, n = names[p.material_index]; n = s[stripe.data[p.index].value - 1].lower() if s and stripe and stripe.data[p.index].value else n; grainy.append(float(any(w in n for w in wood)))
        me.attributes.new("grainy", "FLOAT", "FACE").data.foreach_set("value", grainy); way = np.zeros((len(me.vertices), 3), np.float32); bm = bmesh.new(); bm.from_mesh(me)
        for i, part in enumerate(islands(bm)):  # the longest way through each part is the way it grew
            ids = list({v.index for f in part for v in f.verts}); p = np.array([me.vertices[j].co for j in ids]); q = (p - p.mean(0)) * (1.03, 1, .98); way[ids] = q @ np.linalg.eigh(q.T @ q)[1] + (i * .37, i * .61, i * 1.7)
        keep = [solid(m) for m in me.materials]; bmesh.ops.delete(bm, geom=[f for f in bm.faces if not keep[f.material_index]], context="FACES_ONLY"); me.attributes.new("way", "FLOAT_VECTOR", "POINT").data.foreach_set("vector", way.ravel())
        bm.free(); bm = bmesh.new(); bm.from_mesh(me); bmesh.ops.delete(bm, geom=[f for f in bm.faces if not keep[f.material_index]], context="FACES"); bm.to_mesh(me); bm.free(); spare.append(c)
        for i, m in enumerate(me.materials): me.materials[i] = twin.setdefault(m.name, m.copy()) if keep[i] else m
        for i in reversed(range(len(keep))):
            if not keep[i]: me.materials.pop(index=i)
    big = join("aged", *spare); others = [o for o in bpy.context.scene.objects if o is not big and not o.hide_render]
    for o in others: o.hide_render = True  # nothing else may shade it
    for m in {m for m in big.data.materials if solid(m)}:
        b = nodes_of(m, "BSDF_PRINCIPLED"); now = lambda name: b.inputs[name].links[0].from_socket if b.inputs[name].links else b.inputs[name].default_value
        times = lambda *c: node(m, "Mix", 2, data_type="RGBA", blend_type="MULTIPLY", i0=1, i6=now("Base Color") if b.inputs["Base Color"].links else tuple(now("Base Color")), i7=(*c, 1))
        metal, tree = now("Metallic"), node(m, "Attribute", "Fac", attribute_name="grainy"); at = node(m, "Attribute", "Vector", attribute_name="way")
        line = lambda size, long: node(m, "TexNoise", i0=node(m, "VectorMath", operation="MULTIPLY", i0=at, i1=(1, 1, long)), Scale=1 / size, Detail=3, Distortion=.6)
        g = math_(m, "MULTIPLY", tree, ramp(m, math_(m, "MULTIPLY_ADD", line(.022, .07), .6, math_(m, "MULTIPLY", line(.005, .03), .4)), .58, .42)); pale = node(m, "Mix", 2, data_type="RGBA", i0=.3, i6=times(1.5, 1.45, 1.4), i7=(.6, .55, .5, 1))
        rub = math_(m, "MULTIPLY", edges(m, .004 + .01 * wear), math_(m, "MULTIPLY", specks(m, .04, .3 + .5 * wear, .3), min(1, .35 + wear)))
        over(m, "Base Color", math_(m, "MULTIPLY", g, .75), times(.42, .36, .31)); over(m, "Base Color", math_(m, "MULTIPLY", clouds(m, .18), .5), times(.72, .7, .7)); over(m, "Roughness", math_(m, "MULTIPLY", specks(m, .03, .5, .5), .35), .9)
        over(m, "Base Color", rub, pale); over(m, "Roughness", math_(m, "MULTIPLY", rub, metal), .28)
        low = ramp(m, math_(m, "ADD", node(m, "SeparateXYZ", 2, i0=node(m, "NewGeometry", "Position")), math_(m, "MULTIPLY", clouds(m, .06), .04)), .1, .0)
        grime = math_(m, "MULTIPLY", math_(m, "MAXIMUM", hollows(m, .05), math_(m, "MULTIPLY", low, .6)), dirt * 1.4, 0); over(m, "Base Color", grime, times(.3, .25, .2)); over(m, "Roughness", grime, .95)
        relief(m, math_(m, "SUBTRACT", 1, g), .0006); relief(m, clouds(m, .05), .0008 * wear)
        for n in [n for n in m.node_tree.nodes if n.type == "TEX_IMAGE" and not n.inputs[0].links]: m.node_tree.links.new(node(m, "UVMap", uv_map="before"), n.inputs[0])
    if big.data.uv_layers: big.data.uv_layers.active.name = "before"  # what the old pictures are read by
    big.data.uv_layers.active = big.data.uv_layers.new(name="UVMap"); unwrap(big, px); name = os.path.basename(path); color, normal, *grey = [bake(big, k, "%s_%s.png" % (path, k.split()[0].lower()), px=px, samples=samples) for k in ("Base Color", "NORMAL", "AO", "Roughness", "Metallic")]
    new = textured(name, color, normal, pack(path + "_orm.png", *grey)); n = len(big.data.loops); a, home, whose = np.empty(n * 2, np.float32), np.empty(n, int), np.empty(n, int)
    big.data.uv_layers.active.data.foreach_get("uv", a); big.data.attributes["home"].data.foreach_get("value", home); big.data.attributes["whose"].data.foreach_get("value", whose); a = a.reshape(-1, 2)
    for k, o in enumerate(objs):
        me = o.data; uv = me.uv_layers.active or me.uv_layers.new(name="UVMap"); was = np.empty(len(me.loops) * 2, np.float32); uv.data.foreach_get("uv", was); was = was.reshape(-1, 2); mine = whose == k; was[home[mine]] = a[mine]; uv.data.foreach_set("uv", was.ravel())
        old = list(me.materials); rest = [m for m in old if not solid(m)]; to = [0 if solid(m) else 1 + rest.index(m) for m in old]; i = [to[p.material_index] for p in me.polygons]
        me.materials.clear(); [me.materials.append(m) for m in (new, *rest)]; me.polygons.foreach_set("material_index", i); me.update()
    for o in others: o.hide_render = False
    bpy.data.objects.remove(big); print("AGED %d models share %s: %d pixels" % (len(objs), name, px)); return new
```

```python
from age import *
shelf = join("shelf", span("board", (-.4, -.1, .5), (.4, .1, .53), mat("oak", "8A6238", .7), .004), *[bar("iron", (x, 0, 0), (x, 0, .5), (.02, .15), mat("iron", "5A5F66", .45, 1), .002, into=.01) for x in (-.3, .3)])
age([shelf], "used", 512, wear=.6, dirt=.4)  # several models: one list, one set of pictures
look([shelf], "used.png", ("three", "close"))
```

| Stuff | Made of | Mind |
|---|---|---|
| wood | `grain` along the board, a shift for each piece by `rows` | end grain looks different: a second material |
| stone, concrete | two sizes of `clouds`, few `cracks`, pits by `cells` small | little contrast, much relief |
| marble, clouds, smoke | `clouds` with `warp` 2 to 5 | few dark veins |
| bricks, tiles, paving | `rows`, and `clouds` in the relief | joints lie deeper and are rougher |
| metal, brushed | `specks` stretched 1 : 60, in the roughness only | colour stays even |
| metal, used | `scratches` in the roughness, `edges` brighter, `hollows` dark | no rust on aluminium or brass |
| rust | `specks` in two sizes, orange to brown, metal 0, rough .9 | starts at edges, joints and below drips |
| cloth | `weave` of 0.5 to 4 mm, `Sheen Weight` .3 | far away only colour and sheen |
| leather, skin | `cells` of 1 to 3 mm in the relief, `clouds` in the colour | `Subsurface Weight` .1 to .2 for skin |
| earth, mud | `clouds`, `cracks` when dry, `up` for grass | wet means darker and smoother |
| glass | `Transmission Weight` 1, rough 0 to .1, `IOR` 1.45 | real thickness; in games a thin pane with alpha |
| water | the same with `IOR` 1.33, `relief` of `clouds` | colour comes from depth |
| wax, leaves, ice | `Subsurface Weight` .3 to 1 or a little transmission | needs light from behind |
| paint on metal | `Coat Weight` 1, `Coat Roughness` .05 | flakes: `cells` of 0.3 mm in the roughness |

Size is what gives it away: a brick pattern or a wood grain of the wrong size makes a house look like a toy. Every function measures in metres, so type in the real ones.

Measured metals, if they must be right: silver `FCFAF5`, aluminium `F5F6F6`, gold `FFE29B`, copper `FAD0C0`, iron `C4C7C7`, titanium `C2BBB1`. In `mat()` they go in as hex.

**UVs**
- **Texture density**: the same pixels for each metre in the whole game, often 512, 1024 for what is held, 256 on phones. Sizes are powers of two. Large walls take a repeating texture with `tile()`. Judge a map with `uvs(o)` from section 16: a good average can hide one island that is far too small.
- **Seams** for `seams=True`: mark them with `edge.seam = True` where nobody looks: inside of arms and legs, back of the head, under the belly, along hard edges.
- Islands may lie on each other for mirrored halves and repeated parts, but not for baking and light maps. An engine's light map wants a second layer of its own: `me.uv_layers.new(name="UVMap_Lightmap")`, made active, `unwrap`, then the first made active again.
- **Trim sheets**: one picture with stripes that repeat along U (edges, ledges, pipes, screws), and every piece of a set takes its strips from there. One material for a whole house, and sharp near by. Stripes are 32 to 512 pixels high with 4 to 8 between them, and an island is scaled in V to fill its stripe.
- **Large surfaces**: repeating pictures, and a second one over them by a mask in the vertex colours. It looks grown and not faded when height decides: `clamp((height_b - height_a + mask * 2 - 1) * sharpness + 0.5)`.
- **Labels and signs**: a small plane with its own picture, 1 to 2 mm above, laid on with `SHRINKWRAP`; never in the same plane.

**Pictures as data.** Only colour and glow are colour (sRGB). Roughness, metal, shade, height, normals and masks are `Non-Color`, in every program. Never paint shade into the colour. Write pixels with `im.pixels.foreach_set(array.ravel())`, rows from the bottom, then `save()`.

**Textures of a kit**

| Map | Colour space | Who wants it how |
|---|---|---|
| colour | sRGB | without light or shade in it |
| normal | Non-Color | Blender, Godot, Unity, glTF: green up; Unreal, DirectX: green down |
| shade, roughness, metal in one | Non-Color | glTF, Godot, Unreal: red shade, green roughness, blue metal |
| metal with smoothness | Non-Color | Unity: smoothness = 1 - roughness, in the alpha |
| glow | sRGB | its strength is a number in the engine |
| height | Non-Color, 16 bit | mostly for blending and for terrain |
| mask of your own | Non-Color | up to four in the channels of one picture |

Name them `thing_color`, `thing_normal`, `thing_orm`. Two things that always appear together share one set: join them, `unwrap` once, and one draw call is saved.

**Several square pictures for one thing** (UDIM) are for film and close-ups: `bpy.data.images.new(name, px, px, tiled=True)`, then `im.tiles.new(tile_number=1002)`, file names with `<UDIM>`, islands moved by whole numbers in U. Engines mostly want them apart, as one material for each.

**Baking**
- By the name of an input (`"Base Color"`, `"Metallic"`) the value itself is baked, without light. The pass `DIFFUSE` of Blender gives black where the surface is metal.
- **From dense to light**: make the light one from simple shapes, with `quads` or DECIMATE, `unwrap` it, `bake(light, "NORMAL", path, high=dense)`; a list of parts works too. Every hard edge of the light one needs a cut in the UVs, otherwise the map shows gradients. Triangulate before baking, and hand over those triangles.
- Blender and glTF read green as up (OpenGL); Unreal and older DirectX games need the green channel turned round. If all dents look like bumps, it is this.
- Try 256 pixels with few samples first, and look at the picture itself too.

| The baked picture | Reason |
|---|---|
| black or red spots, holes | `reach` too small, or faces of the dense one inside out |
| traces of a neighbour | `reach` too big: bake that part alone, or move both of a pair aside |
| slanted screws and letters on a round body | the light mesh has too few sides there |
| lines only from far away | too little room between islands: 4 pixels at 1024, 16 at 4096 |
| one even value | wrong input, mask outside the range, or the picture was not in the material |

## 11. Many copies, node trees, land and sets

```python
# grow.py: forms that come out of a rule: branches, rows along a path, bent and twisted bodies, broken pieces.
import bpy, bmesh, math, random
import numpy as np
from mathutils import Matrix, Quaternion, Vector, noise
from assetkit import copy, join, pivot, put, tube

def grow(name, start=(0, 0, 0), way=(0, 0, 1), length=2.0, thick=.12, levels=3, forks=(4, 7), angle=45, bend=.25, lift=.2, shrink=.6, bare=.3, sides=8, seed=1, mat=None):
    """Branches on branches: trees, roots, corals, antlers, veins, lightning. forks: how many, from and to, on each. angle: away from
    their parent. bend: how crooked. lift: up (+) or down (-). bare: the part of a branch without forks. Gives (object, tips), and
    tips as (point, direction, level) is where leaves go."""
    dice, parts, tips = random.Random(seed), [], []
    def branch(p, d, long, r, level):
        p, d = Vector(p), Vector(d).normalized(); n = max(3, 7 - level); path, off = [p.copy()], dice.random() * 99
        for i in range(n):
            d = (d + noise.noise_vector(p * (2 / length) + Vector((off, 0, 0))) * bend + Vector((0, 0, lift * (.3 if level == 0 else 1) / n * 2))).normalized(); p = p + d * long / n; path.append(p.copy())
        last = level == levels - 1; end = 0 if last else .12
        parts.append(tube("branch", path, [r * (1 - (1 - end) * i / n) for i in range(n + 1)], max(3, sides - 2 * level), mat)); tips.append((path[-1], d, level))
        if last: return
        count, turn = dice.randint(*forks), dice.random() * math.tau
        for k in range(count):
            t = (bare + (1 - bare) * (k + dice.random() * .8) / count) * n; i = min(int(t), n - 1); q = path[i].lerp(path[i + 1], t - i); axis = (path[i + 1] - path[i]).normalized()
            turn += 2.4 + dice.uniform(-.4, .4); away = Quaternion(axis, turn) @ axis.orthogonal().normalized(); a = math.radians(angle * dice.uniform(.7, 1.2))  # 2.4 rad: no two above each other
            branch(q, axis * math.cos(a) + away * math.sin(a), long * shrink * (1.15 - .5 * t / n) * dice.uniform(.8, 1.15), r * (1 - (1 - end) * t / n) * .62, level + 1)
    branch(start, way, length, thick, 0); return join(name, parts), tips

def along(o, path, gap, closed=False, turn=0, up=(0, 0, 1)):
    """Copies of o that share its mesh, every gap metres along a path, with their X axis along it: posts, rivets, stitches, links.
    turn: degrees more about the path for each next one (90 for a chain)."""
    p = [Vector(q) for q in path] + ([Vector(path[0])] if closed else []); d = [0.0]
    for a, b in zip(p, p[1:]): d.append(d[-1] + (b - a).length)
    count = max(1, round(d[-1] / gap)); out, step = [], d[-1] / count
    for k in range(count + (not closed)):
        s = min(k * step, d[-1] - 1e-6); i = next(j for j in range(len(p) - 1) if d[j + 1] > s); x = (p[i + 1] - p[i]).normalized(); y = Vector(up).cross(x)
        y = (y if y.length > 1e-4 else x.orthogonal()).normalized(); c = bpy.data.objects.new(o.name, o.data) if k else o
        if k: o.users_collection[0].objects.link(c)
        c.matrix_world = Matrix.Translation(p[i].lerp(p[i + 1], (s - d[i]) / (d[i + 1] - d[i]))) @ (Matrix((x, y, x.cross(y))).transposed() @ Matrix.Rotation(math.radians(turn * k), 3, "X")).to_4x4(); out.append(c)
    return out

def warp(o, move):
    """Send every point through a function of its place: warp(o, lambda p: p * (1 + .2 * math.sin(p.z * 5)))."""
    for v in o.data.vertices: v.co = move(v.co.copy())
    o.data.update(); return o

def twist(o, degrees):
    """Turn the top against the foot, about Z. Needs rings of points on the way: subdivide first."""
    z = [v.co.z for v in o.data.vertices]; lo, high = min(z), max(z) - min(z)
    return warp(o, lambda p: Quaternion((0, 0, 1), math.radians(degrees) * (p.z - lo) / high) @ p)

def bow(o, degrees):
    """Bend what stands along Z over toward +X, by that angle from foot to top. Its length stays."""
    z = [v.co.z for v in o.data.vertices]; lo, high = min(z), max(z) - min(z); a = math.radians(degrees); r = high / a
    return warp(o, lambda p: Vector((r - (r - p.x) * math.cos(a * (p.z - lo) / high), p.y, lo + (r - p.x) * math.sin(a * (p.z - lo) / high))))

def finer(o, size):
    """Cut long edges until none is longer than size, without changing the form: before bending, twisting, melting or painting."""
    bm = bmesh.new(); bm.from_mesh(o.data)
    for _ in range(12):
        long = [e for e in bm.edges if e.calc_length() > size]
        if not long: break
        bmesh.ops.subdivide_edges(bm, edges=long, cuts=1, use_grid_fill=True)
    bm.to_mesh(o.data); bm.free(); o.data.update(); return o

def shatter(o, count=12, seed=1, at=None, inside=None):
    """Break a closed body into pieces that fit together. at: a point where the pieces are smaller. inside: the material of the break."""
    dice = np.random.default_rng(seed); co = np.array([v.co for v in o.data.vertices]); lo, hi = co.min(0), co.max(0); pts = dice.uniform(lo, hi, (count, 3)); out = []
    if at is not None: half = count // 2; pts[:half] = np.array(at) + dice.normal(0, (hi - lo).max() * .12, (half, 3))
    if inside: o.data.materials.append(inside)
    for p in pts:
        bm = bmesh.new(); bm.from_mesh(o.data)
        for q in sorted((q for q in pts if q is not p), key=lambda q: ((q - p) ** 2).sum()):
            cut = bmesh.ops.bisect_plane(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], plane_co=(p + q) / 2, plane_no=q - p, clear_outer=True, dist=1e-6)
            rim = [e for e in cut["geom_cut"] if isinstance(e, bmesh.types.BMEdge)]
            if rim:
                new = bmesh.ops.holes_fill(bm, edges=rim, sides=0)["faces"]
                if inside:
                    for f in new: f.material_index = len(o.data.materials) - 1
            if not bm.verts: break
        if len(bm.faces) < 4: bm.free(); continue
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces); piece = put(o.name + "_piece", bm, None, 30); piece.data.materials.clear()
        for m in o.data.materials: piece.data.materials.append(m)
        piece.matrix_world = o.matrix_world.copy(); c = sum((v.co for v in piece.data.vertices), Vector()) / len(piece.data.vertices); pivot(piece, piece.matrix_world @ c); out.append(piece)
    print("SHATTER %s: %d pieces" % (o.name, len(out))); return out
```

`grow()` is a rule and not a tree: thick and upright with `lift` it is one, thin and sinking a root, flat and crooked a vein or a crack, and with a light material a flash. Put leaves on its `tips` where the level is the last one, as small bent planes in groups of three to five, each turned at random; for a game about 200 to 800 of them, with a picture that holds a whole twig. `along()` sets posts, rivets, stitches and links; real chains turn by 90 degrees from one to the next. `shatter()` gives pieces for `fall()` in section 15. What bends needs `finer()` first.

For rows, rings, stacks and patterns write a Python loop with the kit: it is easy to read and to change. Nodes pay when the user wants a slider in Blender, or thousands of copies.

```python
# nodes.py: node trees from a plain list, and things strewn over a surface.
import bpy, math
from assetkit import apply

def tree(name, inputs, nodes, links, kind="GeometryNodeTree", pairs=()):
    """inputs: {"Density": ("Float", 10), ...}; Geometry goes in and out by itself. nodes: {"d": ("DistributePointsOnFaces", {setting
    or input: value})}. links: "in.Density > d.Density", with in and out for the two ends; a number stands for a name. pairs: zones, as ("a", "b")."""
    g = bpy.data.node_groups.new(name, kind); g.is_modifier = True; made, ends = {}, (("in", "NodeGroupInput"), ("out", "NodeGroupOutput"))
    for way in ("INPUT", "OUTPUT"): g.interface.new_socket("Geometry", in_out=way, socket_type="NodeSocketGeometry")
    for key, (sort, value) in inputs.items():
        s = g.interface.new_socket(key, in_out="INPUT", socket_type="NodeSocket" + sort)
        if value is not None: s.default_value = value
    for key, k in ends: made[key] = g.nodes.new(k)
    for key, (k, put) in nodes.items():
        n = made[key] = next((g.nodes.new(p + k) for p in ("GeometryNode", "ShaderNode", "FunctionNode", "") if hasattr(bpy.types, p + k)), None)
        if not n: raise NameError("no node " + k)
        for p, v in put.items():
            if isinstance(p, str) and hasattr(n, p): setattr(n, p, v)
        for p, v in put.items():
            if isinstance(p, int) or not hasattr(n, p): find(n.inputs, p, key).default_value = v
    for a, b in pairs: made[a].pair_with_output(made[b])
    for l in links:
        (a, x), (b, y) = (e.strip().split(".", 1) for e in l.split(">")); wire = g.links.new(find(made[a].outputs, x, a), find(made[b].inputs, y, b))
        if not wire.is_valid: raise ValueError("these do not fit: " + l)
    return g

def find(sockets, name, where):
    there = [s for s in sockets if s.enabled]; n = int(name) if str(name).isdigit() else None  # by name, or by number among those in use
    s = next((s for s in there if s.name == name), None) if n is None else there[n] if n < len(there) else None
    if s is None: raise KeyError("%s has no %s, but %s" % (where, name, [s.name for s in there]))
    return s

def use(o, g, **values):
    """Put a tree on an object, with values for its inputs. Gives the modifier, which stays live."""
    m = o.modifiers.new(g.name, "NODES"); m.node_group = g
    for s in g.interface.items_tree:
        if s.item_type == "SOCKET" and s.in_out == "INPUT" and s.name.replace(" ", "_") in values:
            v = values[s.name.replace(" ", "_")]
            if bpy.app.version >= (5, 2, 0): getattr(m.properties.inputs, s.identifier).value = v
            else: m[s.identifier] = v
    o.update_tag(); bpy.context.view_layer.update(); graph = bpy.context.evaluated_depsgraph_get(); e = o.evaluated_get(graph)
    print("NODES %s: %d points, %d copies%s" % (o.name, len(e.data.vertices), sum(1 for i in graph.object_instances if i.is_instance and i.parent and i.parent.original == o), "".join("; %s: %s" % (w.type, w.message) for w in getattr(e.modifiers[m.name], "node_warnings", []))))
    return m

def strew(ground, things, apart=1.0, steep=30, size=(.8, 1.2), lean=0.0, seed=1, dense=10.0):
    """Things of a collection over a surface: at least apart metres from each other, not where it is steeper than steep degrees.
    lean 0 keeps them upright, 1 lets them stand on the slope. They stay copies that share their mesh."""
    g = bpy.data.node_groups.get("strew") or tree("strew", {"Things": ("Collection", None), "Apart": ("Float", 1.0), "Dense": ("Float", 10.0), "Flat": ("Float", .8), "Smallest": ("Float", .8), "Largest": ("Float", 1.2), "Lean": ("Float", 0.0), "Seed": ("Int", 1)}, {
        "d": ("DistributePointsOnFaces", {"distribute_method": "POISSON"}), "n": ("InputNormal", {}), "z": ("SeparateXYZ", {}), "ok": ("Compare", {"operation": "GREATER_THAN"}), "c": ("CollectionInfo", {"Separate Children": True, "Reset Children": True}),
        "way": ("VectorMath", {"operation": "SCALE"}), "up": ("VectorMath", {"operation": "ADD"}), "turn": ("AlignRotationToVector", {"axis": "Z"}), "spin": ("RandomValue", {"Max": 6.2832}), "euler": ("CombineXYZ", {}), "rot": ("EulerToRotation", {}), "both": ("RotateRotation", {"rotation_space": "LOCAL"}),
        "s": ("RandomValue", {}), "i": ("InstanceOnPoints", {"Pick Instance": True}), "j": ("JoinGeometry", {})}, [
        "n.Normal > z.Vector", "z.Z > ok.A", "in.Flat > ok.B", "ok.Result > d.Selection", "in.Geometry > d.Mesh", "in.Apart > d.Distance Min", "in.Dense > d.Density Max", "in.Seed > d.Seed", "in.Things > c.Collection",
        "d.Normal > way.Vector", "in.Lean > way.Scale", "way.Vector > up.Vector", "up.Vector > turn.Vector", "spin.Value > euler.Z", "euler.Vector > rot.Euler", "turn.Rotation > both.Rotation", "rot.Rotation > both.Rotate By",
        "in.Smallest > s.Min", "in.Largest > s.Max", "in.Seed > s.Seed", "d.Points > i.Points", "c.Instances > i.Instance", "both.Rotation > i.Rotation", "s.Value > i.Scale", "i.Instances > j.Geometry", "in.Geometry > j.Geometry", "j.Geometry > out.Geometry"])
    return use(ground, g, Things=things, Apart=apart, Dense=dense, Flat=math.cos(math.radians(steep)), Smallest=size[0], Largest=size[1], Lean=lean, Seed=seed)

def real(o):
    """Copies become mesh, so that an export sees them."""
    g = bpy.data.node_groups.get("real") or tree("real", {}, {"r": ("RealizeInstances", {})}, ["in.Geometry > r.Geometry", "r.Geometry > out.Geometry"])
    use(o, g); return apply(o)
```

`tree()` takes the names that stand on the nodes and says what there is when one is wrong. Set how a node works (`distribute_method`, `data_type`) in its list, since its sockets depend on it. `strew(ground, collection, apart=2, steep=25)` leaves live sliders; `real(o)` before an export. Exclude the collection with the originals in the view layer, or they stand in the middle of the scene.

| Trouble in a tree | Reason |
|---|---|
| a mask is wrong after a subdivision | fields are worked out where they are used: keep the value with `CaptureAttribute` before |
| UVs or colours are gone | store them by name (`StoreNamedAttribute`), UVs on face corners |
| everything jumps when the density changes | random values by index: give a seed and a stable ID |
| memory runs out | copies were made real too early: count density times area first |
| no effect | the input of the modifier was set by a guessed name: take `s.identifier` from the interface |

Loops are `RepeatInput` and `RepeatOutput`, tied with `pairs`; what depends on the frame before is a simulation zone, played from its start or baked. A shader reads what was stored by name with `ShaderNodeAttribute`.

```python
from assetkit import *
from nodes import *
# A live slider for the user: push a surface by noise.
g = tree("Bumps", {"Height": ("Float", .05), "Size": ("Float", .5)},
         {"noise": ("TexNoise", {}), "one": ("Math", {"operation": "DIVIDE", 0: 1.0}), "up": ("VectorMath", {"operation": "SCALE"}), "n": ("InputNormal", {}), "amount": ("Math", {"operation": "MULTIPLY"}), "move": ("SetPosition", {})},
         ["in.Size > one.1", "one.0 > noise.Scale", "noise.0 > amount.0", "in.Height > amount.1", "n.0 > up.0", "amount.0 > up.Scale", "in.Geometry > move.Geometry", "up.0 > move.Offset", "move.0 > out.Geometry"])
# A mask by the distance to another thing, which a shader can read as "near": wear, moss, wetness round it.
h = tree("Near", {"Thing": ("Object", None), "Reach": ("Float", .3)},
         {"info": ("ObjectInfo", {"transform_space": "RELATIVE"}), "far": ("Proximity", {}), "m": ("MapRange", {"To Min": 1.0, "To Max": 0.0}), "keep": ("StoreNamedAttribute", {"Name": "near"})},
         ["in.Thing > info.Object", "info.Geometry > far.Geometry", "far.Distance > m.Value", "in.Reach > m.From Max", "m.0 > keep.Value", "in.Geometry > keep.Geometry", "keep.0 > out.Geometry"])
a, b = ball("a", 1, mat("grey"), 4), ball("b", .3); b.location = (1, 0, 0)
use(a, g, Height=.08, Size=.4); use(a, h, Thing=b, Reach=.5)   # both stay live; apply(a) makes them real
```

```python
# ground.py: land from numbers, and sets of pieces that fit together.
import bpy, bmesh, math, os, struct, zlib
import numpy as np
from mathutils import Vector, noise
from assetkit import put
from deliver import seen

def land(name, size=100.0, cells=200, height=12.0, wide=40.0, rough=.5, ridges=False, level=(), steps=0, seed=1, mat=None):
    """Ground of size metres. wide: how far its hills are apart. ridges: sharp crests. level: places to keep flat, as (x, y, radius).
    steps: rounds of wear, which wash the slopes down into the valleys."""
    n = cells + 1; at = np.linspace(-size / 2, size / 2, n); off = Vector((seed * 31.7, seed * 11.3, seed * 7.9)); h = np.empty((n, n))
    for j, y in enumerate(at):
        for i, x in enumerate(at):
            p = Vector((x / wide, y / wide, 0)) + off
            h[j, i] = noise.ridged_multi_fractal(p, 1, 2, 6, 1, 2) * .4 - .4 if ridges else noise.fractal(p, 1.3 - rough * .8, 2, 6)
    h *= height; cell = size / cells
    for _ in range(steps):  # what is steeper than 35 degrees slides down to the lower neighbour
        for axis in (0, 1):
            for way in (1, -1):
                d = h - np.roll(h, way, axis); d[(0 if way == 1 else -1,) if axis == 0 else (slice(None), 0 if way == 1 else -1)] = 0
                move = np.clip(d - cell * .7, 0, None) * .25; h -= move; h += np.roll(move, -way, axis)
    x, y = np.meshgrid(at, at)
    for a, b, r in level:
        d = np.hypot(x - a, y - b); k = np.clip((d - r) / (r * .8), 0, 1); k = k * k * (3 - 2 * k); h = h * k + h[d <= max(r, cell)].mean() * (1 - k)
    me = bpy.data.meshes.new(name); i = np.arange(n * n).reshape(n, n); faces = np.stack([i[:-1, :-1], i[:-1, 1:], i[1:, 1:], i[1:, :-1]], -1).reshape(-1, 4)
    me.from_pydata(np.stack([x, y, h], -1).reshape(-1, 3).tolist(), [], faces.tolist()); me.shade_smooth()
    o = bpy.data.objects.new(name, me); bpy.context.scene.collection.objects.link(o)
    if mat: me.materials.append(mat)
    slope = np.degrees(np.arctan(np.hypot(*np.gradient(h, cell)))); print("LAND %s: height %.1f to %.1f, a point every %.2f m, %d%% can be walked (under 35 degrees)" % (name, h.min(), h.max(), cell, (slope < 35).mean() * 100)); return o

def heights(o, path):
    """The same land as a grey picture of 16 bits, for the terrain of an engine. Gives the lowest point and the range in metres."""
    n = round(math.sqrt(len(o.data.vertices))); z = np.empty(n * n * 3, np.float32); o.data.vertices.foreach_get("co", z); z = z.reshape(n, n, 3)[::-1, :, 2]; low, span = float(z.min()), float(np.ptp(z))
    rows = np.zeros((n, n * 2 + 1), np.uint8); rows[:, 1:] = ((z - low) / max(span, 1e-9) * 65535).round().astype(">u2").view(np.uint8).reshape(n, -1)
    part = lambda k, d: struct.pack(">I", len(d)) + k + d + struct.pack(">I", zlib.crc32(k + d))
    with open(os.path.abspath(path), "wb") as f: f.write(b"\x89PNG\r\n\x1a\n" + part(b"IHDR", struct.pack(">2I5B", n, n, 16, 0, 0, 0, 0)) + part(b"IDAT", zlib.compress(rows.tobytes())) + part(b"IEND", b""))
    print("HEIGHTS %s: %d x %d, black is %.3f m, white %.3f m" % (path, n, n, low, low + span)); return low, span

def pieces(objs, grid=.5, tol=1e-4):
    """Do the pieces of a set end on the grid, with the origin in the corner, and do the ends of two pieces have the same outline?"""
    bad, ends = [], {}
    for o in objs:
        p = seen(o) - np.array(o.matrix_world.translation); lo, hi = p.min(0), p.max(0)
        for k in (0, 1):
            size = hi[k] - lo[k]
            if size > grid / 2 and abs(size / grid - round(size / grid)) * grid > tol: bad.append("%s is %.4f long in %s" % (o.name, size, "XY"[k]))
            if size > grid / 2 and abs(lo[k]) > tol: bad.append("%s starts at %.4f in %s" % (o.name, lo[k], "XY"[k]))
        for side, x in (("left", lo[0]), ("right", hi[0])): ends.setdefault(tuple(sorted({(round(float(q[1]), 3), round(float(q[2]), 3)) for q in p if abs(q[0] - x) < tol})), []).append("%s %s" % (o.name, side))
    print("PIECES: %s; ends that match: %s" % ("; ".join(bad) or "all on the grid", " | ".join(", ".join(v) for v in ends.values()))); return bad
```

- **Land.** `wide` is the distance of hills, `rough` what lies on them. Choose the points for the engine: Unity wants 2^n + 1 to a side (513, 1025), so `cells` is 512 or 1024. Keep paths and building places flat with `level`, and colour by slope and height with `paint()`: rock where `n.z` is under 0.8, green below, snow above. Look at it from the height of the eye, not from the sky.
- **Strew in layers**: the few large ones, middle ones round them, small ones in clumps near these. Leave empty places. What grows stands upright, what lies leans with the ground.
- **Sets.** One grid for all, the origin in the same corner, the same profile where pieces meet; `pieces()` checks it. Then put twelve together, one turned by 90 degrees, and look along the joints; trim as a piece of its own hides them.
- When an engine should scatter, give it three good single pieces and no scattered field; for its terrain `heights()` and the two numbers it prints.

## 12. Rigs and motion

```python
# rig.py: bones, weights and clips.
import bpy, math
from mathutils import Euler, Vector

def rig(name, bones, coll=None):
    """bones: {"spine": (head, tail, parent or None), ...} in metres, parents first."""
    data = bpy.data.armatures.new(name); arm = bpy.data.objects.new(name, data)
    (coll or bpy.context.scene.collection).objects.link(arm)
    bpy.context.view_layer.objects.active = arm
    bpy.ops.object.mode_set(mode="EDIT")
    for key, (head, tail, parent) in bones.items():
        b = data.edit_bones.new(key); b.head, b.tail = head, tail
        if parent: b.parent = data.edit_bones[parent]
    bpy.ops.object.mode_set(mode="OBJECT")
    return arm

def hold(o, bone):
    """All of this part follows one bone. Call it before the parts are joined."""
    o.vertex_groups.clear(); o.vertex_groups.new(name=bone).add(range(len(o.data.vertices)), 1.0, "REPLACE")
    return o

def bind(o, arm, auto=False):
    """Hang a mesh on its bones: by the groups of hold(), or with auto by distance, for one smooth skin."""
    for x in bpy.context.view_layer.objects: x.select_set(x in (o, arm))
    bpy.context.view_layer.objects.active = arm
    bpy.ops.object.parent_set(type="ARMATURE_AUTO" if auto else "ARMATURE_NAME")
    bpy.context.view_layer.objects.active = o
    if auto:
        bpy.ops.object.vertex_group_limit_total(group_select_mode="ALL", limit=4)  # engines read four
        bpy.ops.object.vertex_group_normalize_all(group_select_mode="ALL", lock_active=False)
    bare = [v.index for v in o.data.vertices if sum(g.weight for g in v.groups) < .01]
    print("BIND %s: %d groups, %d points without weight" % (o.name, len(o.vertex_groups), len(bare)), bare[:9] or "")
    return o

def share(o, arm, rule, stiff=False):
    """Weights by a rule instead of by distance: rule(point) -> {bone: weight}, built from step() and chain(). It goes the same for a body and everything
    worn on it. stiff: buttons, buckles, badges take the weights of their middle as a whole, and do not bend."""
    o.vertex_groups.clear(); mw = o.matrix_world; n = len(o.data.vertices); all_ = rule(sum((mw @ v.co for v in o.data.vertices), Vector()) / n) if stiff else None; used = set()
    for v in o.data.vertices:
        w = sorted(((x, b) for b, x in (all_ or rule(mw @ v.co)).items() if x > .003), reverse=True)[:4]; t = sum(x for x, _ in w); assert w, "no bone for the point %s" % tuple(mw @ v.co)
        for x, b in w: used.add(b); (o.vertex_groups.get(b) or o.vertex_groups.new(name=b)).add((v.index,), x / t, "REPLACE")
    lost = used - {b.name for b in arm.data.bones}; assert not lost, "no such bones: %s" % lost
    for m in [m for m in o.modifiers if m.type == "ARMATURE"]: o.modifiers.remove(m)
    o.modifiers.new("Armature", "ARMATURE").object = arm; o.parent = arm; o.matrix_parent_inverse = arm.matrix_world.inverted(); return o

def chain(arm, bones, soft=.35):
    """A rule for share(): along a row of bones, each holds its own stretch, and round each joint two share, over soft of the shorter bone."""
    b = [arm.data.bones[k] for k in bones]
    def rule(p):
        w = [1.0]
        for x, y in zip(b, b[1:]):
            at = y.head_local; way = ((at - x.head_local).normalized() + (y.tail_local - at).normalized()).normalized(); r = soft * min(x.length, y.length); t = max(0, min(1, (p - at).dot(way) / (2 * r) + .5)); t = t * t * (3 - 2 * t); w = w[:-1] + [w[-1] * (1 - t), w[-1] * t]
        return dict(zip(bones, w))
    return rule

def machine(name, parts, joints, join, coll=None):
    """Something of stiff parts that turn and slide. parts: {bone: [objects]}, "base" is what stands. joints: {bone: (point, axis, parent or None)}; each bone lies along
    its axis, so that turning about and sliding along its own Y is all it ever does. join comes from assetkit. Gives (armature, mesh)."""
    arm = rig(name + "_rig", {"base": ((0, 0, 0), (0, 0, .1), None), **{b: (p, Vector(p) + Vector(a).normalized() * .1, up or "base") for b, (p, a, up) in joints.items()}}, coll)
    o = join(name, *[hold(x, b) for b, xs in parts.items() for x in xs]); bind(o, arm); return arm, o

def work(arm, name, seconds, moves, fps=30, ease="BEZIER"):
    """A clip of a machine: {bone: {"turn": [(second, degrees)], "slide": [(second, metres)], "size": [(second, factor)]}}, about and along its axis. ease "LINEAR" for what
    runs round for ever. A size never reaches 0: that breaks the light, .001 does."""
    bpy.context.scene.render.fps = fps; show(arm, None); act = bpy.data.actions.new(name); act.use_fake_user = True; arm.animation_data_create().action = act
    for pb in arm.pose.bones:
        pb.rotation_mode = "XYZ"; m = moves.get(pb.name, {})
        for t, a in m.get("turn", [(0, 0)]): pb.rotation_euler = (0, math.radians(a), 0); pb.keyframe_insert("rotation_euler", frame=t * fps)
        for t, d in m.get("slide", [(0, 0)]): pb.location = (0, d, 0); pb.keyframe_insert("location", frame=t * fps)
        for t, k in m.get("size", [(0, 1)]): pb.scale = (max(k, .001),) * 3; pb.keyframe_insert("scale", frame=t * fps)
    for k in act.fcurves if hasattr(act, "fcurves") else [k for l in act.layers for s in l.strips for b in s.channelbags for k in b.fcurves]:
        for p in k.keyframe_points: p.interpolation = ease
    act.use_frame_range = True; act.frame_start, act.frame_end = 0, round(seconds * fps); stash(arm, act, 0); return act

def clip(arm, name, frames, fps=30):
    """One action. frames: {frame: {bone: (x, y, z) degrees, or (degrees, (x, y, z) metres)}} about the axes of the
    WORLD at rest, so nobody has to know the roll of a bone. A bone that a frame does not name is on its way to its
    next key. For a loop the last frame equals the first."""
    bpy.context.scene.render.fps = fps
    act = bpy.data.actions.new(name); act.use_fake_user = True
    arm.animation_data_create(); arm.animation_data.action = act
    last, first = {}, min(frames)
    for f in sorted(frames):
        for key in [b.name for b in arm.pose.bones] if f == first else frames[f]:  # all at the start: a bone without a key keeps the pose of the clip before
            turn = frames[f].get(key, (0, 0, 0)); turn, move = turn if hasattr(turn[0], "__len__") else (turn, (0, 0, 0))
            pb = arm.pose.bones[key]; pb.rotation_mode = "QUATERNION"
            rest = pb.bone.matrix_local.to_quaternion()
            q = rest.inverted() @ Euler([math.radians(a) for a in turn]).to_quaternion() @ rest
            if key in last: q.make_compatible(last[key])
            last[key] = pb.rotation_quaternion = q; pb.location = rest.inverted() @ Vector(move)
            pb.keyframe_insert("rotation_quaternion", frame=f); pb.keyframe_insert("location", frame=f)
    stash(arm, act, first); return act

def stash(arm, act, first=0):
    """Give the clip a track of its own, so that all of them are exported, and go back to rest."""
    track = arm.animation_data.nla_tracks.new(); track.name = act.name; track.strips.new(act.name, int(first), act); track.mute = True; show(arm, None)

def show(arm, act, frame=0):
    """Pose the rig as in one frame of a clip, to look at it. act None is the rest pose."""
    arm.animation_data_create().action = act
    if act and hasattr(arm.animation_data, "action_slot"): arm.animation_data.action_slot = act.slots[0]
    if not act:
        for pb in arm.pose.bones: pb.matrix_basis.identity()
    bpy.context.scene.frame_set(frame); bpy.context.view_layer.update()
```

**Weights by a rule.** `bind(auto=True)` guesses by distance. That fails where things lie close together (legs, fingers, a chin above a collar) and differs between a body and what is worn on it. Say it yourself where it matters: `share(o, arm, chain(arm, ["hips", "chest", "head"]))` for everything that lies along a row of bones, and combine with `step()`:

```python
def trunk_and_arms(p):  # the same function for skin, shirt and straps, so that they can never part
    side = "L" if p.x > 0 else "R"; arm_ = step(.13, .21, abs(p.x)) * step(1.15, 1.25, p.z)
    w = {b: x * (1 - arm_) for b, x in chain(rig_, ["hips", "chest", "head"])(p).items()}; w.update({b: x * arm_ for b, x in chain(rig_, ["upper_" + side, "fore_" + side])(p).items()}); return w
```

Buttons, buckles and badges get `stiff=True` with the same rule: they ride along and keep their form. Eyes, teeth, helmets and tools belong to one bone: `hold()`.

**Machines**: doors, lids, levers, wheels, drawers, gauges, in one mesh that every engine plays. Each bone lies along its axis:

```python
steel, dark = mat("steel", "8C949C", .4, 1), mat("dark", "2A2D31", .6)
case, lid = box("case", (.4, .3, .2), dark, .01), place(box("lid", (.4, .3, .03), steel, .008), (0, 0, .202)); grip = place(tube("grip", curve([(-.05, 0, 0), (-.04, 0, .03), (.04, 0, .03), (.05, 0, 0)]), .006, 8, steel), (0, -.155, .215), (90, 0, 0))
chest_, mesh_ = machine("chest", {"base": [case], "lid": [lid, grip]}, {"lid": ((0, .15, .2), (1, 0, 0), None)}, join)
work(chest_, "open", .5, {"lid": {"turn": [(0, 0), (.35, -112), (.5, -105)]}})
```

Turning about the axis goes by the right hand: thumb along the axis, fingers show the way. A gauge or a filling level is a clip of one second that the engine sets to a place, 0 empty and 1 full. What grows or vanishes uses `size`. What breaks off falls in an arc: z = z0 + v t - 4.9 t², one small hop, rest.


- **Joints decide.** A bone begins where the real joint turns: the elbow lies near the back of the arm, the hip inside the body. Give knees and elbows a slight bend at rest. Bones end in `_L` and `_R` (or `.L`, `.R`), and the root carries everything.
- **Hard parts** (machines, dolls, low poly figures): `hold(part, "fore_L")` for each part, `join`, `bind`. Nothing can go wrong. **One skin**: `bind(auto=True)`. When it reports points without weight, the mesh has loose parts or inner faces: fuse it again.
- **Signs** for what looks along -Y: +x tips forward and swings a hanging leg back, -x swings it forward; +z turns to its left. Look at one clear pose before you write a clip.
- A **walk** has four poses for each step: contact (legs widest apart, body low), down, passing (one leg straight below, body highest), up. Arms swing against the legs, hips and chest turn against each other by 5 to 8 degrees. Animals trot with diagonal legs together.
- **Life**: a small move the other way before a big one, fast into the hit and slow out of it, head and tail 2 to 4 frames after the body, breathing of 1 to 2 degrees.
- Stay in place for games; the engine moves the figure. Its speed is the length of two steps divided by the duration of the loop, otherwise the feet slide. Tell the user this speed.
- Look at every clip with `show(arm, clip, frame)` and `look(...)` in two or three frames, from the side and the front. A walk is judged from the side: `sprites([o], "walk.png", ways=(90,), tilt=0, size=256, clip="walk", frames=range(0, 30, 5))`. For pictures of the figure itself: `arm.data.pose_position = "REST"`, then `"POSE"` again.
- Doors, wheels and lids need no bones: an object of its own with `pivot()` at the hinge, which the engine turns. Faces use shape keys: `o.shape_key_add(name="Basis")`, then a key for each expression with its points moved in `key.data[i].co`; apply modifiers before.

**A ready skeleton for a person** is Rigify, which comes with Blender: `bpy.ops.preferences.addon_enable(module="rigify")`, `bpy.ops.object.armature_basic_human_metarig_add()`, move its bones in edit mode into the joints of the mesh (scaling alone does not do it: check ankles, knees, hips, shoulders and wrists from the front and the side), then `bpy.ops.pose.rigify_generate()`. Animate the controls of the new rig. Only the bones that begin with `DEF-` carry the skin; those are what an engine gets.

```python
# motion.py: test a rig, judge a clip, carry motion from one skeleton to another, and let things fall.
import bpy, math
import numpy as np
from mathutils import Matrix, Quaternion, Vector
from deliver import seen
from rig import show

def stress(arm, o, angle=60):
    """Bend every joint both ways about two axes and measure the skin. Gives the worst pose, for bend()."""
    show(arm, None); rest = seen(o); ends = np.array([e.vertices[:] for e in o.data.edges]); long = lambda p: np.linalg.norm(p[ends[:, 0]] - p[ends[:, 1]], axis=1)
    base, rows = np.maximum(long(rest), 1e-6), []
    for pb in arm.pose.bones:
        if not pb.bone.use_deform: continue
        pb.rotation_mode, worst, moved = "QUATERNION", (1, 0, 0), 0
        for axis in ((1, 0, 0), (0, 0, 1)):
            for a in (-angle, angle):
                pb.rotation_quaternion = Quaternion(axis, math.radians(a)); bpy.context.view_layer.update(); p = seen(o)
                r = long(p) / base; moved = max(moved, np.abs(p - rest).max()); bad = float(np.percentile(np.maximum(r, 1 / np.maximum(r, 1e-3)), 99.5))
                if bad > worst[0]: worst = (bad, axis, a)
        pb.rotation_quaternion = (1, 0, 0, 0); rows.append((worst[0], pb.name, worst[1], worst[2], moved))
    bpy.context.view_layer.update(); rows.sort(reverse=True)
    print("STRESS %s: edges stretched or squeezed most at %s; bones that move nothing: %s" % (o.name, ", ".join("%s %.1f times" % (r[1], r[0]) for r in rows[:4]), ", ".join(r[1] for r in rows if r[4] < 1e-5) or "none"))
    return rows[0][1:4]

def bend(arm, bone, axis, angle):
    """Hold one joint bent, to look at it. show(arm, None) puts it back."""
    pb = arm.pose.bones[bone]; pb.rotation_mode = "QUATERNION"; pb.rotation_quaternion = Quaternion(axis, math.radians(angle)); bpy.context.view_layer.update()

def poses(arm, act, frames):
    """Where every bone is in the world, for each frame."""
    out = []
    for f in frames: show(arm, act, f); out.append({pb.name: arm.matrix_world @ pb.matrix for pb in arm.pose.bones})
    show(arm, None); return out

def seam(arm, act, root=None):
    """Does the clip go round without a jerk? Compares both ends, and whether the speed changes more at the seam than just beside it."""
    a, b = (int(x) for x in act.frame_range); p = poses(arm, act, (a, a + 1, a + 2, b - 2, b - 1, b)); jump, kink = (0, ""), (0, "")
    for k in p[0]:
        if k == root: continue
        q = [m[k].to_quaternion() for m in p]; d = math.degrees(q[0].rotation_difference(q[5]).angle); jump = max(jump, (min(d, 360 - d), k))
        speed = [(q[y] @ q[x].inverted()).to_exponential_map() for x, y in ((3, 4), (4, 5), (0, 1), (1, 2))]; before, at, after = (math.degrees((y - x).length) for x, y in zip(speed, speed[1:])); kink = max(kink, (at - max(before, after), k))
    good = jump[0] < 1 and kink[0] < 3; print("SEAM %s: %d frames; ends differ by %.1f degrees (%s), a jerk of %.1f degrees a frame (%s): %s" % (act.name, b - a, *jump, *kink, "goes round" if good else "JERKS")); return good

def pace(arm, act, feet, forward=(0, -1, 0), lift=.02):
    """The speed that fits a clip on the spot: how fast each foot goes back while it is down, and how evenly. Uneven means it slides."""
    a, b = (int(x) for x in act.frame_range); p, fps, out = poses(arm, act, range(a, b + 1)), bpy.context.scene.render.fps, []
    for foot in feet:
        way = [m[foot].translation for m in p]; low = min(w.z for w in way)
        v = [s for x, y in zip(way, way[1:]) for s in [-(y - x).dot(Vector(forward)) * fps] if s > 0 and max(x.z, y.z) < low + lift]; out += v
        print("PACE %s %s: down for %d of %d frames, %.2f to %.2f m/s" % (act.name, foot, len(v), b - a, min(v or [0]), max(v or [0])))
    return sum(out) / max(len(out), 1)

def carry(source, act, target, pairs, name=None, root=None):
    """The motion of one skeleton for another. pairs: {bone of target: bone of source}. What is carried is the turn away from
    rest, so both must rest alike and look the same way. root: the bone of target that also moves."""
    a, b = (int(x) for x in act.frame_range); order = [pb for pb in target.pose.bones if pb.name in pairs]
    rest = {pb.name: ((source.matrix_world @ source.data.bones[pairs[pb.name]].matrix_local).to_quaternion(), (target.matrix_world @ pb.bone.matrix_local).to_quaternion()) for pb in order}
    tall = lambda arm, k: (arm.matrix_world @ arm.data.bones[k].head_local).z
    size = tall(target, root) / max(tall(source, pairs[root]), 1e-6) if root else 1
    frames = poses(source, act, range(a, b + 1)); new = bpy.data.actions.new(name or act.name + "_" + target.name); new.use_fake_user = True
    show(target, None); target.animation_data_create().action = new; last, home = {}, target.matrix_world.to_quaternion().inverted()
    for f, now in enumerate(frames, a):
        for pb in order:
            pb.rotation_mode = "QUATERNION"; src, tgt = rest[pb.name]
            want = home @ (now[pairs[pb.name]].to_quaternion() @ src.inverted() @ tgt)
            above = pb.parent.matrix.to_quaternion() @ pb.parent.bone.matrix_local.to_quaternion().inverted() if pb.parent else Quaternion()
            q = (above @ pb.bone.matrix_local.to_quaternion()).inverted() @ want
            if pb.name in last: q.make_compatible(last[pb.name])
            last[pb.name] = pb.rotation_quaternion = q; pb.keyframe_insert("rotation_quaternion", frame=f)
            if pb.name == root:
                go = now[pairs[root]].translation - source.matrix_world @ source.data.bones[pairs[root]].head_local
                pb.location = pb.bone.matrix_local.to_quaternion().inverted() @ (home @ go * size); pb.keyframe_insert("location", frame=f)
            bpy.context.view_layer.update()
    show(target, None); print("CARRY %s: %d bones, %d frames; left out: %s" % (new.name, len(order), len(frames), ", ".join(pb.name for pb in target.pose.bones if pb.name not in pairs) or "none"))
    return new

def curves(act):
    """The curves of a clip in every version: for k in curves(act): for p in k.keyframe_points: p.interpolation = "LINEAR"."""
    return list(act.fcurves) if hasattr(act, "fcurves") else [k for l in act.layers for s in l.strips for b in s.channelbags for k in b.fcurves]

def set_(arm, pb, turn, above, f, last):
    """Key a bone so that it has this turn in the world, when its parent has the turn above."""
    rest = (pb.parent.bone.matrix_local.inverted() @ pb.bone.matrix_local if pb.parent else pb.bone.matrix_local).to_quaternion(); q = (above @ rest).inverted() @ turn
    if pb.name in last: q.make_compatible(last[pb.name])
    last[pb.name] = pb.rotation_quaternion = q; pb.keyframe_insert("rotation_quaternion", frame=f)

def trail(arm, act, chain, stiff=.2, damp=.3, weight=.3, loop=True):
    """Tails, ears, ropes, flaps, long hair: a chain of bones, first to last, swings after whatever the clip does with its parent, and
    becomes keys. stiff: 0.1 a rope, 0.2 a tail, 0.4 an antenna. weight: how much it hangs. loop: the end fits the beginning. Says when it whips."""
    a, b = (int(x) for x in act.frame_range); pbs = [arm.pose.bones[k] for k in chain]; mw = arm.matrix_world; g = Vector((0, 0, -9.81 * weight / bpy.context.scene.render.fps ** 2)); base = {}; x = v = None; last = {}; wild = 0
    for f in range(a, b + 1): show(arm, act, f); base[f] = [(mw @ pb.head, mw @ pb.tail, (mw @ pb.matrix).to_quaternion()) for pb in pbs], (mw @ pbs[0].parent.matrix).to_quaternion() if pbs[0].parent else mw.to_quaternion()
    for go in range(4 if loop else 1):
        for f in range(a + (1 if loop else 0), b + 1):
            bones, above = base[f]; x = x or [p[1].copy() for p in bones]; v = v or [Vector() for _ in bones]; head, bent, out = bones[0][0], Quaternion(), []
            for i, (h, t, q) in enumerate(bones):
                rest = t - h; v[i] = v[i] * (1 - damp) + (head + bent @ rest - x[i]) * stiff + g; to = (x[i] + v[i] - head).normalized() * rest.length + head; new = to - x[i]; wild = max(wild, (new - v[i]).length / rest.length) if go or not loop else 0; v[i], x[i] = new, to
                bent = rest.rotation_difference(to - head); head = to; out.append(bent @ q)
            if go == 3 or not loop:
                for at in (a, b) if loop and f == b else (f,):
                    up_ = base[at][1]; arm.animation_data.action = act
                    for pb, q in zip(pbs, out): set_(arm, pb, q, up_, at, last if at == f else {}); up_ = q
    show(arm, None); print("TRAIL %s: %s" % (act.name, "calm" if wild < .5 else "WHIPS: more damp or stiff, or a calmer parent"))

def reach(arm, act, upper, lower, places, pole=(0, -1, 0), flat=None):
    """Bring the end of two bones (ankle, wrist) to given points of the world: a foot that stays where it is, hands on a wheel.
    places: {frame: point}, one for each frame that must hold. pole: where knee or elbow points. flat: the foot or hand, which keeps its turn."""
    mw, last = arm.matrix_world, {}; u, l = arm.pose.bones[upper], arm.pose.bones[lower]; turn = lambda pb: (mw @ pb.matrix).to_quaternion(); far = 0
    for f, goal in sorted(places.items()):
        show(arm, act, f); A, B, C, T = mw @ u.head, mw @ u.tail, mw @ l.tail, Vector(goal); m, n = (B - A).length, (C - B).length; way = T - A; d = min(max(way.length, abs(m - n) + 1e-4), (m + n) * .9999); far = max(far, way.length - d); way.normalize()
        side = Vector(pole) - way * way.dot(Vector(pole)); k = (m * m - n * n + d * d) / (2 * d); knee = A + way * k + side.normalized() * math.sqrt(max(m * m - k * k, 0)); end = A + way * d
        tu = (B - A).rotation_difference(knee - A) @ turn(u); tl = (C - B).rotation_difference(end - knee) @ turn(l); above = turn(u.parent) if u.parent else mw.to_quaternion(); tf = turn(arm.pose.bones[flat]) if flat else None
        set_(arm, u, tu, above, f, last); set_(arm, l, tl, tu, f, last)
        if flat: set_(arm, arm.pose.bones[flat], tf, tl, f, last)
    show(arm, None); print("REACH %s: %d frames%s" % (lower, len(places), ", TOO FAR by %.3f m" % far if far > .001 else ""))

def plain(*objs, frames):
    """Constraints and drivers of objects become plain keys, which a file can hold: plain(wheel, rod, frames=(1, 31))."""
    sc = bpy.context.scene; way = {}
    for f in range(*frames): sc.frame_set(f); way[f] = [o.matrix_local.copy() for o in objs]
    for i, o in enumerate(objs):
        for c in list(o.constraints): o.constraints.remove(c)
        for d in list(o.animation_data.drivers) if o.animation_data else (): o.driver_remove(d.data_path, d.array_index)
        o.rotation_mode, last = "QUATERNION", None
        for f, m in ((f, w[i]) for f, w in way.items()):
            o.matrix_basis = o.matrix_parent_inverse.inverted() @ m if o.parent else m
            if last: o.rotation_quaternion.make_compatible(last)
            last = o.rotation_quaternion.copy()
            for k in ("location", "rotation_quaternion", "scale"): o.keyframe_insert(k, frame=f)

def fall(objs, ground, frames=120, keys=False, shape="CONVEX_HULL", bounce=.1):
    """Let things drop and come to rest as they would: heaps, scattered things, a collapse. keys: keep the motion."""
    sc = bpy.context.scene
    if not sc.rigidbody_world: bpy.ops.rigidbody.world_add()
    w = sc.rigidbody_world; w.point_cache.frame_start, w.point_cache.frame_end, w.substeps_per_frame = 1, frames, 20
    for o in [*objs, *ground]:
        with bpy.context.temp_override(object=o, active_object=o, selected_objects=[o]): bpy.ops.rigidbody.object_add(type="ACTIVE" if o in objs else "PASSIVE")
        o.rigid_body.collision_shape = shape if o in objs else "MESH"; o.rigid_body.restitution, o.rigid_body.friction = bounce, .6
        o.rigid_body.use_margin, o.rigid_body.collision_margin = True, .001
        o.rigid_body.mass = max(.01, math.prod(o.dimensions) * 500) if o in objs else 1
    path = {o: [] for o in objs}
    for f in range(1, frames + 1):
        sc.frame_set(f)
        for o in objs: path[o].append(o.matrix_world.copy())
    for o in [*objs, *ground]:
        with bpy.context.temp_override(object=o, active_object=o, selected_objects=[o]): bpy.ops.rigidbody.object_remove()
    sc.frame_set(1)
    for o, way in path.items():
        o.rotation_mode = "QUATERNION"; o.matrix_world = way[-1]
        for f, m in enumerate(way, 1) if keys else (): o.location, o.rotation_quaternion = m.translation, m.to_quaternion(); o.keyframe_insert("location", frame=f); o.keyframe_insert("rotation_quaternion", frame=f)
    bpy.context.view_layer.update(); floor = min(seen(o)[:, 2].min() for o in ground); lost = sum(o.location.z < floor for o in objs); still = max((p[-1].translation - p[-2].translation).length for p in path.values())
    print("FALL: %d things, %d fell past the ground, %s after %d frames" % (len(objs), lost, "at rest" if still < 1e-3 else "STILL MOVING", frames))

def drape(o, over, frames=60, pin=None, stiff=15, weight=.3, thick=.003):
    """Cloth falls over things and stays so. pin: a vertex group that is held. Needs an even, fine mesh."""
    sc = bpy.context.scene
    for c in over: c.modifiers.new("hit", "COLLISION"); c.collision.thickness_outer = thick
    m = o.modifiers.new("cloth", "CLOTH"); s, h = m.settings, m.collision_settings
    s.quality, s.mass, s.tension_stiffness, s.compression_stiffness, s.bending_stiffness = 8, weight, stiff, stiff, stiff / 30
    h.distance_min, h.use_self_collision, h.self_distance_min, m.point_cache.frame_start, m.point_cache.frame_end = thick, True, thick, 1, frames
    if pin: s.vertex_group_mass = pin
    for f in range(1, frames + 1): sc.frame_set(f)
    graph = bpy.context.evaluated_depsgraph_get(); new = bpy.data.meshes.new_from_object(o.evaluated_get(graph), preserve_all_data_layers=True, depsgraph=graph)
    o.modifiers.remove(m); o.data = new
    for c in over: c.modifiers.remove(c.modifiers["hit"])
    sc.frame_set(1); print("DRAPE %s: lowest %.3f" % (o.name, seen(o)[:, 2].min())); return o
```

- **Test a rig before the first clip.** `bend(arm, *stress(arm, o))`, then `look()`. Edges that double in length at a bend are normal at the outside of an elbow; more than three times means wrong weights or too few rings. Typical places: shoulders with raised arms (spread the weight over collar bone and upper arm), the hip with a raised knee, the twist of the forearm (a second bone that turns half).
- **A clip on the spot**: `seam()` for the loop, `pace()` for the speed the engine must give it. When the two speeds of `pace` lie far apart, the feet slide: make the planted foot move evenly (linear keys while it is down).
- **Motion from elsewhere**: `carry(source, action, target, {"upper_L": "LeftArm", ...}, root="hips")`. Bring both into the same rest pose first, T or A, or add the difference. Afterwards look at hands and feet: other proportions leave errors.
- **Constraints and controls** do not go into a file. Bake them: `bpy.ops.nla.bake(frame_start=a, frame_end=b, only_selected=False, visual_keying=True, clear_constraints=True, bake_types={"POSE"})` on a copy, with the rig as the active, selected object. For objects `plain()` below does it.
- **Travel** is either in the clip, on a root bone at the feet, or in the engine, never half in each.
- **What swings after**: `trail(arm, clip, ["tail1", "tail2", "tail3"])` for tails, ears, hair, ropes, flaps and antennas. Make the clip without them, then let them follow. **What holds on**: `reach(arm, clip, "thigh_L", "shin_L", {f: spot for f in range(1, 13)}, flat="foot_L")` keeps a foot where it is, and with a place that moves, a hand on a wheel.
- `curves(clip)` gives the curves in every version: `p.interpolation = "LINEAR"` for what turns evenly (wheels, propellers, turntables), `"CONSTANT"` for a stepped look, `"BEZIER"` for the rest.

**Clips from places.** Angles are hard to guess, places are not: the hand is at the hip, the foot is on the ground, the box is before the chest. `clip()` is for simple things; for figures take this:

```python
# play.py: clips from poses that say where hands and feet are, and from functions of time.
import bpy, math
from assetkit import line, step
from mathutils import Euler, Matrix, Vector
from rig import show, stash

def play(arm, name, seconds, parts, limbs=None, loop=False, late=None, marks=None, fps=30):
    """parts: {part: [(second, pose), ...]} or {part: function of the second}, or whole poses [(second, {part: pose}), ...]. The pose of a bone:
      {"turn": (x, y, z) degrees as in clip(), "move": (out, up, forward) metres}
    limbs: {"arm_L": (upper, lower, hand, bone it goes with), "leg_L": (thigh, shin, foot, None)}; None: it stays on the ground. The pose of a limb:
      {"at": (out, up, forward) of wrist or ankle, measured from the ground under the figure, or "by": the same as a change from rest,
       "bend": where elbow or knee points, "along": where the hand points, "twist": degrees about that, or "turn": the hand or foot turned from rest,
       "fixed": 1 when the place is one of the world (something on the floor or a wall), 0 (as if left out) when it goes along with the bone}
    out leads away from the middle on its own side and turns are mirrored, so the same numbers do for left and right. late: {part: seconds it drags behind}.
    marks: {second: name}, for steps, hits and sounds."""
    if isinstance(parts, (list, tuple)): parts = {k: [(t, p[k]) for t, p in parts if k in p] for k in dict.fromkeys(k for _, p in parts for k in p)}
    sc = bpy.context.scene; sc.render.fps = fps; n = max(1, round(seconds * fps)); limbs = limbs or {}; rest = {b.name: b.matrix_local.copy() for b in arm.data.bones}; up = {b.name: b.parent and b.parent.name for b in arm.data.bones}; end = {b.name: b.tail_local.copy() for b in arm.data.bones}
    lost = [k for k in parts if k not in rest and k not in limbs]; assert not lost, "no such bone or limb: %s" % lost
    tracks = {k: track(p, seconds, loop, (late or {}).get(k, 0)) for k, p in parts.items()}; of = {limbs[k][0]: k for k in tracks if k in limbs}; skip = {b for k in of.values() for b in limbs[k][1:3]}
    mid = lambda b: -1 if rest[b].translation.x < -1e-4 else 1
    way = lambda v, s: Vector((v[0] * s, -v[2], v[1])); spin = lambda v, s: Euler((math.radians(v[0]), math.radians(v[1] * s), math.radians(v[2] * s))).to_matrix()
    act = bpy.data.actions.new(name); act.use_fake_user = True; arm.animation_data_create().action = act; far, low, last = {}, {}, {}
    for f in range(n + 1):
        t = 0 if loop and f == n else f / fps * (seconds * fps / n); now = {k: g(t) for k, g in tracks.items()}; P = {}
        free = lambda b: P[up[b]] @ rest[up[b]].inverted() @ rest[b] if up[b] else rest[b].copy()
        for b in rest:  # parents come first
            if b in skip and b in P: continue
            P[b] = free(b); p = now.get(b, {}); s = mid(b)
            if b in of:
                k = of[b]; p = now[k]; u, l, h, base = limbs[k]; go = P[base] @ rest[base].inverted() if base else Matrix(); A = P[u].translation; r0 = rest[h].translation if h else end[l]
                want = way(p["at"], s) if "at" in p else r0 + way(p.get("by", (0, 0, 0)), s); goal = (go @ want).lerp(want, p.get("fixed", (0,))[0]); a, c = (rest[l].translation - rest[u].translation).length, (r0 - rest[l].translation).length; v = goal - A; d = min(max(v.length, abs(a - c) + 1e-4), (a + c) * .999)
                far[k] = max(far.get(k, 0), v.length - d); v.normalize(); pole = go.to_3x3() @ way(p.get("bend", (0, 0, 1) if not base else (.3, -.4, -1)), s); pole = (pole - v * pole.dot(v)).normalized(); x = (a * a - c * c + d * d) / (2 * d); knee = A + v * x + pole * math.sqrt(max(0, a * a - x * x)); tip = A + v * d
                D = P[u].to_3x3() @ rest[u].to_3x3().inverted()
                for b_, p0, p1, r1 in ((u, A, knee, rest[l].translation - rest[u].translation), (l, knee, tip, r0 - rest[l].translation)):
                    D = (D @ r1).rotation_difference(p1 - p0).to_matrix() @ D; P[b_] = Matrix.Translation(p0) @ (D @ rest[b_].to_3x3()).to_4x4()
                if h:
                    if "along" in p:
                        to = (go.to_3x3() @ way(p["along"], s)).normalized(); H = (D @ rest[h].to_3x3()).col[1].rotation_difference(to).to_matrix() @ D; w = math.radians(p["twist"][0] if "twist" in p else 0) * s
                        H = Matrix.Rotation(w, 3, to) @ H; P[l] = Matrix.Translation(knee) @ (Matrix.Rotation(w / 2, 3, (tip - knee).normalized()) @ D @ rest[l].to_3x3()).to_4x4()  # the forearm takes half of the twist
                    else: H = go.to_3x3() @ spin(p.get("turn", (0, 0, 0)), s) if "turn" in p or not base else D
                    P[h] = Matrix.Translation(tip) @ (H @ rest[h].to_3x3()).to_4x4()
                    if not base: low[k] = min(low.get(k, 9), min(P[h].translation.z - rest[h].translation.z, (P[h] @ rest[h].inverted() @ end[h]).z - end[h].z))
            elif p:
                turn = free(b).to_3x3() @ rest[b].to_3x3().inverted(); P[b] = Matrix.Translation(P[b].translation + turn @ way(p.get("move", (0, 0, 0)), s)) @ (turn @ spin(p.get("turn", (0, 0, 0)), s) @ rest[b].to_3x3()).to_4x4()
        for b, m in P.items():
            pb = arm.pose.bones[b]; pb.rotation_mode = "QUATERNION"; loc, q, _ = (free(b).inverted() @ m).decompose()
            if b in last: q.make_compatible(last[b][0])
            if f in (0, n) or b not in last or (q - last[b][0]).magnitude > 1e-6 or (loc - last[b][1]).length > 1e-6 or last[b][2] < f - 1:
                if b in last and last[b][2] < f - 1: put_(pb, last[b][0], last[b][1], f - 1)
                put_(pb, q, loc, f); last[b] = (q.copy(), loc.copy(), f)
    for s, what in (marks or {}).items(): act.pose_markers.new(what).frame = round(s * fps)
    stash(arm, act); print("PLAY %s: %d frames%s%s" % (name, n, "".join(", %s CANNOT REACH by %.0f mm" % (k, v * 1000) for k, v in far.items() if v > .002), "".join(", %s %.0f mm BELOW THE GROUND (%s)" % (k, -v * 1000, "its foot reaches %.2f before the ankle: stride(..., ball=%.2f)" % (((end[limbs[k][2]] - rest[limbs[k][2]].translation).xy.length,) * 2)) for k, v in low.items() if v < -.004)))
    return act

def put_(pb, q, loc, f):
    pb.rotation_quaternion, pb.location = q, loc; pb.keyframe_insert("rotation_quaternion", frame=f); pb.keyframe_insert("location", frame=f)

def track(part, seconds, loop, late=0.0):
    """Keys to a function of time. It passes each key, is calm at the turning points and never swings beyond them."""
    if callable(part): return lambda t: {k: v if hasattr(v, "__len__") else (v,) for k, v in part(t).items()}
    if isinstance(part, dict): part = [(0, part)]  # one pose, held all the time
    ways = {}
    for t, pose in sorted(part, key=lambda k: k[0]):
        for k, v in pose.items(): ways.setdefault(k, []).append((t, v if hasattr(v, "__len__") else (v,)))
    if loop:
        for w in ways.values():
            if w[-1][0] < seconds - 1e-6: w.append((w[0][0] + seconds, w[0][1]))
    ways = {k: line(w, loop) for k, w in ways.items()}; return lambda t: {k: g(t - late) for k, g in ways.items()}

def stride(long, lift=.06, down=.6, seconds=1.0, start=0.0, heel=15, toe=35, ball=.12):
    """The way of a foot in a walk or run, as a function for play(). On the ground it slides back evenly over long metres for the share down of the time, so the
    engine must move the figure at long / (down * seconds) metres a second. It lands on the heel and leaves over the ball, which lies ball metres
    before the ankle (take the tip of the foot when the toes have no bone).
    start .5 for the other foot. down .6 is a walk, .35 a run with both feet in the air. Lower the hips until play() no longer says that a leg cannot reach."""
    def at(t):
        s = (t / seconds + start) % 1; rise, sit = ball * math.sin(math.radians(toe)), .4 * ball * math.sin(math.radians(heel))
        if s < down: x = s / down; k = step(.55, 1.15, x) / step(.55, 1.15, 1); n = 1 - step(0, .2, x); return {"by": (0, rise * k + sit * n, long * (.5 - x)), "turn": (toe * k - heel * n, 0, 0)}
        x = (s - down) / (1 - down); v = long * (1 - down) / down; e = line([(0, 0), (1, 1)])(x); z = (2 * x ** 3 - 3 * x * x + 1) * -.5 * long - (x ** 3 - 2 * x * x + x) * v + e * .5 * long - (x ** 3 - x * x) * v  # leaves and lands at the speed of the ground
        return {"by": (0, rise * (1 - step(0, .7, x)) + sit * step(.5, 1, x) + lift * math.sin(math.pi * x) ** 1.5, z), "turn": (toe * (1 - step(.05, .75, x)) - heel * step(.5, 1, x), 0, 0)}
    return at

def held(spots, at, turn=(0, 0, 0)):
    """Several hands on one thing: spots {limb: (out, up, forward) from its middle}, at its middle (left, up, forward), turned by degrees. Gives {limb: {"at": ...}}."""
    m = Euler([math.radians(a) for a in turn]).to_matrix(); out = {}
    for k, v in spots.items(): s = -1 if k.endswith(("_R", ".R")) else 1; q = m @ Vector((v[0] * s, -v[2], v[1])); out[k] = {"at": ((at[0] + q.x) * s, at[1] + q.z, at[2] - q.y)}
    return out
```

```python
from play import *
# rig_ has hips, chest, head, upper_, fore_, hand_, thigh_, shin_, foot_ with _L and _R; legs 0.9 long, arms 0.52, shoulders at 1.38
LIMBS = {"arm_L": ("upper_L", "fore_L", "hand_L", "chest"), "arm_R": ("upper_R", "fore_R", "hand_R", "chest"), "leg_L": ("thigh_L", "shin_L", "foot_L", None), "leg_R": ("thigh_R", "shin_R", "foot_R", None)}
HANG = {"at": (.24, .9, .03), "along": (0, -1, .1), "twist": 60, "bend": (.3, 0, -1), "fixed": 0}
STAND = {"hips": {"move": (0, -.012, 0), "turn": (0, 0, 0)}, "chest": {"turn": (0, 0, 0)}, "head": {"turn": (0, 0, 0)}, "leg_L": {"by": (0, 0, 0)}, "leg_R": {"by": (0, 0, 0)}, "arm_L": HANG, "arm_R": HANG}
T = 1.0; w = lambda t: math.tau * t / T
arm_ = lambda s: lambda t: {**HANG, "at": (.24, .93, .03 - .18 * s * math.cos(w(t))), "along": (0, -1, .3 - .3 * s * math.cos(w(t)))}
walk = play(rig_, "walk", T, {"hips": lambda t: {"move": (0, -.045 - .015 * math.cos(2 * w(t)), 0), "turn": (3, 0, -5 * math.cos(w(t)))}, "chest": lambda t: {"turn": (2, 0, 9 * math.cos(w(t)))},
    "leg_L": stride(.56, .06, .6, T, ball=.17), "leg_R": stride(.56, .06, .6, T, .5, ball=.17), "arm_L": arm_(1), "arm_R": arm_(-1)}, LIMBS, loop=True, marks={0: "step", .5: "step"})
grab = lambda *at: {k: {**p, "along": (-.1, -.2, 1), "twist": 0, "bend": (1, -.6, -.3), "fixed": 1} for k, p in held({"arm_L": (.15, 0, 0), "arm_R": (.15, 0, 0)}, *at).items()}
LOW = {**STAND, "hips": {"move": (0, -.42, -.12), "turn": (35, 0, 0)}, "chest": {"turn": (20, 0, 0)}, "head": {"turn": (-25, 0, 0)}}
lift = play(rig_, "lift", 1.2, [(0, STAND), (.35, {**LOW, **grab((0, .55, .46))}), (.5, {**LOW, **grab((0, .55, .46))}), (.95, {**STAND, **grab((0, 1.14, .33), (-6, 0, 0))}), (1.2, {**STAND, **grab((0, 1.1, .33))})], LIMBS, late={"head": .05})
seam(rig_, walk); pace(rig_, walk, ("foot_L", "foot_R"))
```

- **Build a vocabulary.** `STAND`, `HANG`, `LOW`, `HOLD` are dictionaries; each new pose is an old one with a few words changed (`{**STAND, "head": ...}`). Twenty clips that start and end in the same few poses blend in the engine without a jump.
- **Measure, then type.** Print once where shoulders, wrists, hips and ankles are at rest and how long the limbs are. A hanging wrist is at shoulder height minus 0.9 of the arm. Lower the hips by 1 to 2 cm even for standing, so that no knee is ever locked; for a walk by 4 to 6, for a run 8 to 10.
- `play()` says which limb cannot reach. Never leave that: the joint snaps straight in that frame. Move the body toward the thing, as a person would, or bring the place nearer.
- **Keys for acts, functions for what goes round.** Breathing, walking, trembling, swimming, flying are sums of sines; the loop closes by itself when each goes round a whole number of times. Give the parts different phases: chest 0.1 later than hips, head against the chest so that it looks ahead.
- **The times of an act**: reach 0.12 to 0.2 s, hold 0.06 to 0.1 (the hand closes here), take away 0.2 to 0.3 with a little too much, settle 0.15. Throw: back 0.1 to 0.2, forward in 0.07, follow through 0.15. Landing: deepest after 0.09, slightly too high at 0.26, rest at 0.4. Pressing a button 0.25 there and 0.25 back.
- **Hands**: fingers are bones with `turn`; open .05, loose .3, round a handle .6 to .7, fist .9 of their full bend (about 70 degrees each joint). The index leads, the small one closes most. They close while the hand rests, not on the way.
- **Two hands on one thing** always come from `held()`, in every key: then the distance between them stays. No `late` for either.
- **Seen through the eyes** of the figure: a rig of its own with arms only, cut behind the shoulder, a camera with the angle of the game's, and places measured from the camera: (.18, -.22, .46) is where a hand carries something. Idle movement under 5 mm. Look through that camera and nothing else.
- **Clips that are laid over others** (looking about, nodding, recoil) move only the bones they need; tell the user that they are meant to be added.

**Gaits**, as the order in which feet come down, over one loop: walk of two legs 0, ½. Walk of four legs: left hind 0, left fore ¼, right hind ½, right fore ¾. Trot: diagonal pairs 0 and ½, in between all in the air when fast. Gallop: hind legs 0 and 0.1, fore legs 0.45 and 0.55, then gathered in the air. Six legs: three and three, 0 and ½. A foot is down for 60 % of a walk, 35 % of a run. The heavier, the slower and the longer on the ground.

**What makes a move read.** One clear idea for each pose, visible in the outline: turn the action to the side of the camera. Weight: the body is above the foot that carries, and the hips drop to the other side. The force goes from hip to chest to shoulder to hand, each 2 to 3 frames later. Hands and heads move in arcs; a straight line looks like a machine. Hold the strongest pose for 3 to 6 frames. An attack is a third wind-up, a few frames of blow, and half of it recovery; players must see the wind-up. Idle is not stillness: breath, weight from one foot to the other, a look.

**Things without bones.** Objects carry keys too, and so do lamps, cameras and materials. Machines move by rules:

```python
from assetkit import *
from motion import plain
start("machine"); m = mat("m", "8E9399", .4, 1.0); cart = box("cart", (.6, 1, .2), m); wheel = lathe("wheel", [(0, -.05), (.2, -.05), (.2, .05), (0, .05)], 24, m); place(wheel, rot=(0, 90, 0))
# A wheel turns by the way it goes: way / radius. The same for gears (turn * teeth / teeth, other way round) and for winches.
d = wheel.driver_add("rotation_euler", 0).driver; v = d.variables.new(); v.name, v.type = "y", "TRANSFORMS"; v.targets[0].id, v.targets[0].transform_type = cart, "LOC_Y"; d.expression = "y / 0.2"
# A gas spring, a piston, a strut: two parts, each on its own anchor, and each looks at the anchor of the other.
lid = box("lid", (.5, .02, .4), m); place(lid, (0, 0, .2)); rod, sleeve = box("rod", (.04, .04, .4), m), box("sleeve", (.06, .06, .3), m); foot, end = bpy.data.objects.new("foot", None), bpy.data.objects.new("end", None)
for o in (foot, end): bpy.context.scene.collection.objects.link(o)
foot.location = sleeve.location = (.3, .5, 0); end.parent = rod.parent = lid; end.location = rod.location = (.2, 0, .2)
for a, b in ((rod, foot), (sleeve, end)): c = a.constraints.new("DAMPED_TRACK"); c.target, c.track_axis = b, "TRACK_Z"  # never at each other: that is a circle
# Keys for an object, and then everything as plain keys for a file.
for f, x in ((1, 0), (30, -60)): lid.rotation_euler.x = math.radians(x); lid.keyframe_insert("rotation_euler", index=0, frame=f)
for f, y in ((1, 0), (30, -1.5)): cart.location.y = y; cart.keyframe_insert("location", index=1, frame=f)
plain(wheel, rod, sleeve, frames=(1, 31))
```

| Constraint | For |
|---|---|
| `IK` with `target`, `subtarget`, `pole_target`, `chain_count` | legs and arms the user pulls at the end |
| `DAMPED_TRACK`, `TRACK_TO` | looking somewhere: eyes, turrets, pistons, cameras |
| `COPY_ROTATION`, `COPY_TRANSFORMS` with `influence` | twist spread over two bones, things that are handed over |
| `CHILD_OF` | carried for a while: key its influence |
| `LIMIT_ROTATION`, `LIMIT_DISTANCE` | stops of hinges |
| `FOLLOW_PATH`, or the modifier `CURVE` | trains, belts, chains, cameras on rails |
| `STRETCH_TO` | muscles, rubber, cartoon limbs: engines rarely take it |

## 13. Faces and shapes

`keys.py` from section 9 makes shape keys. They need a mesh whose points no longer change in number or order.

- **Which way?** Jaw, eyes and lids that turn: bones. Lips, cheeks, brows: keys. Ask for the list the project or the tracking wants; the usual one for faces has 52 names (`jawOpen`, `eyeBlinkLeft`, `mouthSmileRight`), for speech 15 mouth shapes. A key with a name and no movement is worth nothing: check `points(k) - points(basis)`.
- Make one expression for both sides, then `split(o, "eyeBlink", "eyeBlinkLeft", "eyeBlinkRight")`. `flip` copies one side onto the other.
- A blink follows the ball of the eye: in the middle of its way the lid must not cut through. Lips meet without crossing, also from the side.
- Look at each at half and at full value, then in pairs: blink with squint, open mouth with smile. Where two together break, add a third with `both()`.
- **Joints that lose their volume**: a key made for the bent pose, driven by the angle of the bone. Engines do not take drivers along: bake the value into the clips.
- Apply modifiers before the first key. Export without `export_apply` when keys exist (`export()` does it).
- **Eyes** are balls of their own with a bone in their middle, so that they turn without the lids. The look comes from where both point; let them meet at what is looked at. A lid follows the eye up and down by a third.
- **The sets that say most** with the fewest keys: brows up, brows down and together, lids closed, squint, smile, corners down, jaw open, lips closed while the jaw is open, lips round, upper lip up. Nearly every feeling is a mixture of these; joy is smile with squint, fear is brows up and together with wide eyes, anger is brows down with squint and pressed lips.
- **Speech**: closed for M, B, P; lip on teeth for F, V; wide for E, I; open for A; round for O, U; the tongue for L, TH, D. Show a shape one or two frames before the sound, and do not show every letter: two to three shapes for each syllable are enough.
- Keep faces alive: a blink every 2 to 6 seconds (3 frames down, 5 up), the eyes move before the head, small moves of the brows on stressed words.

## 14. Clothes, hair and fur

```python
# dress.py: clothing, hair and fur, and even random points on a surface.
import bpy, bmesh, math, random
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree
from mathutils.kdtree import KDTree
from assetkit import copy, mod, put, shade
from deliver import seen

def spots(o, count, gap=0.0, where=None, seed=1):
    """Up to count random places on a surface as (point, normal), spread by area, none nearer to another than gap. where(point, normal) picks."""
    dice, me = random.Random(seed), o.data; me.calc_loop_triangles(); tris = me.loop_triangles; sums = np.cumsum([t.area for t in tris]); out, near = [], {}
    for _ in range(count * 20):
        if len(out) >= count: break
        t = tris[min(int(np.searchsorted(sums, dice.random() * sums[-1])), len(tris) - 1)]; u, v = dice.random(), dice.random()
        if u + v > 1: u, v = 1 - u, 1 - v
        a, b, c = (me.vertices[i].co for i in t.vertices); p = a + (b - a) * u + (c - a) * v
        if where and not where(p, t.normal): continue
        if gap:
            k = tuple(int(math.floor(x / gap)) for x in p)
            if any((p - q).length < gap for x in (-1, 0, 1) for y in (-1, 0, 1) for z in (-1, 0, 1) for q in near.get((k[0] + x, k[1] + y, k[2] + z), ())): continue
            near.setdefault(k, []).append(p)
        out.append((p, t.normal.copy()))
    return out

def garment(body, name, where, off=.008, thick=.003, mat=None):
    """A close-fitting piece cut from the body itself: the faces for which where(face centre) is true, moved out by off. It
    keeps the weights, shape keys and bones of the body, so it moves along. Loosen it afterwards with a few big moves."""
    o = copy(body, name); bm = bmesh.new(); bm.from_mesh(o.data); bmesh.ops.delete(bm, geom=[f for f in bm.faces if not where(f.calc_center_median())], context="FACES")
    bm.normal_update(); ways = {v: v.normal.copy() for v in bm.verts}
    for v, n in ways.items():
        for key in bm.verts.layers.shape.values(): v[key] += n * off
        v.co += n * off
    bm.to_mesh(o.data); bm.free(); o.data.materials.clear()
    if mat: o.data.materials.append(mat)
    mod(o, "SOLIDIFY", thickness=thick, offset=1); return o

def under(body, cloth, keep=.03):
    """Hide the skin that cloth covers, except a rim of keep metres, so that nothing pokes through. Give the modifier to export too."""
    tree = BVHTree.FromObject(cloth, bpy.context.evaluated_depsgraph_get())
    bm = bmesh.new(); bm.from_mesh(cloth.data); rim = [v.co.copy() for v in bm.verts if v.is_boundary]; bm.free()
    far = BVHTree.FromPolygons(rim, [(i, i, i) for i in range(len(rim))]) if rim else None
    g = body.vertex_groups.get("under") or body.vertex_groups.new(name="under"); ids = [v.index for v in body.data.vertices if tree.ray_cast(v.co - v.normal * 1e-4, v.normal, .1)[0] and (not far or far.find_nearest(v.co)[3] > keep)]
    g.add(ids, 1, "REPLACE"); m = body.modifiers.new("under", "MASK"); m.vertex_group, m.invert_vertex_group = "under", True; body.modifiers.move(len(body.modifiers) - 1, 0)
    print("UNDER %s: %d of %d points hidden" % (body.name, len(ids), len(body.data.vertices))); return g

def poke(body, cloth, frames=(1,), gap=.0005):
    """Where skin comes through cloth, or nearly: for each frame the share of covered points that are too near or outside."""
    sc, bad = bpy.context.scene, []
    for f in frames:
        sc.frame_set(f); graph = bpy.context.evaluated_depsgraph_get(); e = body.evaluated_get(graph); tree = BVHTree.FromObject(cloth, graph); to = cloth.matrix_world.inverted() @ body.matrix_world; turn = to.to_3x3(); n = out = 0
        for v in e.data.vertices:
            p, w = to @ v.co, (turn @ v.normal).normalized(); hit = tree.ray_cast(p + w * 1e-5, w, .05)[0]; back = tree.ray_cast(p, -w, .01)[0]
            n += bool(hit or back); out += bool(back and not hit) or bool(hit and (hit - p).length < gap)
        bad.append((out / max(n, 1), f))
    print("POKE %s: worst %.1f%% of the covered points, at frame %d%s" % (cloth.name, max(bad)[0] * 100, max(bad)[1], "" if n else "; NOTHING IS COVERED")); return [f for share, f in bad if share]

def strand(p, n, length, comb, droop, curl, dice, steps=8):
    """One line of points from a root: starts along the normal, turns into the direction of comb and sinks."""
    way, at, out = Vector(n), Vector(p) - Vector(n) * length * .02, []; a = dice.random() * math.tau; length *= dice.uniform(.8, 1.1)
    for i in range(steps + 1):
        t = i / steps; out.append(at + (Vector((math.cos(a + t * 9), math.sin(a + t * 9), 0)) * curl * t))
        way = (way + Vector(comb) * .35 + Vector((0, 0, -droop * .35)) + Vector([dice.uniform(-1, 1) for _ in range(3)]) * .05).normalized(); at = at + way * length / steps
    return out

def hair(o, roots, length=.15, comb=(0, .6, -.2), droop=.6, curl=0.0, thick=.00008, mat=None, name="hair", seed=1, clump=0):
    """Real strands for a picture, one for each root from spots(). comb is a direction or a function of the root. clump: how many follow one."""
    dice, lines = random.Random(seed), []
    for p, n in roots:
        main = strand(p, n, length, comb(p) if callable(comb) else comb, droop, curl, dice); lines.append(main)
        for _ in range(clump):
            a, b = n.orthogonal().normalized(), None; b = n.cross(a); r, w = length * .05 * math.sqrt(dice.random()), dice.random() * math.tau; side = (a * math.cos(w) + b * math.sin(w)) * r
            lines.append([q + side * (1 - .7 * i / 8) for i, q in enumerate(main)])
    data = bpy.data.hair_curves.new(name); data.add_curves([len(l) for l in lines]); data.attributes["position"].data.foreach_set("vector", np.array([p[:] for l in lines for p in l], np.float32).ravel())
    data.attributes.new("radius", "FLOAT", "POINT").data.foreach_set("value", np.array([thick * (1 - .8 * i / (len(l) - 1)) for l in lines for i in range(len(l))], np.float32))
    h = bpy.data.objects.new(name, data); (o.users_collection[0] if o.users_collection else bpy.context.scene.collection).objects.link(h); h.parent = o
    if mat: data.materials.append(mat)
    print("HAIR %s: %d strands" % (name, len(lines))); return h

def cards(o, roots, length=.15, width=.012, comb=(0, .6, -.2), droop=.6, mat=None, name="cards", seed=1, columns=4):
    """Hair, fur, feathers, grass for an engine: narrow ribbons. Each takes one of columns strips of its picture, root at the bottom."""
    dice, bm = random.Random(seed), bmesh.new(); uv = bm.loops.layers.uv.new("UVMap")
    for p, n in roots:
        line = strand(p, n, length, comb(p) if callable(comb) else comb, droop, 0, dice, 4); k = dice.randrange(columns); rows = []
        for i, q in enumerate(line):
            way = (line[min(i + 1, 4)] - line[max(i - 1, 0)]).normalized(); side = way.cross(n).normalized() if way.cross(n).length > .05 else way.orthogonal().normalized(); w = width / 2 * (1 - .5 * i / 4); rows.append([bm.verts.new(q + side * s * w) for s in (-1, 1)])
        for i, (a, b) in enumerate(zip(rows, rows[1:])):
            f = bm.faces.new((a[0], a[1], b[1], b[0])); f.smooth = True
            for l, (u, v) in zip(f.loops, ((0, i), (1, i), (1, i + 1), (0, i + 1))): l[uv].uv = ((k + u) / columns, v / 4)
    me = bpy.data.meshes.new(name); bm.to_mesh(me); bm.free(); c = bpy.data.objects.new(name, me); (o.users_collection[0] if o.users_collection else bpy.context.scene.collection).objects.link(c)
    if mat: me.materials.append(mat)
    return c

def follow(o, body):
    """Cards and loose parts take the weights of the nearest skin and go with its bones."""
    t = KDTree(len(body.data.vertices)); [t.insert(v.co, v.index) for v in body.data.vertices]; t.balance(); names = {g.index: g.name for g in body.vertex_groups}
    for v in o.data.vertices:
        for g in body.data.vertices[t.find(v.co)[1]].groups: (o.vertex_groups.get(names[g.group]) or o.vertex_groups.new(name=names[g.group])).add([v.index], g.weight, "REPLACE")
    for m in body.modifiers:
        if m.type == "ARMATURE": mod(o, "ARMATURE", object=m.object)
    o.parent = body.parent; return o
```

**Clothes.** What lies close is `garment()`. Skirts, coats and wide sleeves are built as loose shapes round the body (`skin`, or flat pieces) and laid on with `drape()` from section 15, then made even with `quads()` and given to the bones with `follow()`. Distances: 3 to 8 mm for what lies close, 10 to 20 for a layer above. Check with `poke(body, cloth, range(0, 60, 5))` in the widest movements, and mend in this order: distance, then weights (the same as the skin below), then `under()`. Seams, a thick hem and folds at elbow, waist and knee make it cloth. Thin stuff folds small and often, thick stuff large and seldom. Folds run from where it is held to where it is pulled: from the shoulder to the breast, from the crotch to the knee, in rings at a bent elbow. Belts, buttons, zips and seams tell more than folds do, and cost less. Armour is hard parts with `hold()`, each on one bone, with cloth below to hide the gaps.

**Hair, fur, feathers, grass.** Decide first: real strands for pictures, cards for games, a plain sculpted mass for low poly. Take `spots(head, 400, .006, where=...)` as roots, with `where` as the hairline. Large shapes come from `comb`, a function of the root: parting, whorl, fringe. A strand of hair is 0.00005 to 0.0001 m thick; with fewer strands make them thicker until the skin no longer shows. Real strands want the shader `ShaderNodeBsdfHairPrincipled` (`parametrization = "MELANIN"`, 0.3 blond, 0.8 brown, 1 black) and a light from behind.
Cards: broad ones below for cover, then narrow ones that break the outline, 100 to 300 for a head. Their picture is a row of stripes with strands and alpha, cut by alpha and seen from both sides. `follow(cards, head)` lets them go with the skin.

## 15. Falling, cloth, liquid

`fall()` and `drape()` in `motion.py` play the physics once and keep the result.

- **Heaps, scattered things, a collapse**: put the things above each other with air between them, never inside each other (they would fly apart), then `fall(things, [ground])`. `keys=True` keeps the motion as keys, which every engine reads. Things that go through the ground: too fast, or the ground is thinner than one step; make it thick.
- **Cloth** needs small even faces, a third of the smallest fold. `stiff` 5 for silk, 15 for cotton, 40 and more for denim and leather. Hold it with a vertex group in `pin`. It begins without touching anything.
- **Smoke, fire, liquid**: a domain, a flow and obstacles (`bpy.ops.object.quick_smoke()`, `quick_liquid()` set them up). Work at a resolution of 32 to 64 until the movement is right. What matters for the look of smoke: `dissolve`, the heat that lifts it, and a little `vorticity`; of fire: `burning_rate` and `flame_max_temp`; of liquid: enough thickness, since a layer thinner than two cells tears. Give the domain a folder of its own (`domain_settings.cache_directory`, `cache_type = "ALL"`), then `bpy.ops.fluid.bake_all()`. For a game render it into a sheet of pictures.
- **Breaking**: `pieces = shatter(thing, 20, at=(0, 0, .5), inside=mat("core", "B5A48E"))`, hide the whole one in the frame of the blow, and give the pieces to `fall()`. More and smaller pieces near the blow, dust to cover the change. For a game hand over the pieces and let the engine do the falling.
- **Many small things** (sparks, rain, leaves, crowds): copies along computed ways are easier to steer than particles. For each: place = start + speed * t + gravity * t² / 2, written as keys, or as a node tree with `SceneTime`.
- Every simulation depends on all frames before: play from the first one, without leaps, at real scale. After a change of mesh, frame rate or settings free the old cache.

## 16. Checking

```python
# finish.py: what is wrong with it, and the file.
import bpy, bmesh, json, os, struct

def check(objs, tris=5000):
    """Measures, and all that a game or a printer would stumble over. Gives the list of problems."""
    bad, total = [], 0
    objs = [x for o in objs for x in (o if isinstance(o, (list, tuple)) else [o])]
    bones = {b.name for a in bpy.data.armatures for b in a.bones}
    bpy.context.view_layer.update()
    for o in (o for o in objs if o.type == "MESH"):
        me = o.data; me.calc_loop_triangles(); n = len(me.loop_triangles); total += n
        bm = bmesh.new(); bm.from_mesh(me)
        holes = sum(e.is_boundary for e in bm.edges)
        found = {"has no faces": not n, "its scale is not applied": any(abs(x - 1) > 1e-4 for x in o.scale),
            "%d open edges: right for leaves and cloth, a hole in anything solid" % holes: holes,
            "edges with more than two faces": any(len(e.link_faces) > 2 for e in bm.edges), "points without a face": any(not v.link_faces for v in bm.verts),
            "faces without area": any(f.calc_area() < 1e-9 for f in bm.faces), "is inside out": not holes and bm.calc_volume(signed=True) < 0,
            "a part without a material": not me.materials or None in me.materials[:], "the same material twice (.001)": any(m and m.name[-4:-3] == "." for m in me.materials),
            "has the weights of bones, but no skeleton moves it: bind(o, arm)": any(g.name in bones for g in o.vertex_groups) and not any(m.type == "ARMATURE" and m.object for m in o.modifiers),
            "textures but no UVs": not me.uv_layers and any(x.type == "TEX_IMAGE" for m in me.materials if m for x in m.node_tree.nodes)}
        bm.free()
        bad += ["%s: %s" % (o.name, words) for words, wrong in found.items() if wrong]
        low = min((o.matrix_world @ v.co).z for v in me.vertices) if n else 0
        print("%-20s %6d triangles, size %s, lowest point %.3f, origin %s, %d materials" % (o.name, n, tuple(round(x, 3) for x in o.dimensions), low, tuple(round(x, 3) for x in o.location), len(me.materials)))
    if total > tris: bad.append("%d triangles, planned were %d" % (total, tris))
    ims = {n.image for o in objs if o.type == "MESH" for m in o.data.materials if m for n in m.node_tree.nodes if n.type == "TEX_IMAGE" and n.image}
    print("CHECK: %d triangles, %d draw calls, %.1f MB of pictures," % (total, sum(max(1, len(o.data.materials)) for o in objs if o.type == "MESH"), sum(i.size[0] * i.size[1] for i in ims) * 5.33e-6), "no problems" if not bad else "PROBLEMS: " + "; ".join(bad))
    return bad

def export(path, objs, **more):
    """A .glb of these objects alone, read back to see what is really in it."""
    path = os.path.abspath(path); os.makedirs(os.path.dirname(path), exist_ok=True)
    bpy.context.view_layer.update()
    for x in bpy.context.view_layer.objects: x.select_set(x in objs)
    keys = any(getattr(o.data, "shape_keys", None) for o in objs if o.type == "MESH")
    how = dict(export_format="GLB", use_selection=True, export_apply=not keys, export_yup=True, export_animation_mode="ACTIONS", export_extras=True) | more
    bpy.ops.export_scene.gltf(filepath=path, **how)
    with open(path, "rb") as f: f.seek(12); n = struct.unpack("<II", f.read(8))[0]; g = json.loads(f.read(n))
    acc = g["accessors"]; prims = [p for m in g.get("meshes", []) for p in m["primitives"]]
    print("GLB %s: %d kB, %d triangles in %d pieces, materials %s, %d images, %d bones, clips %s" % (path, os.path.getsize(path) // 1024, sum(acc[p["indices"]]["count"] // 3 for p in prims), len(prims),
        [m["name"] for m in g.get("materials", [])], len(g.get("images", [])), sum(len(s["joints"]) for s in g.get("skins", [])), ["%s %.2f s" % (a["name"], max(acc[s["input"]]["max"][0] for s in a["samplers"])) for a in g.get("animations", [])]))
    return g
```

```python
# deliver.py: faults that pictures hide, what it costs, lighter copies, and a test of the written file.
import bpy, bmesh, math, os
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree
from mathutils.kdtree import KDTree
from assetkit import apply, copy, drop, mod
from edit import islands

def seen(o):
    """The points of an object as it is now, with modifiers and bones, in world metres."""
    e = o.evaluated_get(bpy.context.evaluated_depsgraph_get()); me = e.to_mesh()
    pts = np.empty(len(me.vertices) * 3, np.float32); me.vertices.foreach_get("co", pts); e.to_mesh_clear()
    return pts.reshape(-1, 3) @ np.array(o.matrix_world.to_3x3()).T + np.array(o.matrix_world.translation)

def fit(objs, gap=.002, level=1e-4):
    """Parts that touch nothing, and faces that lie in one plane with another part and will flicker."""
    bpy.context.view_layer.update(); graph, parts = bpy.context.evaluated_depsgraph_get(), []
    for o in (o for o in objs if o.type == "MESH"):
        bm = bmesh.new(); bm.from_object(o, graph); bm.transform(o.matrix_world); bmesh.ops.triangulate(bm, faces=bm.faces)
        for part in islands(bm):
            ids = {v: i for i, v in enumerate(dict.fromkeys(v for f in part for v in f.verts))}; pts = [v.co.copy() for v in ids]
            parts.append((o.name, pts, BVHTree.FromPolygons(pts, [[ids[v] for v in f.verts] for f in part]), [(f.calc_center_median(), f.normal.copy()) for f in part],
                Vector(map(min, zip(*pts))), Vector(map(max, zip(*pts)))))
        bm.free()
    group, flicker = list(range(len(parts))), {}
    def head(i):
        while group[i] != i: i = group[i]
        return i
    for i, a in enumerate(parts):
        for j, b in enumerate(parts[:i]):
            if any(a[4][k] > b[5][k] + gap or b[4][k] > a[5][k] + gap for k in range(3)): continue
            if a[2].overlap(b[2]) or any(b[2].find_nearest(p, gap)[0] for p in a[1]) or any(a[2].find_nearest(p, gap)[0] for p in b[1]): group[head(i)] = head(j)
            n = sum(1 for x, y in ((a, b), (b, a)) for c, way in x[3] for hit in [y[2].find_nearest(c, level)] if hit[0] and hit[1].dot(way) > .999)
            if n: flicker[a[0], b[0]] = flicker.get((a[0], b[0]), 0) + n
    heads = [head(i) for i in range(len(parts))]; main = max(set(heads), key=heads.count) if heads else 0
    loose = ["%s at %s" % (p[0], tuple(round(x, 3) for x in (p[4] + p[5]) / 2)) for p, h in zip(parts, heads) if h != main]
    print("FIT: %d parts; touching nothing: %s; faces in one plane: %s" % (len(parts), "; ".join(loose) or "none", "; ".join("%s and %s (%d)" % (*k, n) for k, n in flicker.items()) or "none"))
    return loose, flicker

def uvs(o, px=1024, cells=512):
    """Judge the active UV map: how full, what overlaps, what lies outside, and whether the density is even."""
    me = o.data; me.calc_loop_triangles(); n = len(me.loop_triangles)
    uv, ids, real = np.empty(len(me.loops) * 2, np.float32), np.empty(n * 3, np.int32), np.empty(n, np.float32)
    me.uv_layers.active.uv.foreach_get("vector", uv); me.loop_triangles.foreach_get("loops", ids); me.loop_triangles.foreach_get("area", real)
    t = uv.reshape(-1, 2)[ids].reshape(n, 3, 2); a, b = t[:, 1] - t[:, 0], t[:, 2] - t[:, 0]; flat = a[:, 0] * b[:, 1] - a[:, 1] * b[:, 0]
    hits = np.zeros((cells, cells), np.int32)
    for p, s in zip(t * cells, np.sign(flat)):
        lo, hi = np.clip(np.floor(p.min(0)), 0, cells).astype(int), np.clip(np.ceil(p.max(0)), 0, cells).astype(int)
        if s == 0 or (hi <= lo).any(): continue
        x, y = np.meshgrid(np.arange(lo[0], hi[0]) + .5, np.arange(lo[1], hi[1]) + .5); inside = np.ones(x.shape, bool)
        for q, r in zip(p, np.roll(p, -1, 0)): inside &= ((r[0] - q[0]) * (y - q[1]) - (r[1] - q[1]) * (x - q[0])) * s > 0
        hits[lo[1]:hi[1], lo[0]:hi[0]] += inside
    dense = np.sort(px * np.sqrt(np.abs(flat) / 2 / np.maximum(real, 1e-12)))
    print("UV %s: fills %d%%, overlaps %.1f%%, outside %d, collapsed %d of %d triangles, pixels per metre %d / %d / %d (low, middle, high)" % (o.name, (hits > 0).mean() * 100, (hits > 1).mean() * 100,
        ((t < -1e-4) | (t > 1.0001)).any((1, 2)).sum(), (np.abs(flat) < 1e-10).sum(), n, *dense[[n // 20, n // 2, n - 1 - n // 20]]))

def cost(objs):
    """What the engine has to draw and keep."""
    tris = calls = 0; mats, ims, graph = set(), set(), bpy.context.evaluated_depsgraph_get()
    for o in (o for o in objs if o.type == "MESH"):
        me = o.evaluated_get(graph).to_mesh(); tris += sum(len(p.vertices) - 2 for p in me.polygons)
        used = {me.materials[i] for i in {p.material_index for p in me.polygons} if i < len(me.materials)}; calls += max(1, len(used)); mats |= used - {None}
    for m in mats: ims |= {n.image for n in m.node_tree.nodes if n.type == "TEX_IMAGE" and n.image}
    print("COST: %d triangles, %d draw calls, %d materials, %d pictures with %.1f MB in memory (a quarter of it when compressed)" % (tris, calls, len(mats), len(ims), sum(i.size[0] * i.size[1] * 4 * 4 / 3 for i in ims) / 1e6))

def lods(o, shares=(.5, .25, .1), flat=False):
    """Lighter copies, and from what distance each looks the same: where its largest error is one pixel (1080 lines, 60 degrees)."""
    out, old = [], BVHTree.FromObject(o, bpy.context.evaluated_depsgraph_get())
    for i, share in enumerate(shares, 1):
        c = copy(o, "%s_LOD%d" % (o.name, i))
        apply(mod(c, "DECIMATE", decimate_type="DISSOLVE", angle_limit=math.radians(4 * i), delimit={"SHARP", "UV", "MATERIAL", "SEAM"}) if flat else mod(c, "DECIMATE", ratio=share))
        new = BVHTree.FromObject(c, bpy.context.evaluated_depsgraph_get())
        off = max(max(new.find_nearest(v.co)[3] for v in o.data.vertices), max(old.find_nearest(v.co)[3] for v in c.data.vertices))
        print("%s: %d triangles, off by %.1f mm, use it from %.1f m" % (c.name, sum(len(p.vertices) - 2 for p in c.data.polygons), off * 1000, off * 935)); out.append(c)
    return out

def hull(o, name=None):
    """The tightest simple body around it, for collisions."""
    c = copy(o, name or o.name + "-convcolonly"); bm = bmesh.new()
    for v in o.data.vertices: bm.verts.new(v.co)
    r = bmesh.ops.convex_hull(bm, input=bm.verts[:]); bmesh.ops.delete(bm, geom=list({*r["geom_interior"], *r["geom_unused"]}), context="VERTS")
    c.data.materials.clear(); bm.to_mesh(c.data); bm.free(); return c

def same(path, objs, clip=None, frames=(1,), tol=.0005):
    """Read a delivered file back and compare it with its source, point by point, at some frames of a clip."""
    sc, before = bpy.context.scene, {k: set(getattr(bpy.data, k)) for k in ("objects", "actions", "meshes", "armatures", "materials", "images", "collections")}
    kind = os.path.splitext(path)[1].lower(); path = os.path.abspath(path)
    if kind in (".glb", ".gltf"): bpy.ops.import_scene.gltf(filepath=path, disable_bone_shape=True)  # else a helper ball comes along
    elif kind == ".fbx": bpy.ops.import_scene.fbx(filepath=path, anim_offset=0)
    else: {".obj": bpy.ops.wm.obj_import, ".stl": bpy.ops.wm.stl_import, ".usdc": bpy.ops.wm.usd_import}[kind](filepath=path)
    new = [o for o in bpy.data.objects if o not in before["objects"] and o.type == "MESH" and o.users_scene]; acts = [a for a in bpy.data.actions if a not in before["actions"]]
    def pose(meshes, name, pick):
        for arm in {m.object for o in meshes for m in o.modifiers if m.type == "ARMATURE" and m.object}:
            act = next((a for a in pick if name and name in [w.split(".")[0] for w in a.name.split("|")] and (not hasattr(a, "slots") or a.slots[0].target_id_type == "OBJECT")), None); ad = arm.animation_data_create()
            for t in ad.nla_tracks: t.mute = True
            ad.action = act
            for pb in arm.pose.bones: pb.matrix_basis.identity()
            if act: ad.action_slot = act.slots[0]
    worst = []
    for f in frames:
        got = []
        for meshes, pick in ((objs, before["actions"]), (new, acts)):
            pose(meshes, clip, pick); sc.frame_set(f); got.append(np.concatenate([seen(o) for o in meshes if o.type == "MESH"]))
        far = 0
        for a, b in (got, got[::-1]):
            tree = KDTree(len(b))
            for i, p in enumerate(b): tree.insert(p, i)
            tree.balance(); far = max(far, max(tree.find(p)[2] for p in a))
        worst.append((far, f))
    print("SAME %s: %s, furthest point off by %.2f mm at frame %d; %d meshes, skin %s, shape keys %s, clips %s" % (os.path.basename(path), "yes" if max(worst)[0] <= tol else "NO", max(worst)[0] * 1000, max(worst)[1], len(new),
        any(o.vertex_groups for o in new), [k.name for o in new if o.data.shape_keys for k in o.data.shape_keys.key_blocks[1:]], [a.name.split(".")[0] for a in acts]))
    pose(objs, None, ())
    for k, old in before.items(): bpy.data.batch_remove([x for x in getattr(bpy.data, k) if x not in old])
    bpy.context.view_layer.update()
    return max(worst)[0] <= tol
```

`check()` after every stage; before handing over also `fit()` and `uvs()`. What they say is a question, not a verdict: an eye in its socket and a stone in the grass "touch nothing" on purpose. Faces in one plane flicker in every engine: move one by a millimetre or delete it.

| The message | Mostly means | Do |
|---|---|---|
| open edges | a sheet without thickness, a lost cap, two parts only touching | `SOLIDIFY`, `holes_fill`, or leave it when it is a sheet |
| double points, zero faces | import, mirror without clipping, boolean | `clean()` |
| faces inside out | a negative scale, a wrong order of rings | `bmesh.ops.recalc_face_normals` |
| touches nothing | a part lost its place, or a typing error in a number | look from the side, move it in |
| in one plane | label on a wall, floor on floor | 1 to 2 mm apart |
| uneven density | one island was forgotten or scaled by hand | `unwrap` again |
| points without weight | loose parts, inner faces | weigh by the nearest bone, or `hold()` |
| more than four bones | automatic weights | `bind()` limits them; then look at the worst pose again |
| scale or turn not applied | moved by hand | `place()` in the script, or `o.data.transform` |

**Cheaper, in this order**: fewer materials (one picture for several things), smaller pictures, no faces that are never seen, then fewer triangles. A picture of 1024 takes 5.6 MB with its small copies, 2048 takes 22, 4096 takes 89; compressed a quarter or less. Points count double at hard edges and at cuts in the UVs. `lods()` says from how far each copy may be used; what bends needs its copies tested with `stress()` too.

## 17. Handing over

The axes turn at export: Blender's -Y becomes +Z, its Z becomes Y. Names of objects, materials and clips arrive in the engine. Parts that stick into each other are no problem for games.

**What does not survive, and what to do before**: node masks between two colours become vertex colours (`paint` with the same function); modifiers are applied; curves become meshes; mirrored copies get their normals turned (`place` does it); constraints become keys. Join what moves as one into one mesh, with clear parts as a second one. Objects, clips and marks get names that the game uses, in one style. When the user has changed a file by hand, export that file and do not build it anew: keep a small script of its own that only exports.

**Then read the file back**: `same("out.glb", meshes)`, and with clips `same("out.glb", meshes, "run", range(0, 30, 3))`, in which at least one frame bends every joint. A wrong clip, a lost key, swapped weights or a scale of 100 show here in millimetres. It tests the file, not the engine: if that is at hand, import it there too, and otherwise say that nobody did.

- **Godot**: `.glb`. An asset that looks along -Y in Blender looks along +Z there, which Godot calls the front of a model; code that moves along -Z needs the asset turned, so ask or look how the project does it. Endings of names work at import: `-loop` on a clip, `-col` (shape from the mesh), `-convcol` (convex), `-colonly`, `-convcolonly`. Godot makes its own levels of detail.
- **Unity**: FBX, or `.glb` with the glTFast package. `bpy.ops.export_scene.fbx(filepath=p, use_selection=True, apply_scale_options="FBX_SCALE_ALL", add_leaf_bones=False, mesh_smooth_type="FACE", use_armature_deform_only=True, bake_anim_use_all_actions=True, bake_anim_use_nla_strips=False)`. Without bones add `bake_space_transform=True`, with bones never. Its maps want smoothness (1 - roughness) in the alpha of metal; HDRP wants red metal, green shade, alpha smoothness: `pack()` makes them. Names ending in `_LOD0`, `_LOD1` become a group. Persons rest in a T.
- **Unreal**: FBX with `apply_scale_options="FBX_SCALE_UNITS"`, otherwise the same; the root bone must come in with scale 1. Collision shapes are objects named `UCX_Name_00`, sockets `SOCKET_Name`. Normal maps with green turned round, shade, roughness and metal packed as `pack()` does. With Nanite give the dense mesh and no copies.
- **Roblox**: FBX or glTF, a stud is 0.28 m. One mesh has at most 20,000 triangles, closed, with one UV map inside 0 to 1, one clip to a file, four bones to a point, and each map as a picture of its own. Bodies and clothes have strict names, cages and limits that change: read the current page for creators first.
- **Web**: `.glb` with `export_image_format="WEBP"` and `export_meshopt_compression_enable=True` or `export_draco_mesh_compression_enable=True`; the page must have the decoder. Under 5 MB for one thing, 20 for a scene. Nothing shows? Try it without compression.
- **3D print**: everything one closed body (`cut(a, b, how="UNION")` or `fuse`), walls of 1.2 mm and more, overhangs under 45 degrees, a flat foot. `bpy.ops.wm.stl_export(filepath=p, export_selected_objects=True, global_scale=1000)` writes millimetres.
- **Other programs**: USD (`bpy.ops.wm.usd_export`) for scenes, Alembic for moving meshes and hair.
- **Collision**: a few boxes, or `hull(o)`; a hollow thing needs several hulls.

| In the engine | Look at |
|---|---|
| 100 times too large or small | the unit in the file against the scale in the importer, before any scale is applied |
| lies on its side | the axis settings; a turn that was not applied |
| clip of another length or start | the frame rate, and whether the importer begins at 0 or 1 |
| a bone stays bent | the clip has no key for it: `clip()` keys all at the start, other rigs may not |
| faces without expression | shape keys were lost when modifiers were applied |
| dull or shiny all over | roughness read as colour, or as smoothness |
| dark seams | no cut in the UVs at hard edges, or tangents worked out anew: let the engine import them |
| parts missing | not in the selection, hidden, or an instance that was not made real |
| see-through from one side | the sheet has one side: thickness, or the material two-sided |
| flickers far away | too thin, or two layers too close together for the distance |
| jumps at the start of a loop | the last frame is played twice: cut one, or set the loop one frame earlier |

**A delivery that others can use**: one folder with the file for the engine, the `.blend`, the script, the pictures, and a short text with size in metres, front and up, origin, triangles, materials, clips with frames and speed, and the version of Blender. File names without spaces and umlauts, the same pattern for all.

## 18. Camera, light and a picture to show

`look()` is for judging. This file makes pictures for others, and the weather and looks of the next sections:

```python
# stage.py: camera, light, air, drawn looks and the finished picture.
import bpy, bmesh, math, os, time
import numpy as np
from mathutils import Matrix, Vector
from assetkit import mat, mod, put, rgb
from deliver import seen
from look import nodes_of
from surface import node, over, ramp, specks, up

def add(name, data, at=(0, 0, 0)):
    """One object of that name; a second call replaces it."""
    old = bpy.data.objects.get(name)
    if old: bpy.data.objects.remove(old)
    o = bpy.data.objects.new(name, data); o.location = at; bpy.context.scene.collection.objects.link(o); return o

def frame(objs, way=(.6, -1, .3), lens=70, safe=(.06, .06, .94, .94), frames=None, name="Camera", ortho=False):
    """A camera that holds all the points in the safe part of the picture (left, bottom, right, top from 0 to 1), over all
    the frames given. way: from the thing to the camera. Set the size of the picture first."""
    sc = bpy.context.scene; now = sc.frame_current; cam = add(name, bpy.data.cameras.new(name)); sc.camera = cam
    turn = Vector(way).to_track_quat("Z", "Y"); cam.rotation_euler = turn.to_euler(); cam.data.lens = lens; pts = []
    for f in frames or [now]: sc.frame_set(f); pts += [seen(o) for o in objs if o.type in {"MESH", "CURVE", "FONT"}]
    sc.frame_set(now); p = np.concatenate(pts) @ np.array(turn.to_matrix()); r = sc.render
    w, h = r.resolution_x * r.pixel_aspect_x, r.resolution_y * r.pixel_aspect_y; half = np.array([w, h]) / max(w, h) * cam.data.sensor_width / 2 / lens
    lo, hi = (2 * np.array(safe[:2]) - 1) * half, (2 * np.array(safe[2:]) - 1) * half
    if ortho:
        a, b = p[:, :2].min(0), p[:, :2].max(0); s = ((b - a) / (hi - lo)).max(); cam.data.type, cam.data.ortho_scale = "ORTHO", s * 2 * half.max()
        at = [*((a + b) / 2 - s * (lo + hi) / 2), p[:, 2].max() + np.ptp(p[:, 2]) + 1]
    else:  # a point x, z is inside when lo <= (x - cx) / (cz - z) <= hi
        a, b = (p[:, :2] + lo * p[:, 2:]).min(0), (p[:, :2] + hi * p[:, 2:]).max(0); z = ((b - a) / (hi - lo)).max(); at = [*((a - lo * z + b - hi * z) / 2), z]
    cam.location = turn @ Vector(at); far = at[2] - p[:, 2].min(); cam.data.clip_start, cam.data.clip_end = max(.001, (at[2] - p[:, 2].max()) / 10), far * 100
    print("FRAME: %.2f m away, %d mm" % (at[2] - p[:, 2].mean(), lens)); return cam

def studio(objs, key=1.0, back="6E7480", turn=0.0):
    """Three soft lamps and a curved backdrop, sized by the thing. turn moves the lamps round it, in degrees."""
    p = np.concatenate([seen(o) for o in objs]); lo, hi = Vector(p.min(0)), Vector(p.max(0)); mid, big = (lo + hi) / 2, max((hi - lo).length, .01)
    for name, way, watts, wide in (("key", (-.75, -.8, .8), 30, 1.4), ("fill", (1, -.6, .25), 6, 2.2), ("rim", (.45, 1, .9), 28, .8)):
        l = add(name, bpy.data.lights.new(name, "AREA")); v = Matrix.Rotation(math.radians(turn), 3, "Z") @ Vector(way).normalized()
        l.data.energy, l.data.size, l.location, l.rotation_euler = watts * key * big * big * 2.2, big * wide, mid + v * big * 1.6, v.to_track_quat("Z", "Y").to_euler()
    bm = bmesh.new(); arc = [(-9, 0), (1.5, 0)] + [(1.5 + math.sin(a) * 1.5, 1.5 - math.cos(a) * 1.5) for a in (k * math.pi / 24 for k in range(1, 13))] + [(3, 12)]
    rows = [[bm.verts.new((mid.x + x * big, mid.y + y * big, lo.z - big * .0005 + z * big)) for x in (-12, 12)] for y, z in arc]
    for a, b in zip(rows, rows[1:]): bm.faces.new((*a, *b[::-1]))
    if "sweep" in bpy.data.objects: bpy.data.objects.remove(bpy.data.objects["sweep"])
    put("sweep", bm, mat("sweep", back, .9), 180); w = sky(None); w.inputs[0].default_value, w.inputs[1].default_value = rgb(back), .25

def sky(strength=1.0):
    sc = bpy.context.scene; sc.world = bpy.data.worlds.get("stage") or bpy.data.worlds.new("stage"); b = nodes_of(sc.world, "BACKGROUND")
    for l in list(b.inputs[0].links): sc.world.node_tree.links.remove(l)
    if strength is not None: b.inputs[1].default_value = strength
    return b

def sun(height, heading, power, color, soft):
    """heading 0 = the light comes from +Y, 90 = from +X."""
    l = add("sun", bpy.data.lights.new("sun", "SUN")); l.data.energy, l.data.color, l.data.angle = power, color, math.radians(soft); a, e = math.radians(heading), math.radians(height)
    l.rotation_euler = Vector((math.sin(a) * math.cos(e), math.cos(a) * math.cos(e), math.sin(e))).to_track_quat("Z", "Y").to_euler()

SUN = ((-12, (.4, .55, 1), 0), (0, (1, .2, .02), .1), (6, (1, .55, .2), 1.4), (20, (1, .78, .5), 3.2), (35, (1, .85, .65), 3.7), (60, (1, .9, .75), 4))  # height, colour, W/m2

def daylight(height=35, heading=215, haze=1.0, cloud=0.0):
    """Sun and sky. height in degrees: 35 day, 6 golden, -4 blue hour. cloud 0 to 1 takes the sun away. Then meter()."""
    b = sky(.03 * (1 + cloud)); t = bpy.context.scene.world.node_tree; s, grey, mix = (t.nodes.new("ShaderNode" + k) for k in ("TexSky", "RGBToBW", "Mix"))
    if bpy.app.version >= (5, 0, 0): s.sky_type = "MULTIPLE_SCATTERING"
    s.sun_disc, s.sun_elevation, s.sun_rotation, s.aerosol_density = False, math.radians(height), math.radians(heading), haze * (1 + 3 * cloud); mix.data_type = "RGBA"; mix.inputs[0].default_value = cloud * .9  # clouds are grey
    for x, y in ((s.outputs[0], grey.inputs[0]), (s.outputs[0], mix.inputs[6]), (grey.outputs[0], mix.inputs[7]), (mix.outputs[2], b.inputs[0])): t.links.new(x, y)
    (h0, c0, e0), (h1, c1, e1) = next(((x, y) for x, y in zip(SUN, SUN[1:]) if height <= y[0]), (SUN[-1], SUN[-1])); k = max(0, min(1, (height - h0) / max(h1 - h0, 1)))
    sun(height, heading, (e0 + (e1 - e0) * k) * (1 - cloud), [x + (y - x) * k for x, y in zip(c0, c1)], .5 + 20 * cloud)

def night(height=35, heading=140, color="0A1428", power=.35):
    """A hard cool moon and a dark blue sky. The picture is then made by warm lamps of your own."""
    sky(1).inputs[0].default_value = rgb(color); sun(height, heading, power, (.68, .8, 1), .5)

def fog(sight=250, low=None, size=(200, 200, 60), at=(0, 0, 0), color="FFFFFF", glow=.6):
    """A box of air in which contrast is gone after sight metres. low: metres over which it thins out upwards (2 clings to the ground)."""
    bm = bmesh.new(); bmesh.ops.create_cube(bm, size=1, matrix=Matrix.LocRotScale(Vector(at) + Vector((0, 0, size[2] / 2 - .5)), None, size)); m = mat("fog"); t = m.node_tree; t.nodes.clear()
    if "fog" in bpy.data.objects: bpy.data.objects.remove(bpy.data.objects["fog"])
    o = put("fog", bm, m, None); o.display_type = "WIRE"; dense = 3.912 / sight
    if low: dense = node(m, "Math", operation="MULTIPLY", i0=dense, i1=node(m, "Math", operation="EXPONENT", i0=node(m, "Math", operation="DIVIDE", i0=node(m, "Math", operation="MAXIMUM", i0=node(m, "SeparateXYZ", 2, i0=node(m, "NewGeometry", "Position")), i1=0.0), i1=-low)))
    out = t.nodes.new("ShaderNodeOutputMaterial"); t.links.new(node(m, "VolumePrincipled", Color=rgb(color), Density=dense, Anisotropy=glow), out.inputs["Volume"]); return o

def wet(m, amount=.7, puddles=.3, size=1.5):
    """Rain on what soaks (stone, soil, wood, cloth): darker and smoother, and mirrors where it is flat. On metal, glass and paint use amount=0."""
    pool = node(m, "Math", operation="MULTIPLY", i0=up(m, .9, .99), i1=specks(m, size, puddles, .06)); c = nodes_of(m, "BSDF_PRINCIPLED").inputs["Base Color"]; old = c.links[0].from_socket if c.links else tuple(c.default_value)
    m.node_tree.links.new(node(m, "Mix", 2, data_type="RGBA", blend_type="MULTIPLY", i0=amount, i6=old, i7=(.55, .55, .58, 1)), c); over(m, "Roughness", amount, .25); return over(m, "Roughness", pool, .02)

def snow(m, amount=.8):
    """White on all that looks up, broken at the edge."""
    lid = ramp(m, node(m, "Math", operation="MULTIPLY_ADD", i0=specks(m, .15, .5, .8), i1=.25, i2=node(m, "SeparateXYZ", 2, i0=node(m, "NewGeometry", "Normal"))), 1.15 - amount * .6, 1.3 - amount * .6)
    return over(over(m, "Base Color", lid, rgb("EEF3F8")), "Roughness", lid, .6)

def toon(m, steps=((.0, .45), (.35, .75), (.7, 1.0)), lamp=(-.6, -.75, .9), shade="5A6AA8"):
    """Flat bands of light in any engine: brightness by the angle to lamp, tinted in the shade. steps: (from where, how bright)."""
    b = nodes_of(m, "BSDF_PRINCIPLED"); c = b.inputs["Base Color"]; old = c.links[0].from_socket if c.links else tuple(c.default_value); t = m.node_tree
    n = t.nodes.new("ShaderNodeValToRGB"); n.color_ramp.interpolation = "CONSTANT"; e = n.color_ramp.elements
    while len(e) < len(steps): e.new(.5)
    for x, (at, light) in zip(e, steps): x.position = at; k = 1 - light; s = rgb(shade); x.color = (*[light * (1 - k) + s[i] * k for i in range(3)], 1)
    t.links.new(node(m, "VectorMath", "Value", operation="DOT_PRODUCT", i0=node(m, "NewGeometry", "Normal"), i1=Vector(lamp).normalized()), n.inputs[0])
    out = node(m, "Emission", Color=node(m, "Mix", 2, data_type="RGBA", blend_type="MULTIPLY", i0=1.0, i6=old, i7=n.outputs[0])); t.links.new(out, nodes_of(m, "OUTPUT_MATERIAL").inputs["Surface"]); return m

def outline(o, width=.004, color="1A1614"):
    """A dark line round a closed mesh: a second skin, turned inside out. Goes along into any engine once applied."""
    m = mat("outline_" + color, color); t = m.node_tree; m.use_backface_culling = True
    if not any(n.type == "MIX_SHADER" for n in t.nodes): t.links.new(node(m, "MixShader", i0=node(m, "NewGeometry", "Backfacing"), i1=node(m, "Emission", Color=rgb(color)), i2=node(m, "BsdfTransparent")), nodes_of(m, "OUTPUT_MATERIAL").inputs["Surface"])
    o.data.materials.append(m); mod(o, "SOLIDIFY", thickness=width, offset=1, use_flip_normals=True, use_rim=False, material_offset=len(o.data.materials) - 1); return o

def meter(grey=.18, most=8):
    """Set the exposure as a camera does: a small picture is taken and its middle brightness brought to grey. Less (.05) for night."""
    sc = bpy.context.scene; r = sc.render; old = r.resolution_percentage, r.filepath, sc.cycles.samples, r.engine, r.image_settings.file_format, r.use_compositing
    r.resolution_percentage, r.filepath, sc.cycles.samples, r.engine, r.use_compositing = max(1, int(9600 / max(r.resolution_x, r.resolution_y))), os.path.join(bpy.app.tempdir, "meter.exr"), 16, "CYCLES", False
    if hasattr(r.image_settings, "media_type"): r.image_settings.media_type = "IMAGE"
    r.image_settings.file_format = "OPEN_EXR"; bpy.ops.render.render(write_still=True); im = bpy.data.images.load(r.filepath); px = np.empty(len(im.pixels), np.float32); im.pixels.foreach_get(px); bpy.data.images.remove(im)
    r.resolution_percentage, r.filepath, sc.cycles.samples, r.engine, r.image_settings.file_format, r.use_compositing = old
    light = float(np.exp(np.log(np.maximum(px.reshape(-1, 4)[:, :3] @ (.2126, .7152, .0722), 1e-6)).mean())); sc.view_settings.exposure = max(-most, min(most, math.log2(grey / light)))
    print("METER: exposure %.1f stops" % sc.view_settings.exposure); return sc.view_settings.exposure

def grade(exposure=0.0, color=1.0, bloom=0.0, above=1.0, edges=0.0, name="Finish"):
    """The last touch on the picture, as an effect of its own: exposure in stops, colour strength, glow of what is brighter than above, darker edges."""
    sc = bpy.context.scene; g = bpy.data.node_groups.get(name) or bpy.data.node_groups.new(name, "CompositorNodeTree"); g.nodes.clear(); g.interface.clear()
    for way in ("INPUT", "OUTPUT"): g.interface.new_socket("Image", in_out=way, socket_type="NodeSocketColor")
    new = lambda kind: g.nodes.new("CompositorNode" + kind); stack = hasattr(sc, "compositor_effects")
    at = (g.nodes.new("NodeGroupInput") if stack else new("RLayers")).outputs[0]
    def chain(kind, **put):
        nonlocal at
        n = new(kind); g.links.new(at, n.inputs["Image"]); at = n.outputs["Image"]
        for k, v in put.items(): n.inputs[k].default_value = v
    if exposure: chain("Exposure", Exposure=exposure)
    if bloom: chain("Glare", Type="Bloom", Threshold=above, Strength=bloom, Quality="High")
    if color != 1: chain("HueSat", Saturation=color)
    if edges:
        mask, blur, mix = new("EllipseMask"), new("Blur"), g.nodes.new("ShaderNodeMix"); mask.inputs["Size"].default_value = (.95, .95); px = sc.render.resolution_x * sc.render.resolution_percentage / 400
        g.links.new(mask.outputs[0], blur.inputs["Image"]); blur.inputs["Size"].default_value = (px, px); mix.data_type, mix.blend_type = "RGBA", "MULTIPLY"; mix.inputs[0].default_value = edges
        g.links.new(at, mix.inputs[6]); g.links.new(blur.outputs[0], mix.inputs[7]); at = mix.outputs[2]
    g.links.new(at, g.nodes.new("NodeGroupOutput").inputs[0]); sc.render.use_compositing = True
    if stack: fx = next((f for f in sc.compositor_effects if f.name == name), None) or sc.compositor_effects.new(name); fx.node_group = g
    else: sc.compositing_node_group = g

def shoot(path, size=(1280, 720), samples=64, part=None, clear=False, frames=None, engine="CYCLES", view="AgX"):
    """Render what scene.camera sees. part: (left, bottom, right, top) renders only that piece at full sharpness. clear: no background."""
    sc = bpy.context.scene; r, began = sc.render, time.time(); r.engine, r.resolution_x, r.resolution_y, r.resolution_percentage = engine, *size, 100
    if hasattr(r.image_settings, "media_type"): r.image_settings.media_type = "IMAGE"
    r.image_settings.file_format, r.image_settings.color_mode, r.film_transparent = "PNG", "RGBA" if clear else "RGB", clear
    sc.cycles.samples, sc.cycles.use_denoising, sc.cycles.adaptive_threshold, sc.view_settings.view_transform = samples, True, .02, view
    r.use_border = r.use_crop_to_border = bool(part)
    if part: r.border_min_x, r.border_min_y, r.border_max_x, r.border_max_y = part
    for f in frames or [None]:
        if f is not None: sc.frame_set(f)
        r.filepath = os.path.abspath(path.replace("####", "%04d" % (f or 0))); bpy.ops.render.render(write_still=True)
    print("SHOOT %s: %.1f s a picture" % (r.filepath, (time.time() - began) / len(frames or [1]))); r.use_border = False
```

```python
sc = bpy.context.scene; sc.render.resolution_x, sc.render.resolution_y = 1280, 720
frame(objs, way=(.6, -1, .3), lens=70, safe=(.06, .08, .6, .92))    # room for words on the right
studio(objs); meter(); shoot("try.png", (640, 360), 24)             # small first, then look at it
shoot("part.png", (1920, 1080), 64, part=(.3, .3, .5, .5))          # a piece at full sharpness
```

- **Camera**: 70 to 100 mm for things, 35 to 50 for rooms and places. Eye height makes big things big. Look slightly down on small things. `frame()` with `frames=range(1, 97, 4)` holds a moving thing through the whole shot. `cam.data.dof.use_dof` with `aperture_fstop` 2.8 to 5.6 and `focus_object` draws the eye.
- **Arranging.** One thing is the most important, by size, contrast or light. It stands on a line at a third, not in the middle, unless it is symmetrical. Lead the eye with edges and light. Foreground, middle and back make depth; something dark and out of focus at the near edge helps. Leave room in the direction of look or travel. Avoid edges that just touch each other, and things that grow out of heads.
- **Moving the camera**: one move for a shot, with a slow start and end (ease over 10 to 20 frames), at the height of a person or on the path of a crane. 3 to 5 seconds for a look, 1 to 2 in action. A push in makes important, a pull out shows where we are. Turn round the thing by 15 to 40 degrees rather than a whole circle, unless a turntable is meant.
- **Light from three sides**: a big soft one 45 degrees to the side and above, a fill of a third to a fifth of it, and a bright narrow one from behind that draws the outline. Big lamp, soft shadow.
- **Metal and glass** show only their surroundings: give them large bright planes and dark ones beside them, and turn these until a band of light follows an edge.
- **Rooms** are lit from their windows and lamps; an area lamp in each window gives calm pictures. **Exposure** goes by `meter()`, not by all lamps. `.18` is day, `.05` night. Warmth: candle 1900 K, bulb 2700, daylight 5600 (`light.use_temperature`, `light.temperature`).
- **Colour**: `view="AgX"` for natural light, `"Khronos PBR Neutral"` for goods whose colour must be right, `"Standard"` for icons, textures and drawn looks. The background is calm, and clearly darker or lighter than the outline.
- **Cost**: samples 64 to try, 256 to 512 for the end; time goes with pixels and samples, so tell the user from the small one how long the full one takes. Noise in glass and corners: larger lamps, then more samples.
- **Several pictures**: always single files, so that a stop loses nothing (`shoot("f/a_####.png", frames=range(1, 121))`), then `film()`. A turntable turns an empty that carries the camera, or `studio(turn=...)`, with linear keys; leave out the last frame, which equals the first.

| For | Lens | Light | Background |
|---|---|---|---|
| a product | 85 to 100 | large soft from above, a bright strip at each side | white to light grey, soft shadow |
| a game asset to judge | 60 | even sky and one sun | neutral grey, with a scale |
| a figure | 70, at breast height | key from the side, strong rim | darker than the figure |
| a building | 24 to 35, camera level | low sun from the side | sky |
| a room | 20 to 28, at 1.4 m, level | windows, then lamps | open door or window gives depth |

Verticals stay upright when the camera is level; move the picture with `cam.data.shift_y` rather than tilting. **Passes** for somebody who edits further: `view_layer.use_pass_mist`, `use_pass_z`, `use_pass_ambient_occlusion`, `use_pass_cryptomatte_object`.

## 19. Sky, air and weather

First the direction of the light, then its brightness, then the air, then rain or snow, then colour.

- `daylight(40)` noon, `(6)` golden, `(-4)` blue hour, `(40, cloud=1)` grey day; always with `meter()`. Low sun gives long shadows, which are blue because the sky fills them.
- **Night** is contrast and not darkness: `night()`, outlines before a slightly lighter sky, and a few warm lamps where the eye should go. `meter(.05)`.
- **Fog**: `fog(sight)` by what one could still see: 5000 m haze, 1000 a damp day, 250 fog, 40 dense. `low=2` for fog on the ground, 10 for a valley. Rays of light need a strong lamp behind something with gaps, and a camera that looks toward it. Fog makes noise and takes many times longer: try it small. Cheap depth without rays: the pass `Mist`.
- **Rain** is seen before dark and against the light. A streak is as long as the speed (7 m/s) times the time the shutter is open, about 0.15 m. A few thin slanted streaks in the first 10 m are enough; what makes rain believable is `wet()` on the ground, drops running down and rings in the puddles. What does not soak (metal, glass, paint) stays as bright and only mirrors more: `wet(m, 0)`.
- **Snow** falls slowly (1 m/s), in flakes of 2 to 10 mm. `snow(m)` colours what looks up; real thickness of 5 cm and more is a second skin over those faces. None under roofs, less on steep and warm places, blown heaps on one side.
- **Lightning**: three or four cool flashes within 0.4 s, from one side, once or twice in a shot. **Dust** shows only in a beam.
- **For games** none of this is exported. Give masks in the vertex colours (red puddles, green snow), wet and dry values for the materials, and a sight distance: rain, fog and sky belong to the engine.

## 20. Drawn looks and the last touch

- **Flat bands**: `toon(m)` works in every engine and with every renderer, since it looks at the angle to one direction. It ignores cast shadows; `ShaderNodeShaderToRGB` after a diffuse shader, with a ramp behind it, has them, but only in EEVEE. Two or three bands. The shade gets a colour of its own, cooler, not black. Render with `view="Standard"`.
- Bands show every fault of the normals: on hard things add `WEIGHTED_NORMAL`; on faces take the normals of a smoother form (`DATA_TRANSFER` with `use_loop_data`, `data_types_loops={"CUSTOM_NORMAL"}`).
- **Lines**: `outline(o, .004)` on closed meshes, 2 to 6 mm for a person, and it goes along to a game after `apply`. Lines also inside, at creases and where things meet: `bpy.ops.object.grease_pencil_add(type="LINEART_SCENE")`, which needs a camera; they may flicker in motion.
- **The last touch** is small: `grade(exposure=.2, color=.95, bloom=.15)`. Bloom only from what is really bright, so leave `above` at 1 or higher. It is an effect of its own and can be switched off. In front of a photograph: `shoot(clear=True)`, then `CompositorNodeAlphaOver`, with the same direction of light, the same height of the camera and a shadow on the ground.
- When it goes on in another program: `MULTI_LAYER_IMAGE` with `OPEN_EXR_MULTILAYER` and the passes that were asked for, without `grade`.

## 21. Films, tracked shots and scans

```python
# film.py: join pictures, clips and sound into one film, and look at what was written.
import bpy, glob, os

def film(parts, out, fps=24, size=(1280, 720), fade=0, sound=None, still=2.0, text=None):
    """parts: film files, pictures (shown still seconds), or patterns such as shots/a_*.png. fade: frames in which one melts into the next."""
    sc = bpy.data.scenes.new("film"); r = sc.render; r.fps, r.fps_base, r.resolution_x, r.resolution_y, r.resolution_percentage = fps, 1, *size, 100; sc.view_settings.view_transform = "Standard"
    ed = sc.sequence_editor_create(); at, last = 1, None
    for i, p in enumerate(parts):
        files = sorted(glob.glob(os.path.abspath(p))); lane = 1 + i % 2
        if not files: raise FileNotFoundError(p)
        if files[0].lower().endswith((".mp4", ".mov", ".mkv", ".webm", ".avi")): s = ed.strips.new_movie("clip%d" % i, files[0], lane, at)
        else:
            s = ed.strips.new_image("clip%d" % i, files[0], lane, at)
            for f in files[1:]: s.elements.append(os.path.basename(f))
            if len(files) == 1: s.right_handle = at + round(still * fps)
            else: s.right_handle = at + len(files)
        if last and fade: ed.strips.new_effect("fade%d" % i, "CROSS", 3, at, length=min(fade, s.duration, last.duration), input1=last, input2=s)
        at, last = s.right_handle - (fade if i + 1 < len(parts) else 0), s
    sc.frame_start, sc.frame_end = 1, last.right_handle - 1
    if sound:
        s = ed.strips.new_sound("sound", os.path.abspath(sound), 5, 1); s.right_handle = min(s.right_handle, last.right_handle); s.volume = 1; s.keyframe_insert("volume", frame=max(1, s.right_handle - fps)); s.volume = 0; s.keyframe_insert("volume", frame=s.right_handle)
    if text: t = ed.strips.new_effect("text", "TEXT", 6, 1, length=min(3 * fps, sc.frame_end)); t.text, t.font_size, t.location = text, size[1] // 12, (.5, .12)
    i, f = r.image_settings, r.ffmpeg; i.media_type = "VIDEO"; i.file_format = "FFMPEG"; f.format, f.codec, f.constant_rate_factor, f.audio_codec = "MPEG4", "H264", "HIGH", "AAC" if sound else "NONE"
    r.filepath = os.path.abspath(out); r.use_file_extension = False; bpy.ops.render.render(animation=True, scene=sc.name)
    c = bpy.data.movieclips.load(r.filepath); print("FILM %s: %d x %d, %d frames (planned %d), %.1f s, %d kB" % (out, *c.size, c.frame_duration, sc.frame_end, sc.frame_end / fps, os.path.getsize(r.filepath) // 1024)); n = c.frame_duration; bpy.data.movieclips.remove(c); return sc, n
```

`film(["f/a_*.png", "title.png"], "out.mp4", fps=24, fade=8, sound="music.wav")`. Look at the first and the last picture, at each join, and at the length it prints. Sizes must be even numbers. Mixed frame rates: bring each clip to the rate of the film first. You cannot hear it: say so.

- **A camera from a real film** (tracking) needs the clip editor in an open window, not a script in the background. It wants a moving camera, fixed things in near and far, and the width of the sensor and the lens. An error under 0.5 pixels is not enough: put a simple thing on the ground and look whether it slides. Scale and ground are set by hand.
- **Scans made of splats** (`.ply` with `f_dc_0`, `opacity`, `scale_0`, `rot_0`, or `.spz`): from 5.3 `bpy.ops.wm.ply_import` and `bpy.ops.wm.spz_import` bring them in as point clouds of the type `GAUSSIAN_SPLAT`. They are no mesh: no UVs, no materials, no `check()`. Trim a copy by place, size or opacity, carefully, since faint ones carry hair and edges. Keep the source. A mesh export loses the look; a mesh for a game is built anew over it.
- **Ordinary scans**: millions of triangles, holes, light in the colour. `clean`, `quads`, `unwrap`, then bake colour and normals from the scan.

### Flat pictures: reference, sprites, icons

```python
# sheet.py: compare a model with a reference picture, and turn models into 2D: sprites, icons, sheets.
import bpy, math, os, tempfile
import numpy as np
from mathutils import Matrix, Vector
from deliver import seen
from look import nodes_of
from rig import show
from stage import add, shoot

def pixels(path):
    """A picture as an array of height x width x 4, top row first."""
    im = bpy.data.images.load(os.path.abspath(path)); p = np.empty(len(im.pixels), np.float32); im.pixels.foreach_get(p); w, h = im.size; bpy.data.images.remove(im); return p.reshape(h, w, 4)[::-1]

def keep(a, path):
    """Write such an array as a PNG."""
    im = bpy.data.images.new("out", a.shape[1], a.shape[0], alpha=True); im.pixels.foreach_set(a[::-1].astype(np.float32).ravel()); im.filepath_raw, im.file_format = os.path.abspath(path), "PNG"; im.save(); bpy.data.images.remove(im)

def flat(objs, way, size, samples=16, zoom=1.08, hold=None, lit=False):
    """A camera without perspective from that side, and with lit a light that always comes from the upper left of the picture."""
    sc = bpy.context.scene; turn = Vector(way).to_track_quat("Z", "Y"); p = hold if hold is not None else np.concatenate([seen(o) for o in objs if o.type == "MESH"]); mid = (p.min(0) + p.max(0)) / 2
    q = (p - mid) @ np.array(turn.to_matrix()); cam = add("flat", bpy.data.cameras.new("flat")); cam.data.type = "ORTHO"; cam.data.ortho_scale = (2 * np.linalg.norm(p - mid, axis=1).max() if hold is not None else 2 * np.abs(q[:, :2]).max()) * zoom
    far = float(np.linalg.norm(p - mid, axis=1).max()) + .1; cam.matrix_world = Matrix.Translation(Vector(mid) + turn @ Vector((0, 0, far * 2))) @ turn.to_matrix().to_4x4(); cam.data.clip_start, cam.data.clip_end = far / 100, far * 6; sc.camera = cam
    if lit:
        for name, to, power, wide in (("flat key", (-.6, .7, .8), 3.2, 15), ("flat fill", (.8, -.1, .6), .8, 60)):
            l = add(name, bpy.data.lights.new(name, "SUN")); l.data.energy, l.data.angle, l.rotation_euler = power, math.radians(wide), (turn @ Vector(to)).to_track_quat("Z", "Y").to_euler()
        if not sc.world: sc.world = bpy.data.worlds.new("flat"); nodes_of(sc.world, "BACKGROUND").inputs[1].default_value = .5
    return cam

def match(objs, picture, out, way=(0, -1, 0), plain=.12):
    """Lay the outline of the model over that of a reference seen from the same side: red is only in the reference, blue only in the model.
    The reference needs an even or a clear background. Prints the widths at ten heights, as shares of the whole height."""
    flat(objs, way, 512); hide = [o for o in bpy.context.scene.objects if o not in objs and not o.hide_render]
    for o in hide: o.hide_render = True
    tmp = os.path.join(tempfile.mkdtemp(), "m.png"); shoot(tmp, (512, 512), 4, clear=True)
    for o in hide: o.hide_render = False
    def outline(a, clear):
        m = a[..., 3] > .5 if clear else np.abs(a[..., :3] - np.median(np.concatenate([a[0], a[-1], a[:, 0], a[:, -1]]), 0)[:3]).max(-1) > plain
        y, x = np.where(m); m = m[y.min():y.max() + 1, x.min():x.max() + 1]; h = 400; w = max(1, round(m.shape[1] * h / m.shape[0]))
        return m[np.arange(h) * m.shape[0] // h][:, np.arange(w) * m.shape[1] // w]
    ref = pixels(picture); a, b = outline(ref, ref[..., 3].min() < .5), outline(pixels(tmp), True); w = max(a.shape[1], b.shape[1])
    a, b = (np.pad(m, ((0, 0), ((w - m.shape[1]) // 2, w - m.shape[1] - (w - m.shape[1]) // 2))) for m in (a, b)); s = np.ones((400, w, 4), np.float32)
    s[a & b, :3] = .55; s[a & ~b, :3] = (.9, .15, .1); s[b & ~a, :3] = (.1, .3, .95); keep(s, out); same = (a & b).sum() / (a | b).sum()
    wide = lambda m, k: m[k * 40:k * 40 + 40].sum(1).mean() / 400
    print("MATCH %.0f%% of the outline; from top to bottom, width in the reference > in the model: %s" % (same * 100, ", ".join("%.2f > %.2f" % (wide(a, k), wide(b, k)) for k in range(10)))); return same

def atlas(tiles, out, cols):
    """Pictures of one size, as arrays, in rows."""
    tiles = tiles + [np.zeros_like(tiles[0])] * (-len(tiles) % cols); keep(np.concatenate([np.concatenate(tiles[i:i + cols], 1) for i in range(0, len(tiles), cols)]), out)

def sprites(objs, out, ways=8, tilt=30, size=128, clip=None, frames=(1,), samples=32, view="Standard"):
    """A sheet for 2D games: a row for each direction, a column for each frame, all at the same scale, with clear background. tilt: how far
    the camera looks down (0 side, 30 isometric, 90 top). ways=1 with one frame is an icon; ways=(90,) the side alone. The first row shows the front, and the thing turns to its left."""
    hide = [o for o in bpy.context.scene.objects if o.type == "MESH" and o not in objs and not o.hide_render]; tiles, all_ = [], []; tmp = os.path.join(tempfile.mkdtemp(), "s.png"); t = math.radians(min(tilt, 89.9))
    arm = next((o.find_armature() for o in objs if o.type == "MESH" and o.find_armature()), None); act = bpy.data.actions[clip] if isinstance(clip, str) else clip
    at = lambda f: show(arm, act, f) if arm and act else bpy.context.scene.frame_set(f)
    for o in hide: o.hide_render = True
    for f in frames: at(f); all_.append(np.concatenate([seen(o) for o in objs if o.type == "MESH"]))
    ways = ways if hasattr(ways, "__len__") else [360 * k / ways for k in range(ways)]
    for w in ways:
        a = math.radians(w); flat(objs, (-math.sin(a) * math.cos(t), -math.cos(a) * math.cos(t), math.sin(t)), size, hold=np.concatenate(all_), lit=True)
        for f in frames:
            at(f); shoot(tmp, (size, size), samples, clear=True, view=view); tiles.append(pixels(tmp))
    for o in hide: o.hide_render = False
    atlas(tiles, out, len(frames)); print("SPRITES %s: %d rows (directions) x %d columns (frames) of %d pixels" % (out, len(ways), len(frames), size))
```

- `match([o], "ref.png", "over.png", way=(1, 0, 0))` compares with a reference from the side. Above 90 % the outline is right, below 80 % read the ten widths from top to bottom and change the numbers in the script. Photographs have perspective: 85 to 90 % is then all there is. It says nothing about the inside of the outline.
- `sprites([o], "walk.png", 8, 30, 128, "walk", range(0, 24, 3))` fills a sheet for a 2D game. All tiles share one scale and one middle, so nothing jumps. The last frame of a loop equals the first: leave it out. Eight directions for free movement, four for grids, one and a mirror for side views. 8 to 12 frames for a walk are plenty.
- **Small pictures want other models**: big heads and hands, thick limbs, few colours, strong steps between light and dark, no thin lines. Try at the real size at once. For a drawn look add `outline()` and `toon()` from section 20. For pixel art render at exactly the final size, `samples` high, and reduce to a palette of 16 to 32 colours; rendering large and shrinking makes mud.
- **Icons**: `ways=1`, 256 pixels, from slightly above and to the side, the thing fills 85 % of the tile; the same light and the same angle for the whole set. Look at them at 32 pixels beside each other.
- **Backgrounds in layers** for side views: render each depth alone with a clear background and the same camera without perspective, wider than the screen by the share it moves.
- **Sheets of effects**: smoke, fire and bursts as 4 x 4 or 8 x 8 tiles (`atlas`), white or grey with alpha, so that the engine colours them. The last tile is empty.

## 22. Large scenes, many files, tools for the user

- **Collections** order a scene: one for each thing, one for lights, one for helpers. Names say what it is, `Wall_Window_A`, not `Cube.014`. Copies that share a mesh cost little. A whole group is repeated with an empty whose `instance_type = "COLLECTION"` and `instance_collection` is the group.
- **Parents** keep a thing together: an empty at its foot, and all parts under it with `p.parent = empty; p.matrix_parent_inverse = empty.matrix_world.inverted()`.
- **Data without users is thrown away** when the file is saved and opened again: give what should stay without an object `use_fake_user = True`. Remove what is left over from your own tries.
- **Pictures** are outside the `.blend` unless packed: `bpy.ops.file.pack_all()`.
- Save versions: `asset_v02.blend` rather than writing over the only copy.
- **Parts from other files**: loading copies them; `link=True` keeps them tied to their source, and `o.override_create(remap_local_usages=True)` makes a linked one changeable. Paths inside a library are relative to the library: `bpy.path.abspath(im.filepath, library=im.library)`. Things for the asset browser: `o.asset_mark()`, then `o.asset_data.description` and `.tags.new("...")`.
- **Before you clean up** somebody's file, count what has no users. It may be an action or a material kept on purpose. Purge only on a copy or on request.

**The same job for many files**

**A whole cast or set.** Three kinds of files keep it in order: what all share (kit, palette, one skeleton, the rule of the body), one script for each thing, which holds only its own numbers and parts, and one that builds all or the ones named after `--`. Long assets are split by parts that can run alone and again: `00_materials`, `01_body`, `02_clothes`, `03_limbs`, `90_rig`, `99_export`; each throws away only what it made itself. Every step prints one line with numbers, such as points, triangles and gaps. Figures with one skeleton and the same bone names share all clips: change lengths with care, and look at hands and feet after it. When a strange number in a script mends a fault, write beside it what went wrong without it.

```python
# batch.py: the same job for many files, each in a Blender of its own, so that one bad file stops nothing.
# python3 batch.py job.py out_folder 2 "models/**/*.fbx"      job.py has: def job(path, out): ... return {...}
import glob, json, os, shutil, subprocess, sys
from concurrent.futures import ThreadPoolExecutor

INNER = """
import sys, json, os, bpy
job, path, out = sys.argv[sys.argv.index("--") + 1:]
sys.path.insert(0, os.path.dirname(os.path.abspath(job))); space = {"__name__": "job"}; exec(compile(open(job).read(), job, "exec"), space)
kind = os.path.splitext(path)[1].lower()
if kind != ".blend":
    for o in list(bpy.data.objects): bpy.data.objects.remove(o)
    {".glb": bpy.ops.import_scene.gltf, ".gltf": bpy.ops.import_scene.gltf, ".fbx": bpy.ops.import_scene.fbx, ".obj": bpy.ops.wm.obj_import, ".stl": bpy.ops.wm.stl_import, ".ply": bpy.ops.wm.ply_import}[kind](filepath=path)
print("RESULT " + json.dumps(space["job"](path, out) or {}))
"""

def one(path, job, out, limit=600):
    call = [os.environ.get("BLENDER", shutil.which("blender") or "blender"), "--background", "--factory-startup"] + [path] * path.endswith(".blend") + ["--python-exit-code", "1", "--python-expr", INNER, "--", os.path.abspath(job), path, out]
    try: run = subprocess.run(call, capture_output=True, text=True, timeout=limit)
    except subprocess.TimeoutExpired: return {"file": path, "ok": False, "error": "took too long"}
    found = [l[7:] for l in run.stdout.splitlines() if l.startswith("RESULT ")]
    if run.returncode or not found: return {"file": path, "ok": False, "error": (run.stderr or run.stdout).strip().splitlines()[-3:]}
    return {"file": path, "ok": True, **json.loads(found[-1])}

if __name__ == "__main__":
    job, out, count, *masks = sys.argv[1:]; out = os.path.abspath(out); os.makedirs(out, exist_ok=True)
    files = sorted({os.path.abspath(f) for m in masks for f in glob.glob(m, recursive=True)}); names = [os.path.splitext(os.path.basename(f))[0] for f in files]
    twins = {n for n in names if names.count(n) > 1}
    if twins: sys.exit("two files with one name would overwrite each other: " + ", ".join(sorted(twins)))
    with ThreadPoolExecutor(int(count)) as pool, open(os.path.join(out, "report.jsonl"), "w") as log:
        rows = []
        for r in pool.map(lambda f: one(f, job, out), files): rows.append(r); log.write(json.dumps(r) + "\n"); log.flush(); print("ok  " if r["ok"] else "BAD ", r["file"], r.get("error", ""))
    print("BATCH: %d files, %d bad, details in report.jsonl" % (len(rows), sum(not r["ok"] for r in rows)))
```

One Blender for each file, so that a broken one stops nothing. The results go into a new folder, never beside or over the sources. Try three files first, among them the most difficult one; look at pictures of these before you let it run over all. In the end compare the number of results with the number of inputs, and give the user the list of those that failed with the reason.

**An add-on**, when the user wants a button. A folder with two files, which is an extension since 4.2:

```toml
schema_version = "1.0.0"
id = "my_tool"
version = "1.0.0"
name = "My Tool"
tagline = "Says in one line what it does"
maintainer = "Name"
type = "add-on"
blender_version_min = "4.2.0"
license = ["SPDX:GPL-3.0-or-later"]
```

```python
# __init__.py of the add-on
import bpy

class MYTOOL_OT_lift(bpy.types.Operator):
    """Shown when the mouse rests on the button"""
    bl_idname, bl_label, bl_options = "mytool.lift", "Lift", {"REGISTER", "UNDO"}
    height: bpy.props.FloatProperty(name="Height", default=1.0, unit="LENGTH")

    @classmethod
    def poll(cls, context): return context.mode == "OBJECT" and bool(context.selected_objects)

    def execute(self, context):
        free = [o for o in context.selected_objects if o.is_editable and not o.lock_location[2]]
        if not free:
            self.report({"WARNING"}, "Nothing here can be moved"); return {"CANCELLED"}
        for o in free: o.location.z += self.height
        return {"FINISHED"}

class MYTOOL_PT_panel(bpy.types.Panel):
    bl_idname, bl_label, bl_space_type, bl_region_type, bl_category = "MYTOOL_PT_panel", "My Tool", "VIEW_3D", "UI", "My Tool"
    def draw(self, context): self.layout.operator("mytool.lift")

classes = (MYTOOL_OT_lift, MYTOOL_PT_panel)

def register():
    for c in classes: bpy.utils.register_class(c)

def unregister():
    for c in reversed(classes): bpy.utils.unregister_class(c)
```

Registering changes no scene, writes no file and asks no server. `execute` refuses before it has changed anything. Never keep an object in a variable between two calls. `unregister` takes back everything: classes, menus, keys, timers, handlers, properties. Test by registering twice, running it once rightly and once with nothing selected; then `blender --command extension validate my_tool` and `blender --command extension build --source-dir my_tool --output-dir dist`. Installing is up to the user.

## 23. When something goes wrong

| What you see | What it is |
|---|---|
| `context is incorrect`, `poll() failed` | an operator without the right mode, active object or selection: use `bpy.data` or `bmesh`, or `temp_override` |
| `StructRNA of type Object has been removed` | you kept a name for something that was deleted, joined or cut away: fetch it again by `bpy.data.objects["name"]` |
| changes to `location` do not show in `matrix_world` | `bpy.context.view_layer.update()` first |
| black or dark patches | faces inside out (`bmesh.ops.recalc_face_normals`), two faces in one place, or smooth shading over a hard edge |
| boolean leaves holes or eats everything | a mesh is not closed, or faces lie in the same plane: `check()` both, move the tool by a millimetre |
| a bevel looks uneven or folds over | the object had a scale: build at the right size with `place()`; or the bevel is wider than half the shortest edge |
| `fuse` lost thin parts | they are thinner than two voxels: smaller `voxel`, or keep them as parts of their own |
| metal is black, everything is pale | nothing to mirror: add a sky; sRGB numbers used as linear ones: `rgb()` |
| the baked picture is black | no active image node in the material, no UVs, or light baked where colour was wanted |
| colours missing in the engine | procedural nodes were not baked, or vertex colours are switched off in the material there |
| tiny or huge, lying on its side in the engine | scale not applied or the wrong axis settings: export with `export()` and check size and lowest point |
| the mesh explodes in a clip | points without weight, more than four bones to a point, or a scaled armature |
| `AttributeError: ... has no attribute` | another version: look into the table in section 3, then ask Blender for the properties |
| `KeyError: 'bpy_prop_collection[key]: key "..." not found'` | the name was translated, changed to `.001`, or the thing is in another scene: print the list |
| the script ends well but nothing was written | a relative path, or an operator that only warned: print the absolute path and whether the file exists |
| an object is there and not in the picture | not linked to a collection of this scene, `hide_render`, excluded, or behind the camera or its `clip_end` |
| all is grey or violet | no material, or a picture that is not found: `im.has_data`, `bpy.ops.file.find_missing_files` |
| a modifier does nothing | it stands in the wrong order, its target is empty, or its size is in the units of a scaled object |
| smooth things look faceted after joining | the other object had flat faces or its own normals: `shade()` again after `join` |
| UVs are wrong after joining | the layers had different names: call them all `UVMap` first |
| a picture comes out with no change | Blender still holds the old file: `im.reload()`, or another name |
| a render takes minutes | size, samples, fog, glass, or no `cycles.device` set; measure at a tenth of the pixels |
| memory runs out | pictures of 8192, copies made real, subdivision twice: look at counts before the render |
| an animation plays at the wrong speed | frames were meant for another rate: set `render.fps` before the first key |
| the cloth or the smoke does not move | it was not played from the first frame, or the old cache is still valid |
| `quads` gives back the old mesh, or says CANCELLED | faces without area, holes or crossing skins: a `voxel` first, a little finer |
| knees or elbows snap in one frame | the place is farther than the limb is long: read what `play()` says |
| a limb turns over on its way | its pole lies in line with the limb: choose `bend` clearly to one side |
| eyes behind a clear lid are hidden or grey | the inner wall reflects: `clear()`, one object for the clear parts |

A name of the kit that is not found has not been imported: `grep -n "def name" *.py` says from which file.

If the same step fails twice, run it alone on a cube and print what it gives. Do not guess a third time.

## 24. Before you say it is done

- Each word about the look in the wish (style, age, mood) can be pointed at in the picture. That no check finds a fault does not mean that it is what was asked for.
- You have looked at the newest picture, from all sides.
- A stranger would recognise it, its size is right beside a person, and nothing hovers, flickers or pokes through.
- `check()` and `fit()` name no problem, or you can say why one is meant (open edges of a thin sheet).
- It stands on z = 0, its origin is where the engine or the user needs it, the front looks along -Y.
- The triangles, materials and textures are within the plan.
- The file was read back with `same()`: points, materials, bones and clips are what you expect. If an engine is at hand, import it there and take a picture.
- Everything the user named is there. Read the wish once more, word for word, and tick each part of it.
- The script runs from nothing to the end and gives the same thing again.

Then tell the user in a few lines: what you made and where the files are (`.glb`, `.blend`, script), its size, triangles and clips with their speeds, what you decided on your own, and what is not done or only rough. Show the picture.

Parts of sections 3 and 7 to 23 follow topics of blender-skills by EL4CTEO (MIT licence), rewritten and with tools of their own.

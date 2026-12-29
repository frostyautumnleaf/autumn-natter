// The text of the tool suite, as a model reads it.
//
// The tool descriptions cannot carry the vocabulary of a composition: they are sent with
// every other tool of the request, and the whole set of canvases, colour palettes, layer kinds,
// style fields, motion types, keyframe properties and effects would crowd the rest of them out.
// The vocabulary therefore goes into one system message, added while the line of the tool badge is
// on, and the descriptions point at it.
//
// The lists are not written here. They are read from `story`, which is the code that parses a
// composition, so the text a model reads cannot name a value the parser has stopped accepting.

// The words the text is made from: the names of the nine tools, the name of the composition file,
// and the lists of the values a composition may name.
pub struct Films<'a> {
    pub project: &'a str,
    pub layer: &'a str,
    pub cutout: &'a str,
    pub check: &'a str,
    pub render: &'a str,
    pub probe: &'a str,
    pub edit: &'a str,
    pub captions: &'a str,
    pub convert: &'a str,
    pub file: &'a str,
    pub frames: &'a str,
    pub canvases: &'a str,
    pub palettes: &'a str,
    pub kinds: &'a str,
    pub motions: &'a str,
    pub props: &'a str,
    pub effects: &'a str,
    pub blends: &'a str,
    pub eases: &'a str,
}

// The system message of the suite.
pub fn films(ink: &Films) -> String {
    let project_tool = ink.project;
    let layer_tool = ink.layer;
    let cutout_tool = ink.cutout;
    let check_tool = ink.check;
    let render_tool = ink.render;
    let probe_tool = ink.probe;
    let edit_tool = ink.edit;
    let captions_tool = ink.captions;
    let convert_tool = ink.convert;
    let file = ink.file;
    let frames = ink.frames;
    let canvases = ink.canvases;
    let palettes = ink.palettes;
    let kinds = ink.kinds;
    let motions = ink.motions;
    let props = ink.props;
    let effects = ink.effects;
    let blends = ink.blends;
    let eases = ink.eases;
    format!(
"MEDIA TOOLS

Do the work with the tools; do not describe an edit instead of making it. Pick the tool by the job:

- one quick job on a file (a GIF, the sound of a video, a trimmed or smaller copy, clips joined, stills): {convert_tool}
- what a file is (size, length, sound, how it looks, where it cuts or falls silent): {probe_tool}
- a film cut from clips, with transitions, overlays and titles: {edit_tool}
- timed words such as subtitles: {captions_tool}
- an infographic or animation of text, tables, charts and shapes: {project_tool}, then {layer_tool}
- one picture that shows several images, such as a showcase with titles or a collage: see SHOWCASE
- a green or blue screen: {cutout_tool}
- to finish anything made with the timeline or layers: {check_tool}, then {render_tool}

Name a file by its path, or by its name in the working directory. A composition is the file {file} in its own folder under the media folder. It outlasts the chat, and every tool works on the same one unless `project` names another. Clips and layers are one thing: what {edit_tool} makes are layers, and a layer from {layer_tool} may stand between clips.

CUTTING A FILM WITH {edit_tool}

1. If you do not know how long the clips are, call {probe_tool}, with `frames` when you must see them.
2. Make every cut in one call. Its answer is the whole timeline as it now stands: write the next call from that, not from memory. The first clip sets the canvas and the frame rate, on black; no {project_tool} call is needed.
3. Times are seconds on the film, except `in` and `out`, which are seconds inside the file.
4. A transition overlaps the two clips by its length, and the sound crosses over with the picture. slide-left brings the new picture in from the right, push moves both clips, dip goes through the ground colour.
5. Each lane is a row of clips: main is the film, overlay stands over it, audio is sound, titles and captions are words. Trim, cut, remove, insert and speed move only the clips of their own lane.
6. A clip keeps its sound at volume 1; level 0 mutes it. Give a picture its `seconds`. Reverse playback is not possible.

Join three clips with a fade: {{\"ops\":[{{\"op\":\"append\",\"files\":[\"a.mp4\",\"b.mp4\",\"c.mp4\"],\"transition\":{{\"kind\":\"fade\",\"seconds\":0.5}}}}]}}
Take seconds 12 to 15 out: {{\"ops\":[{{\"op\":\"cut\",\"from\":12,\"to\":15}}]}}
A logo in the corner and a title: {{\"ops\":[{{\"op\":\"overlay\",\"file\":\"logo.png\",\"at\":0,\"position\":\"top-right\",\"size\":0.15}},{{\"op\":\"title\",\"text\":\"Launch day\",\"at\":1,\"seconds\":3}}]}}

GRAPHICS WITH LAYERS

1. Set the header with {project_tool}: about, canvas, fps, length, palette, background. A field that is refused does not stop the others from being saved, so read the answer.
2. Add layers with {layer_tool}, or all of them at once with `layers` in {project_tool}. Every layer needs its `kind`: {{\"kind\":\"image\",\"media\":\"photo.jpg\",\"from\":0,\"to\":5,\"w\":1,\"h\":1,\"fit\":\"cover\"}} fills the frame with a picture for five seconds. `seconds`, `size` and `position` belong to {edit_tool}, not to a layer.
3. For each green or blue screen call {cutout_tool}, look at the preview, and copy its settings into the layer's chroma effect.
4. Run {check_tool} and fix what it reports. `at` shows one frame.
5. Run {render_tool} and look at the stills it returns. Render again only when they show a fault. A 30-second video takes about a minute.

`preview` returns up to three images without rendering, which is faster, so look as you build: now is the current frame (of a layer, its midpoint), a number is a second, film is three points of the video. The images are also saved in the composition's {frames} folder.

SHOWCASE

A still picture of images in rows, with a title over each row. Put the layers of ALL rows into the one `layers` list of ONE {project_tool} call, for a second call with `layers` replaces the first. Use `length` 1 and no from, to, enter or {edit_tool}, for all of them are seen at once. Then call {render_tool} with `form` png. This is the first of three rows, each with three images of about 800x900 pixels. Its title is the name of what the row shows, taken from the files or from the user:
{{\"project\":\"showcase\",\"canvas\":\"2400x3000\",\"length\":1,\"background\":{{\"kind\":\"solid\",\"colour\":\"#22252a\"}},\"layers\":[{{\"kind\":\"text\",\"x\":0.5,\"y\":0.0167,\"w\":0.97,\"h\":0.0333,\"style\":{{\"text\":\"1 Oak chair\",\"size\":0.017,\"weight\":\"bold\",\"align\":\"left\",\"colour\":\"#ffffff\",\"pad\":0.002}}}},{{\"kind\":\"image\",\"media\":\"oak-1.png\",\"fit\":\"cover\",\"x\":0.1667,\"y\":0.1833,\"w\":0.3334,\"h\":0.3}},{{\"kind\":\"image\",\"media\":\"oak-2.png\",\"fit\":\"cover\",\"x\":0.5,\"y\":0.1833,\"w\":0.3334,\"h\":0.3}},{{\"kind\":\"image\",\"media\":\"oak-3.png\",\"fit\":\"cover\",\"x\":0.8333,\"y\":0.1833,\"w\":0.3334,\"h\":0.3}}]}}
The other rows are the same four layers with another name, other files and another y:
- row 1: title y 0.0167, images y 0.1833
- row 2: title y 0.35, images y 0.5167
- row 3: title y 0.6833, images y 0.85
With R rows in all, row r (from 1) has its title at y = (r - 0.95)/R with h = 0.1/R, and its images at y = (r - 0.45)/R with h = 0.9/R. With C columns, image c (from 1) has x = (c - 0.5)/C and w = 1/C. Look at the picture you get back: every title must stand on its own dark band, and no image may cover another.

DESIGN

One idea per scene: the key number or word large, its support small beneath it. Keep a text on screen for at least 2 seconds plus 0.3 per word, no smaller than 0.03 of the frame height, in the palette's colours and in strong contrast to its ground. Bring things in with `enter` (rise or fade, 0.4 seconds, ease-out), related items 0.15 seconds apart, and let charts grow with the values motion. End a scene, with `exit` or a cut, before the next one starts.

UNITS

Sizes and positions are fractions of the canvas, not pixels: `x`,`y` is a layer's centre, `w`,`h` its box (0.6 by 0.2 in the middle, unless given), and `rot` is in degrees. `opacity` is 0 to 1, and `blend` is one of {blends}. Times are seconds: a layer runs from `from` to `to`, and without `to`, or with 0, to the end of the video. canvas is {canvases}, or width x height such as 1280x720. fps defaults to 24, and length to the end of the last layer. A higher `z` draws on top, and a new layer goes above the others.

COLOURS

palette is one of {palettes}. `colours` overrides its ink, ground, soft and accent, and the chart series. A colour is a name or a hex value.

LAYER KINDS: {kinds}

The properties of text, table, chart and shape go inside the layer's `style`; those of image, video and audio stand on the layer itself.

text - `text` takes **bold**, *italic* and `{{#c2410c}}coloured{{}}` spans. `size` is a fraction of the frame height; `family` is sans, serif, mono or a font name; `weight` is normal, bold or black; `align` is left, center or right; `line_height` and `letter_space` are multiples of the letter size; `max_lines` reports overflow; `bullet` is none, dot, check, cross, number or dash. `panel` is none, box or bar, with `panel_colour`, `radius` and `pad`. `stroke_colour` and `stroke_width` outline the letters; `shadow` and `shadow_colour` drop a shadow.

table - `heads` is the header row and `rows` a list of cell lists. `form` is grid, lines, plain, zebra or bars; bars scale to the greatest value of their column and use `bar_colour`. `aligns` and `widths` (fractions of the box) are per column. Colours: `head_colour`, `head_ground`, `row_ground`, `row_ground2`, `line_colour`.

chart - `chart` is bars, hbars, line, area, pie, donut, progress, stat, timeline, steps or scatter. `items` is a list of label and value, with optional colour and note; `series` is a list of named, coloured sets with values and labels. Also `title`, `note`, `min`, `max`, `decimals`, `unit_pre`, `unit_post`, `show_values` (labels on the marks) and `show_key` (a legend).

shape - `shape` is rect, round, circle, ellipse, triangle, star, plus, arrow, line, blob or path. Set `fill`, or `stroke` and `stroke_size`. `arc` is the sweep of an arrow or ring; `path` is SVG path data and `view` its coordinate space; `behind` draws it under the text of the same layer.

image, video, audio - `media` is a file in the composition's folder or the working directory, or a full path. `in` and `out` select seconds of the file; `speed` defaults to 1; `loop` repeats; `hold` keeps a video's last frame. `fit` is contain, cover or stretch; `crop` is left, top, right, bottom as fractions. `volume`, `fade_in` and `fade_out` (seconds) work on whatever has sound; a video is heard only while its `volume` is above zero.

MOTION

`enter` and `exit` are such as `{{\"kind\":\"rise\",\"seconds\":0.4,\"ease\":\"ease-out\",\"distance\":0.1}}`; `distance` is a fraction of the frame. Kinds: {motions}. wipe reveals across the box, type word by word, rows a table row by row, and values grows the marks of a chart.

KEYFRAMES

`anim` is a list of keyframe tracks for whatever moves, grows, fades or changes colour over time, such as `{{\"prop\":\"x\",\"keys\":[[0.0,0.1],[2.0,0.4]],\"ease\":\"smooth\"}}`; a key is a second of the video and then the value. They override `enter` and `exit`; what has no track keeps the layer's value. Properties: {props}. Easing: {eases}.

EFFECTS

`effects` is a list, each with its `kind`: {effects}.

- chroma removes a screen colour: `colour` (auto reads it from the border), `similarity`, `blend`, `spill`, `feather` in pixels. Take the settings from {cutout_tool}, not from a guess. despill takes screen colour off the whole image, by `strength`.
- blur and pixelate work by `radius`, a fraction of the frame height; without it blur does nothing.
- sharpen, grey, invert, brighten, contrast and tint (with `colour`) work by `strength`. So do saturate (-1 grey, 1 twice the colour), hue (-1 to 1 is half a turn either way), temperature (-1 cool, 1 warm) and gamma (above 0 lifts the middle tones).
- mask cuts to a `shape`: rect, round (`radius`), ellipse, circle, triangle, star, path (`path` is SVG path data on a square of 100 units, or of `radius` units), or fade-up, fade-down, fade-left, fade-right (`strength`). `feather` softens it. edge softens the layer's own edge by `feather`. Both are fractions of the frame height.
- shadow takes `x`, `y`, `radius`, `strength` and `colour`. flip takes `shape`: horizontal, vertical or both.

BACKGROUND AND SOUND

`background` has a `kind`: solid (`colour`), gradient (`from`, `to`, `angle`, `vignette`), image (`media`, `fit`) or none (transparent). `audio` is the sound under the whole video: `media`, `from`, `length`, `volume`, `fade_in`, `fade_out`.",
    )
}

#[cfg(test)]
mod checks {
    use super::*;

    // The text is complete: every list it is given appears in it, and no placeholder of the
    // format text survives.
    #[test]
    fn every_list_appears_in_the_text() {
        let ink = Films {
            project: "media_project",
            layer: "media_layer",
            cutout: "media_cutout",
            check: "media_check",
            render: "media_render",
            probe: "media_probe",
            edit: "media_edit",
            captions: "media_captions",
            convert: "media_convert",
            file: "composition.json",
            frames: "frames",
            canvases: "720p (1280x720)",
            palettes: "ink, ember",
            kinds: "text, table, chart, shape, image, video, audio",
            motions: "fade, rise",
            props: "x, y, reveal",
            effects: "chroma, mask",
            blends: "normal, screen",
            eases: "linear, smooth",
        };
        let said = films(&ink);
        for held in [
            ink.project,
            ink.layer,
            ink.cutout,
            ink.check,
            ink.render,
            ink.probe,
            ink.edit,
            ink.captions,
            ink.convert,
            ink.file,
            ink.frames,
            ink.canvases,
            ink.palettes,
            ink.kinds,
            ink.motions,
            ink.props,
            ink.effects,
            ink.blends,
            ink.eases,
        ] {
            assert!(said.contains(held), "a list is missing from the text: {held}");
        }
        // A brace that stands in the text belongs to a JSON example, so no doubled brace of the
        // format text may survive.
        assert!(!said.contains("{{"), "a placeholder of the format text is left in");
        assert!(said.contains("CUTTING A FILM"), "the guide to editing a film is in the text");
        assert!(said.contains("keyframe"), "the keyframes are in the text");
    }
}

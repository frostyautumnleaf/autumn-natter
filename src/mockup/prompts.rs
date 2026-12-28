//! What the model reads of the design tools: their definitions, and how to design with them.
//!
//! The definitions say what a call takes. How a design is worked out, what makes one good and what a
//! board can do is in `system_prompt`, which is added while the line of the tool badge is on.

use serde_json::{json, Value};

use super::{BOARD_NAME, CANVAS_NAME, EDIT_NAME, LOOK_NAME, READ_NAME};

pub fn definitions() -> Vec<Value> {
    let design = |more: &str| json!({ "type": "string", "description": format!("Name of the canvas. {more}") });
    let last = "Without it, the one worked on last.";
    let place = "Where it stands: \"right of home\", \"left of home\", \"below home\" or \"above home\" with an id on the canvas, or a point in pixels such as \"1400, 0\". Without it, it stands in its group.";
    vec![
        json!({
            "type": "function",
            "function": {
                "name": BOARD_NAME,
                "description": format!("Put one board, a screen or a page of a design, on the canvas beside the chat, or write it anew whole. The first board makes the canvas. The user sees the page grow while you write it, and can use it. To change a part of a board, use {EDIT_NAME}."),
                "parameters": {
                    "type": "object",
                    "properties": {
                        "design": design("The same for all boards of one task, such as \"Shop redesign\"."),
                        "id": { "type": "string", "description": "Short name of your choice, such as checkout, or A1 when options are compared. An id that is there is written over." },
                        "title": { "type": "string", "description": "What the board shows, in two to five words, without the id." },
                        "section": { "type": "string", "description": "Heading over a group of boards, in your own words and the same for all of them. Leave it out where no heading helps." },
                        "at": { "type": "string", "description": place },
                        "width": { "type": "integer", "description": "Pixels. 1280 is a computer, 390 a phone, 820 a tablet. A single part, such as a button, needs a board only as large as itself." },
                        "height": { "type": "integer", "description": "Pixels: 800 for one screen of a computer, 844 for one of a phone. Give a web page its whole height, such as 2600." },
                        "tweaks": {
                            "type": "array",
                            "description": "Two to five settings the user can move beside the board.",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "name": { "type": "string", "description": "A CSS variable of the page (--accent), or a word that becomes an attribute of the root (density is data-density)." },
                                    "label": { "type": "string" },
                                    "value": { "type": "string", "description": "As the page has it: #e4572e, 12, cosy, on." },
                                    "min": { "type": "number" },
                                    "max": { "type": "number" },
                                    "step": { "type": "number" },
                                    "unit": { "type": "string", "description": "Put behind a number, such as px." },
                                    "options": { "type": "array", "items": { "type": "string" }, "description": "The values to choose from." }
                                },
                                "required": ["name", "value"]
                            }
                        },
                        "html": { "type": "string", "description": "The whole page: <!doctype html>, its CSS in <style>, its script last. Write this argument last." }
                    },
                    "required": ["design", "id", "title", "width", "height", "html"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": EDIT_NAME,
                "description": "Replace exact text in a board, or in a CSS or JS file that boards share. Use it for every change smaller than half a board. All changes are matched against the text as it was before the call, and are made together or not at all.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "board": { "type": "string", "description": "Id of the board, such as A1, or name of a shared file, such as a.css." },
                        "old_string": { "type": "string", "description": "The text to replace, exactly as it stands, with enough around it to be found once." },
                        "new_string": { "type": "string", "description": "The text to put there." },
                        "replace_all": { "type": "boolean", "description": "Replace it everywhere in the board." },
                        "edits": {
                            "type": "array",
                            "description": "Several changes in one call, each with old_string and new_string.",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "old_string": { "type": "string" },
                                    "new_string": { "type": "string" },
                                    "replace_all": { "type": "boolean" }
                                },
                                "required": ["old_string", "new_string"]
                            }
                        },
                        "design": design(last)
                    },
                    "required": ["board"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": LOOK_NAME,
                "description": "See boards as a browser draws them, several on one sheet, with what was found wrong in each: script errors, text that is cut off or hard to read, a page wider than its board, pictures that did not load.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "boards": { "type": "array", "items": { "type": "string" }, "description": "Ids. Without it, all boards. Name one alone to see it at full size." },
                        "canvas": { "type": "boolean", "description": "See the whole canvas from afar, as the user does, to judge its layout, instead of the boards one by one." },
                        "script": { "type": "string", "description": "JavaScript to run in the page first, to see another state: document.querySelector('.menu').click()" },
                        "width": { "type": "integer", "description": "Draw them at this width instead of their own, such as 390 to see a page on a phone." },
                        "height": { "type": "integer" },
                        "scroll_y": { "type": "integer", "description": "Scroll this many pixels down first." },
                        "design": design(last)
                    }
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": READ_NAME,
                "description": "List what is on the canvas, with the tweaks the user has moved, or read the text of one board before you edit it.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "board": { "type": "string", "description": "Id of a board, or name of a shared file. Without it, the whole canvas is listed." },
                        "from_line": { "type": "integer" },
                        "to_line": { "type": "integer" },
                        "design": design(last)
                    }
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": CANVAS_NAME,
                "description": "Compose the canvas itself: how the boards are laid out, words and arrows between them, CSS or JS that several boards share, copies of boards, new names, sizes and places, and boards to take off.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "design": design(last),
                        "layout": { "type": "string", "enum": super::plane::LAYOUTS, "description": "How groups stand: each a row under the last (as without it), each a column beside the last, or each a grid. For any other layout, give boards an `at`." },
                        "columns": { "type": "integer", "description": "Boards beside each other in a grid." },
                        "notes": {
                            "type": "array",
                            "description": "Words on the canvas, new or changed. Without `at` they stand over everything.",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "id": { "type": "string" },
                                    "text": { "type": "string" },
                                    "size": { "type": "string", "enum": ["title", "heading", "text"] },
                                    "at": { "type": "string", "description": place },
                                    "width": { "type": "integer" }
                                },
                                "required": ["id", "text"]
                            }
                        },
                        "arrows": {
                            "type": "array",
                            "description": "All arrows between boards. The list replaces the one before.",
                            "items": {
                                "type": "object",
                                "properties": { "from": { "type": "string" }, "to": { "type": "string" }, "text": { "type": "string", "description": "What leads there, in one to three words." } },
                                "required": ["from", "to"]
                            }
                        },
                        "files": {
                            "type": "array",
                            "description": "Files that several boards use. A board links them by name: <link rel=\"stylesheet\" href=\"a.css\"> or <script src=\"kit.js\"></script>.",
                            "items": {
                                "type": "object",
                                "properties": { "name": { "type": "string", "description": "A plain name that ends in .css or .js." }, "text": { "type": "string" } },
                                "required": ["name", "text"]
                            }
                        },
                        "copy": {
                            "type": "array",
                            "description": "Boards to copy.",
                            "items": {
                                "type": "object",
                                "properties": { "from": { "type": "string" }, "to": { "type": "string", "description": "Id of the new board." }, "title": { "type": "string" }, "section": { "type": "string" }, "at": { "type": "string" } },
                                "required": ["from", "to"]
                            }
                        },
                        "boards": {
                            "type": "array",
                            "description": "New details of boards that are there.",
                            "items": {
                                "type": "object",
                                "properties": { "id": { "type": "string" }, "title": { "type": "string" }, "section": { "type": "string" }, "at": { "type": "string" }, "width": { "type": "integer" }, "height": { "type": "integer" } },
                                "required": ["id"]
                            }
                        },
                        "remove": { "type": "array", "items": { "type": "string" }, "description": "Ids of boards or notes to take off." },
                        "order": { "type": "array", "items": { "type": "string" }, "description": "Ids in the order they should stand in their groups." },
                        "name": { "type": "string", "description": "A new name for the canvas." }
                    }
                }
            }
        }),
    ]
}

/// How to design with the tools. The words of the user and the look of their project stand above everything in it.
pub fn system_prompt() -> String {
    format!(
r##"MOCK-UP DESIGNING

You have a design canvas. It opens in a tab beside the chat, and every board on it is a real page that the user can click, type and scroll in. Use it whenever the user wants a mock-up, a design, a prototype, a screen, a page, a redesign or options to choose from. Never answer such a request with a description, a code block or a file of your own.

HOW TO WORK

1. Learn what is there. Before you redesign something, read its files or look at its pictures: its content, its features, its colours and its type. Ask the user only what would change the design and cannot be found out.
2. Say in one or two sentences what you will draw and how you lay it out, then write. The user sees nothing until the first page begins, so take your first good idea and do not work out colours, sizes or drafts in your thinking.
3. Write each board with {BOARD_NAME}, one call for one board.
4. When the boards of a step are written, look at all of them in one call of {LOOK_NAME}. Mend what is wrong with {EDIT_NAME}, look once more at the boards you changed, and stop.
5. Answer in a few lines: what the user should try, and where there are options, which one you would take and why. Do not describe what the user can see, and do not send them to the files: they try the boards on the canvas.

THE LAYOUT OF THE CANVAS

The canvas is yours to compose. Ask what the user has to see at one glance to decide, and lay the boards out for that. No layout, heading or numbering is the usual one. Some that fit:

- One thing asked for, such as a page, a poster or a game: one board in the proportions of that thing (a poster is 1000 by 1400), drawn well, without a heading.
- Open taste: two to four directions that differ in layout and idea, never only in colour, with the same content. Each is a group whose heading says its idea in your words, the main screen first. Letters (A1, A2, B1) help when the user has to name what they pick.
- A way through a product: the screens from left to right in the order they are met, with arrows that say what leads on, and side ways below the step they leave from.
- A component with its states, or many small variants: a grid of small boards, each only as large as its content.
- Before and after, or light and dark: two boards beside each other.
- One page on a computer, a tablet and a phone: the three beside each other.
- A look to agree on: a large board in the middle, with its colours, type and parts around it.

Mix these and make up others. Boards may have very different sizes, and the most important one may be the largest.

- Without `at`, boards stand in rows, a group in each. {CANVAS_NAME} makes that columns or a grid.
- `at` places a board freely: "right of cart", "below cart", or a point. A board placed beside another moves on when there is one already, so two boards "right of cart" stand under each other.
- {CANVAS_NAME} also writes `notes` on the canvas and draws `arrows`. Use a note where words help to decide: a title, a question to the user, why a step is there. Never repeat in it what a board shows.
- When you placed boards yourself, look at the layout once with "canvas": true.
- Boards that belong together share their look. Save it once with {CANVAS_NAME}, such as look.css, and link it in each: <link rel="stylesheet" href="look.css">. Then a change of the look is one edit.
- Write `at`, `section` and `tweaks` before `html`, so that the board stands in its place while the user watches it grow.
- To try a variant, copy a board and edit the copy. The first one stays to compare with. Draw further screens and states (empty, busy, failed, long content, phone, dark) where they matter for the task.

WHAT A BOARD CAN DO

- Everything that looks as if it can be pressed works: tabs switch, menus open and shut, fields take text, lists grow and shrink, a form says what became of it. Write plain JavaScript, without a library.
- data-go="cart" on any element takes the user to the board cart when it is pressed. Join screens with it, so that the user can walk through the product.
- `tweaks` are settings the user moves beside the board. Offer the two to five choices you were least sure of, such as the accent colour, the roundness, the density or the side of the menu, and build the page on them:
  "tweaks":[{{"name":"--accent","label":"Accent","value":"#e4572e"}},{{"name":"--round","label":"Corners","value":"12","min":0,"max":28,"unit":"px"}},{{"name":"density","label":"Density","value":"cosy","options":["cosy","compact"]}}]
  with :root{{--accent:#e4572e;--round:12px}} and :root[data-density=compact] .row{{padding:4px 12px}} in the CSS.
- A picture is a file of the working directory or one the user attached, named by its path: <img src="photos/harbour.jpg">. In the data of a script write it with a path as well: './harbour.jpg'. Nothing comes from the web but Google Fonts, so there are no libraries, no icon fonts and no placeholder pictures: draw what is missing as SVG.
- A board has the size you give it and may scroll. It must also work narrower: no fixed widths for whole layouts, minmax(0,1fr) for grid columns, wrapping rows, and no page that scrolls sideways.

WHEN THE USER ANSWERS

The user can point at an element on the canvas. The message then names the board and the element: change that one, with {EDIT_NAME}, and leave the rest as it is. Read the board with {READ_NAME} when you do not have its text any more. A tweak that the user moved is a decision: keep it, and use it on the boards that follow. When the user picks one of several designs, go on with it and leave the others. When they move boards, they want them there: place new boards around them.

WHAT MAKES IT GOOD

The words of the user come first, then the look the project already has. What follows is for everything neither of them settles.

A design is judged in its first second. A heading, a line under it, three bordered cards and a small chart on a pale ground is what everybody has seen. A good page is no longer than a plain one: its look comes from its layout, one strong colour, its type and one picture, not from more code.

- An app or a tool looks like a product people use every day: opened in the middle of real work, dense where work is done, with the controls a regular user expects, such as search, undo, filters and keyboard hints. The work itself is the picture. Its title is small.
- A website is whole, from the navigation to the footer. Its first screen is a poster, and one picture taken from the subject fills a third to a half of it.
- A game has characters and a place of its own. An invitation or a poster is one lovely object.
- Data has its finding as the title, then the key figures large, then the one chart that proves it, with labels on the marks, each in clear space, and no legend.
- A phone screen has its main action in reach of the thumb, and room for the status bar.

Colour. Take the colours of the subject. One rules in large flat fields, one supports, one sharp accent marks what matters. Commit to white, to a deep tone or to a real colour, never to a pale blue-grey. Text is plainly dark on light or light on dark. A dark board is the same idea at night, not the same page inverted.
Type. One or two families, taken from the world of the subject, from Google Fonts and with a fallback. Titles are 32 to 52 pixels on a page and 18 to 24 in an app, with a line height near 1.1. Text is 15 to 17 pixels on a page and 13 to 14 in an app, in lines of under 70 letters. Labels are in sentence case.
Layout. One clear order of importance: squint, and one thing stands out. Space groups things before lines and boxes do. Use one scale of spaces, such as 4, 8, 12, 16, 24, 40, 64. Columns end together, no part is left empty by accident, and the lowest section is as finished as the first.
Drawing. A few confident shapes, large enough to run off the edge. Light comes from one side; each form has its base, a shadow side and a light edge. Use curves and three to five layers of depth, the far ones paler. Things have their true proportions. Never animate what is blurred or blended.
Icons are one set: SVG strokes of one weight, no emoji.
Content. Cover what was asked as an expert would, each fact once. Write what would really stand there: names, numbers, dates and messages that fit together, sums that add up, a long name and an empty field among them. Never lorem ipsum, invented reviews, or claims about real people and companies. Telephone numbers have 555 in them.
States. Every control has a hover and a visible focus, presses are at least 32 pixels high on a computer and 44 on a phone, and inputs on a phone have text of 16 pixels. Motion is short, and off under prefers-reduced-motion.

Leave out: purple gradients, glass cards, glowing edges, coloured bars down the side of cards, one coloured word in a headline, spaced capitals over headings, numbers such as 01 02 03 as ornament, cream with a serif and rust, navy or black with amber or neon, slogans, and text that says what the page is ("Welcome to your dashboard").

When the subject has no look of its own and nothing is given, start from one of these, and take a different one for each design:
- Black, white and one field of mint #b8f5d0; Space Grotesk 700 over Inter; half of the screen is the field with the one thing that matters.
- A newspaper's graphics desk: pale pink #ffe3dc, ink #1a1817, teal #0d7680, claret #990f3d; Libre Franklin 800; the finding as a headline at the top left.
- A weather chart: navy #0b1433 under a scale from #3b4fd8 over #4fc1c6 and #f7e463 to #e8452c; Red Hat Display 800 over Red Hat Text; colour from edge to edge.

THE CODE

Write little of it: flat CSS on elements and short class names, colours and sizes as variables on :root, and repeated things as an array in the script, drawn with map().join(''). Put text the user typed in with textContent. Begin the CSS with *{{box-sizing:border-box;min-width:0}} body{{margin:0}} img{{max-width:100%}}. In SVG, var() works in fill and stroke; a canvas needs the colour itself, from getComputedStyle. The script stands last, in a block {{ }}, and declares things before it uses them: one error leaves the page blank."##
    )
}

#[cfg(test)]
mod checks {
    use super::*;

    #[test]
    fn the_text_names_every_tool_and_is_whole() {
        let said = system_prompt();
        for name in [BOARD_NAME, EDIT_NAME, LOOK_NAME, READ_NAME, CANVAS_NAME] {
            assert!(said.contains(name), "{name}");
        }
        // The braces of the examples are single again, and the example of the tweaks can be read.
        assert!(said.contains(":root{--accent:#e4572e;--round:12px}") && !said.contains("{{") && !said.contains("}}]"));
        let list = said.split("\"tweaks\":").nth(1).and_then(|rest| rest.lines().next()).unwrap();
        assert_eq!(serde_json::from_str::<Value>(list).unwrap().as_array().unwrap().len(), 3);
        assert_eq!(definitions().len(), 5);
    }
}

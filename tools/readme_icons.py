#!/usr/bin/env python3
"""The banner and the icons of the README.

GitHub shows the same page on a light ground and on a dark one. So every icon
stands on a plate of dark bark with an edge of its own, which reads on both, and
is drawn in one warm run of colour, from amber to ember, with a touch of birch
where the eye should go first. They are the colours of the bark theme, which the
screenshots of the README show too.

The shapes are drawn here, on a field of 24 by 24. Run this after a change:

    python3 tools/readme_icons.py

The pictures are written to `assets/readme`, and README.md points at them. The
leaf comes from `assets/icons/autumn-natter.svg`, the icon of the program. The
screenshots in `assets/readme/screenshots` are not made here.
"""

import math
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
LEAF = ROOT / "assets" / "icons" / "autumn-natter.svg"
OUT = ROOT / "assets" / "readme"

# Every icon: what it stands for, and its parts. A part is one of three things:
#   fill   a shape laid under the lines, in a thin wash of the warm colour
#   line   the drawing itself
#   mark   the one detail in the pale colour of birch
ICONS = {
    "chat": ("Chats", {
        "fill": "M4 6.5A2.5 2.5 0 0 1 6.5 4h11A2.5 2.5 0 0 1 20 6.5v7a2.5 2.5 0 0 1-2.5 2.5H11l-4.5 4v-4A2.5 2.5 0 0 1 4 13.5z",
        "line": "M4 6.5A2.5 2.5 0 0 1 6.5 4h11A2.5 2.5 0 0 1 20 6.5v7a2.5 2.5 0 0 1-2.5 2.5H11l-4.5 4v-4A2.5 2.5 0 0 1 4 13.5z",
        "mark": "M8 8.4h8M8 11.6h5",
    }),
    "files": ("Files", {
        "fill": "M3.5 9.5h17v8a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z",
        "line": "M3.5 17.5v-11a2 2 0 0 1 2-2h3.7l2.3 2.5h7a2 2 0 0 1 2 2v8.5a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z",
        "mark": "M9 13.8l2.1 2.1 4-4.2",
    }),
    "design": ("Mock-up designing", {
        "fill": "M3.5 8.7h17v9.3a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z",
        "line": "M12 20H5.5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h13a2 2 0 0 1 2 2v5.5M3.5 8.7h17M8.8 8.7V20",
        "mark": "M12.7 12.7l7.6 2.7-3.3 1.5-1.5 3.3z",
    }),
    "players": ("Several chats at the same time", {
        "fill": "M9.3 6.2a2.7 2.7 0 1 0 5.4 0 2.7 2.7 0 1 0-5.4 0z",
        "line": "M12 8.9v3.6M5.2 16v-1.5a2 2 0 0 1 2-2h9.6a2 2 0 0 1 2 2V16M12 12.5V16M3.2 18a2 2 0 1 0 4 0 2 2 0 1 0-4 0zM10 18a2 2 0 1 0 4 0 2 2 0 1 0-4 0zM16.8 18a2 2 0 1 0 4 0 2 2 0 1 0-4 0z",
        "mark": "M9.3 6.2a2.7 2.7 0 1 0 5.4 0 2.7 2.7 0 1 0-5.4 0z",
    }),
    "pointer": ("Computer use", {
        "fill": "M3 6a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v8.5a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
        "line": "M3 6a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v8.5a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2zM12 16.5V20M8.5 20h7",
        "mark": "M9.4 7.2l6.4 2.4-2.8 1.2-1.2 2.8z",
    }),
    "board": ("The thinking board", {
        "fill": "M3.5 4.5h6.5v5.2H3.5zM14 4.5h6.5v5.2H14zM8.7 14.8h6.6V20H8.7z",
        "line": "M3.5 4.5h6.5v5.2H3.5zM14 4.5h6.5v5.2H14zM8.7 14.8h6.6V20H8.7z",
        "mark": "M10 7.1h4M6.8 9.7c0 3 2 5.1 5.2 5.1 3.2 0 5.2-2.1 5.2-5.1",
    }),
    "undo": ("Taking changes back", {
        "fill": "M9 9.5h5.2a5 5 0 0 1 0 10H9z",
        "line": "M8.3 5 4 9.3l4.3 4.3M4 9.3h10.2a5.1 5.1 0 0 1 0 10.2H7.5",
        "mark": "M9.5 14.4h4.5",
    }),
    "images": ("Images and video", {
        "fill": "M3.5 6a2 2 0 0 1 2-2h13a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z",
        "line": "M3.5 6a2 2 0 0 1 2-2h13a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2zM3.8 17l4.7-5 3.4 3.6 2.6-2.6 5.7 5.4",
        "mark": "M14.4 8.4a1.5 1.5 0 1 0 3 0 1.5 1.5 0 1 0-3 0z",
    }),
    "weights": ("Live weights", {
        "fill": "M3.7 9.2a2.3 2.3 0 1 0 4.6 0 2.3 2.3 0 1 0-4.6 0zM15.7 8a2.3 2.3 0 1 0 4.6 0 2.3 2.3 0 1 0-4.6 0z",
        "line": "M6 4v2.9M6 11.5V20M3.7 9.2a2.3 2.3 0 1 0 4.6 0 2.3 2.3 0 1 0-4.6 0zM12 4v8.7M12 17.3V20M18 4v1.7M18 10.3V20M15.7 8a2.3 2.3 0 1 0 4.6 0 2.3 2.3 0 1 0-4.6 0z",
        "mark": "M9.7 15a2.3 2.3 0 1 0 4.6 0 2.3 2.3 0 1 0-4.6 0z",
    }),
    "think": ("Reasoning", {
        "fill": "M12 3.5a6 6 0 0 0-3.6 10.8c.7.5 1.1 1.2 1.1 2v.2h5v-.2c0-.8.4-1.5 1.1-2A6 6 0 0 0 12 3.5z",
        "line": "M12 3.5a6 6 0 0 0-3.6 10.8c.7.5 1.1 1.2 1.1 2v.2h5v-.2c0-.8.4-1.5 1.1-2A6 6 0 0 0 12 3.5zM10.2 20.5h3.6",
        "mark": "M10 10.2l2 1.8 2-1.8M12 12v4.3",
    }),
    "shield": ("The sandbox", {
        "fill": "M12 3.5l7 2.6v5.2c0 4.3-2.9 7.6-7 9.2-4.1-1.6-7-4.9-7-9.2V6.1z",
        "line": "M12 3.5l7 2.6v5.2c0 4.3-2.9 7.6-7 9.2-4.1-1.6-7-4.9-7-9.2V6.1z",
        "mark": "M8.9 11.9l2.2 2.2 4-4.3",
    }),
    "fold": ("Long chats", {
        "fill": "M4 10h16v4H4z",
        "line": "M5 10h14a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1v-2a1 1 0 0 1 1-1zM12 3.5v3.6M12 20.5v-3.6",
        "mark": "M9.7 5.1L12 7.4l2.3-2.3M9.7 18.9l2.3-2.3 2.3 2.3",
    }),
    "chip": ("Models and engines", {
        "fill": "M6.5 8.5a2 2 0 0 1 2-2h7a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-7a2 2 0 0 1-2-2z",
        "line": "M6.5 8.5a2 2 0 0 1 2-2h7a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-7a2 2 0 0 1-2-2zM9.5 3.5v3M14.5 3.5v3M9.5 17.5v3M14.5 17.5v3M3.5 9.5h3M3.5 14.5h3M17.5 9.5h3M17.5 14.5h3",
        "mark": "M10.2 10.2h3.6v3.6h-3.6z",
    }),
    "globe": ("The web", {
        "fill": "M3.5 12a8.5 8.5 0 1 0 17 0 8.5 8.5 0 1 0-17 0z",
        "line": "M3.5 12a8.5 8.5 0 1 0 17 0 8.5 8.5 0 1 0-17 0zM3.8 12h16.4",
        "mark": "M12 3.5c-5 5-5 12 0 17M12 3.5c5 5 5 12 0 17",
    }),
    "remote": ("Remote mode", {
        "fill": "M3 6a1.5 1.5 0 0 1 1.5-1.5h12A1.5 1.5 0 0 1 18 6v2.5h-3A1.5 1.5 0 0 0 13.5 10v5H4.5A1.5 1.5 0 0 1 3 13.5z",
        "line": "M18 6.8V6a1.5 1.5 0 0 0-1.5-1.5h-12A1.5 1.5 0 0 0 3 6v7.5A1.5 1.5 0 0 0 4.5 15h6.7M7.5 19h3.7M9.5 15v4",
        "mark": "M15.5 9.5h4a1.3 1.3 0 0 1 1.3 1.3v7.4a1.3 1.3 0 0 1-1.3 1.3h-4a1.3 1.3 0 0 1-1.3-1.3v-7.4a1.3 1.3 0 0 1 1.3-1.3zM17 17.2h1",
    }),
    "plug": ("MCP servers", {
        "fill": "M6.5 9h11v3a5.5 5.5 0 0 1-11 0z",
        "line": "M6.5 9h11v3a5.5 5.5 0 0 1-11 0zM5 9h14M12 17.5v3",
        "mark": "M9.3 3.8V9M14.7 3.8V9",
    }),
    "plan": ("Plans and goals", {
        "fill": "M5 6.5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2z",
        "line": "M9 4.5H7a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-12a2 2 0 0 0-2-2h-2M9.8 3h4.4a.8.8 0 0 1 .8.8v1.7a.8.8 0 0 1-.8.8H9.8a.8.8 0 0 1-.8-.8V3.8a.8.8 0 0 1 .8-.8zM13 11.2h3M13 16h3",
        "mark": "M7.9 11l1.2 1.2 2-2.2M7.9 15.8l1.2 1.2 2-2.2",
    }),
    "media": ("Video and infographics", {
        "fill": "M3.5 7a2 2 0 0 1 2-2h13a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z",
        "line": "M3.5 7a2 2 0 0 1 2-2h13a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2zM7.2 5v14M16.8 5v14M3.5 9.7h3.7M3.5 14.3h3.7M16.8 9.7h3.7M16.8 14.3h3.7",
        "mark": "M10.6 9.6v4.8l3.6-2.4z",
    }),
    "slash": ("Slash commands", {
        "fill": "M3.5 6.5a3 3 0 0 1 3-3h11a3 3 0 0 1 3 3v11a3 3 0 0 1-3 3h-11a3 3 0 0 1-3-3z",
        "line": "M3.5 6.5a3 3 0 0 1 3-3h11a3 3 0 0 1 3 3v11a3 3 0 0 1-3 3h-11a3 3 0 0 1-3-3z",
        "mark": "M14.3 7.5l-4.6 9",
    }),
    "write": ("The chat composer", {
        "fill": "M4 20l1-4.5L15.8 4.7a1.8 1.8 0 0 1 2.5 0l1 1a1.8 1.8 0 0 1 0 2.5L8.5 19z",
        "line": "M4 20l1-4.5L15.8 4.7a1.8 1.8 0 0 1 2.5 0l1 1a1.8 1.8 0 0 1 0 2.5L8.5 19zM13.8 6.7l3.5 3.5",
        "mark": "M13 20h7",
    }),
    "tools": ("The Tools menu", {
        "fill": "M3.5 7.5a3.5 3.5 0 0 1 3.5-3.5h10a3.5 3.5 0 0 1 0 7H7a3.5 3.5 0 0 1-3.5-3.5zM3.5 16.5A3.5 3.5 0 0 1 7 13h10a3.5 3.5 0 0 1 0 7H7a3.5 3.5 0 0 1-3.5-3.5z",
        "line": "M3.5 7.5a3.5 3.5 0 0 1 3.5-3.5h10a3.5 3.5 0 0 1 0 7H7a3.5 3.5 0 0 1-3.5-3.5zM3.5 16.5A3.5 3.5 0 0 1 7 13h10a3.5 3.5 0 0 1 0 7H7a3.5 3.5 0 0 1-3.5-3.5z",
        "mark": "M16.1 7.5a.88.88 0 1 0 1.76 0 .88.88 0 1 0-1.76 0zM6.1 16.5a.88.88 0 1 0 1.76 0 .88.88 0 1 0-1.76 0z",
    }),
    "start": ("Get started", {
        "fill": "M12 3c4 2.3 6 6 6 10.5l-2.5 2.5h-7L6 13.5C6 9 8 5.3 12 3z",
        "line": "M12 3c4 2.3 6 6 6 10.5l-2.5 2.5h-7L6 13.5C6 9 8 5.3 12 3zM9.5 19v1.5M14.5 19v1.5M12 19v2.5",
        "mark": "M10.2 9.8a1.8 1.8 0 1 0 3.6 0 1.8 1.8 0 1 0-3.6 0z",
    }),
    "build": ("Build", {
        "fill": "M12 3.5l7.5 4.2v8.6L12 20.5l-7.5-4.2V7.7z",
        "line": "M12 3.5l7.5 4.2v8.6L12 20.5l-7.5-4.2V7.7zM4.7 7.8L12 12l7.3-4.2M12 12v8.3",
        "mark": "M8.2 5.7l7.4 4.2v3",
    }),
}

# The name of the program in outlines, since a picture on GitHub has no fonts of
# its own: Adwaita Sans Bold (SIL Open Font License), 100 units high, standing on
# the line y = 0.
NAME = (
    "M2.4 0L27.3 -72.8L46.8 -72.8L72.3 0L55.7 0L44 -35.1C42.6 -39.6 41.2 -44.6 39.8 -50C38.3 -55.4 36.8 -61.3 35.2 "
    "-67.6L38.5 -67.6C36.9 -61.2 35.5 -55.3 34.1 -49.9C32.8 -44.5 31.4 -39.5 30.1 -35.1L18.8 0ZM17.9 -16.9L17.9 -28"
    ".6L56.7 -28.6L56.7 -16.9ZM99.7 0.7C95.9 0.7 92.6 -0.1 89.8 -1.8C87 -3.4 84.8 -5.8 83.2 -8.9C81.7 -11.9 80.9 -1"
    "5.6 80.9 -19.9L80.9 -54.6L95.5 -54.6L95.5 -22.4C95.5 -19 96.4 -16.4 98.2 -14.4C99.9 -12.5 102.4 -11.5 105.4 -1"
    "1.5C107.5 -11.5 109.3 -12 110.9 -12.9C112.5 -13.8 113.8 -15.1 114.7 -16.8C115.6 -18.5 116 -20.6 116 -23L116 -5"
    "4.6L130.7 -54.6L130.7 0L116.8 0L116.6 -13.6L117.5 -13.6C116 -9 113.8 -5.5 110.9 -3C108 -0.6 104.2 0.7 99.7 0.7"
    "ZM170.3 -54.6L170.3 -43.4L137.9 -43.4L137.9 -54.6ZM145.4 -67.6L160.1 -67.6L160.1 -16C160.1 -14.2 160.4 -13 161"
    ".2 -12.1C162 -11.3 163.2 -10.9 165 -10.9C165.6 -10.9 166.4 -11 167.4 -11.1C168.4 -11.2 169.1 -11.4 169.7 -11.5"
    "L171.8 -0.5C170.1 -0.1 168.5 0.3 166.9 0.5C165.3 0.7 163.8 0.8 162.3 0.8C156.8 0.8 152.6 -0.6 149.7 -3.2C146.9"
    " -5.9 145.4 -9.7 145.4 -14.7ZM198.6 0.7C194.8 0.7 191.5 -0.1 188.7 -1.8C185.9 -3.4 183.7 -5.8 182.1 -8.9C180.5"
    " -11.9 179.8 -15.6 179.8 -19.9L179.8 -54.6L194.4 -54.6L194.4 -22.4C194.4 -19 195.3 -16.4 197.1 -14.4C198.8 -12"
    ".5 201.2 -11.5 204.3 -11.5C206.4 -11.5 208.2 -12 209.8 -12.9C211.4 -13.8 212.6 -15.1 213.5 -16.8C214.4 -18.5 2"
    "14.9 -20.6 214.9 -23L214.9 -54.6L229.6 -54.6L229.6 0L215.7 0L215.5 -13.6L216.4 -13.6C214.9 -9 212.7 -5.5 209.8"
    " -3C206.9 -0.6 203.1 0.7 198.6 0.7ZM242 0L242 -54.6L255.6 -54.6L256.3 -41L255.3 -41C256.1 -44.4 257.3 -47.1 25"
    "9 -49.2C260.6 -51.3 262.6 -52.9 264.8 -53.9C267 -54.9 269.4 -55.4 271.8 -55.4C275.7 -55.4 278.9 -54.2 281.3 -5"
    "1.7C283.7 -49.2 285.5 -45.3 286.6 -40.1L284.9 -40.1C285.7 -43.6 287 -46.5 288.9 -48.8C290.7 -51 292.9 -52.7 29"
    "5.4 -53.8C297.9 -54.9 300.6 -55.4 303.4 -55.4C306.7 -55.4 309.7 -54.7 312.3 -53.2C314.9 -51.8 317 -49.7 318.5 "
    "-46.9C320 -44.1 320.8 -40.8 320.8 -36.8L320.8 0L306.1 0L306.1 -34C306.1 -37.1 305.3 -39.4 303.6 -40.9C302 -42."
    "4 299.9 -43.2 297.5 -43.2C295.6 -43.2 294 -42.8 292.7 -42C291.3 -41.2 290.3 -40 289.6 -38.6C288.9 -37.2 288.5 "
    "-35.5 288.5 -33.6L288.5 0L274.3 0L274.3 -34.4C274.3 -37.1 273.5 -39.2 271.9 -40.8C270.4 -42.4 268.3 -43.2 265."
    "8 -43.2C264.1 -43.2 262.6 -42.8 261.2 -42C259.8 -41.2 258.7 -40.1 257.9 -38.5C257.1 -37 256.7 -35.2 256.7 -33L"
    "256.7 0ZM347.9 -31.6L347.9 0L333.3 0L333.3 -54.6L347.1 -54.6L347.3 -41L346.5 -41C347.9 -45.5 350.1 -49 353 -51"
    ".5C355.9 -54 359.7 -55.3 364.3 -55.3C368.1 -55.3 371.4 -54.5 374.2 -52.8C377 -51.2 379.2 -48.8 380.7 -45.7C382"
    ".3 -42.7 383.1 -39 383.1 -34.7L383.1 0L368.4 0L368.4 -32.2C368.4 -35.6 367.5 -38.2 365.8 -40.1C364 -42.1 361.6"
    " -43 358.5 -43C356.5 -43 354.6 -42.6 353 -41.7C351.4 -40.8 350.2 -39.5 349.3 -37.8C348.4 -36.1 347.9 -34 347.9"
    " -31.6ZM419.6 0L419.6 -72.8L436.2 -72.8L459.2 -35.9C460.3 -34 461.5 -32 462.7 -29.8C463.9 -27.6 465.2 -25.1 46"
    "6.4 -22.4C467.7 -19.7 468.9 -16.7 470.2 -13.3L468.7 -13.3C468.4 -16 468.2 -18.9 468 -21.9C467.8 -25 467.7 -27."
    "9 467.6 -30.7C467.4 -33.5 467.4 -35.9 467.4 -37.8L467.4 -72.8L482.6 -72.8L482.6 0L465.9 0L445.1 -33.4C443.6 -3"
    "5.9 442.1 -38.3 440.8 -40.7C439.5 -43 438.2 -45.6 436.7 -48.5C435.3 -51.4 433.6 -54.8 431.7 -58.8L433.6 -58.8C"
    "433.8 -55.2 434 -51.9 434.2 -48.6C434.4 -45.4 434.5 -42.5 434.6 -39.9C434.8 -37.2 434.8 -35.1 434.8 -33.4L434."
    "8 0ZM510.7 1.1C507.2 1.1 504.1 0.4 501.4 -0.8C498.6 -2 496.5 -3.8 494.9 -6.2C493.3 -8.6 492.6 -11.7 492.6 -15."
    "3C492.6 -18.3 493.1 -20.9 494.2 -22.9C495.3 -24.9 496.9 -26.6 498.8 -27.8C500.7 -29.1 502.9 -30 505.4 -30.7C50"
    "7.9 -31.3 510.4 -31.8 513.1 -32C516.3 -32.4 518.8 -32.7 520.8 -32.9C522.7 -33.2 524.1 -33.7 525 -34.2C525.9 -3"
    "4.9 526.4 -35.7 526.4 -36.9L526.4 -37.2C526.4 -38.7 526 -40 525.4 -41.1C524.7 -42.2 523.8 -43 522.5 -43.6C521."
    "2 -44.2 519.7 -44.5 517.8 -44.5C515.9 -44.5 514.3 -44.2 512.9 -43.6C511.5 -43 510.4 -42.3 509.5 -41.3C508.6 -4"
    "0.4 507.9 -39.3 507.5 -38.1L494.1 -40.4C495 -43.5 496.6 -46.2 498.8 -48.4C501 -50.7 503.7 -52.3 506.9 -53.5C51"
    "0.2 -54.7 513.8 -55.3 517.9 -55.3C520.8 -55.3 523.6 -54.9 526.4 -54.2C529.2 -53.5 531.6 -52.4 533.8 -51C536 -4"
    "9.5 537.8 -47.6 539.1 -45.2C540.4 -42.9 541 -40.1 541 -36.8L541 0L527.1 0L527.1 -7.6L526.6 -7.6C525.8 -5.9 524"
    ".6 -4.4 523.1 -3.1C521.7 -1.8 519.9 -0.8 517.9 0C515.8 0.7 513.4 1.1 510.7 1.1ZM514.8 -9.2C517.1 -9.2 519.2 -9"
    ".7 520.9 -10.6C522.6 -11.5 524 -12.7 525 -14.3C526 -15.9 526.5 -17.6 526.5 -19.5L526.5 -25.4C526 -25.1 525.4 -"
    "24.8 524.5 -24.6C523.6 -24.3 522.7 -24.1 521.6 -23.9C520.5 -23.7 519.5 -23.5 518.4 -23.3C517.4 -23.2 516.4 -23"
    ".1 515.6 -22.9C513.8 -22.7 512.3 -22.3 510.9 -21.7C509.5 -21.1 508.5 -20.3 507.7 -19.4C507 -18.4 506.6 -17.2 5"
    "06.6 -15.7C506.6 -14.3 506.9 -13.1 507.6 -12.1C508.4 -11.2 509.3 -10.4 510.6 -9.9C511.8 -9.4 513.2 -9.2 514.8 "
    "-9.2ZM580.6 -54.6L580.6 -43.4L548.2 -43.4L548.2 -54.6ZM555.8 -67.6L570.4 -67.6L570.4 -16C570.4 -14.2 570.8 -13"
    " 571.6 -12.1C572.3 -11.3 573.6 -10.9 575.4 -10.9C575.9 -10.9 576.7 -11 577.7 -11.1C578.7 -11.2 579.5 -11.4 580"
    " -11.5L582.1 -0.5C580.5 -0.1 578.9 0.3 577.3 0.5C575.7 0.7 574.1 0.8 572.7 0.8C567.2 0.8 563 -0.6 560.1 -3.2C5"
    "57.2 -5.9 555.8 -9.7 555.8 -14.7ZM617.2 -54.6L617.2 -43.4L584.9 -43.4L584.9 -54.6ZM592.4 -67.6L607 -67.6L607 -"
    "16C607 -14.2 607.4 -13 608.2 -12.1C609 -11.3 610.2 -10.9 612 -10.9C612.6 -10.9 613.4 -11 614.4 -11.1C615.4 -11"
    ".2 616.1 -11.4 616.6 -11.5L618.7 -0.5C617.1 -0.1 615.5 0.3 613.9 0.5C612.3 0.7 610.7 0.8 609.3 0.8C603.8 0.8 5"
    "99.6 -0.6 596.7 -3.2C593.8 -5.9 592.4 -9.7 592.4 -14.7ZM651.4 1.1C645.9 1.1 641.1 -0.1 637 -2.4C633 -4.6 629.9"
    " -7.9 627.7 -12.1C625.6 -16.3 624.5 -21.3 624.5 -27C624.5 -32.6 625.5 -37.6 627.7 -41.8C629.9 -46 632.9 -49.3 "
    "636.8 -51.7C640.8 -54.1 645.4 -55.3 650.7 -55.3C654.3 -55.3 657.6 -54.7 660.7 -53.6C663.8 -52.4 666.5 -50.7 66"
    "8.8 -48.4C671.2 -46.1 673 -43.3 674.3 -39.8C675.6 -36.3 676.3 -32.3 676.3 -27.6L676.3 -23.5L630.5 -23.5L630.5 "
    "-32.7L669.2 -32.7L662.3 -30.2C662.3 -33.1 661.9 -35.5 661 -37.6C660.1 -39.7 658.9 -41.4 657.1 -42.5C655.4 -43."
    "7 653.3 -44.2 650.8 -44.2C648.3 -44.2 646.1 -43.7 644.4 -42.5C642.6 -41.3 641.2 -39.7 640.3 -37.7C639.4 -35.7 "
    "639 -33.4 639 -30.9L639 -24.4C639 -21.2 639.5 -18.6 640.5 -16.4C641.6 -14.3 643.1 -12.7 645 -11.6C646.9 -10.5 "
    "649.1 -10 651.7 -10C653.4 -10 654.9 -10.2 656.3 -10.7C657.7 -11.2 658.9 -11.9 659.9 -12.8C660.9 -13.8 661.7 -1"
    "5 662.2 -16.4L675.5 -13.9C674.6 -10.9 673.1 -8.3 670.9 -6C668.7 -3.8 666 -2 662.7 -0.8C659.4 0.4 655.7 1.1 651"
    ".4 1.1ZM686.3 0L686.3 -54.6L700.5 -54.6L700.5 -45.1L701.1 -45.1C702.1 -48.4 703.8 -51 706.1 -52.7C708.5 -54.4 "
    "711.2 -55.3 714.2 -55.3C715 -55.3 715.8 -55.3 716.7 -55.2C717.6 -55.1 718.3 -55 719 -54.8L719 -41.8C718.3 -42 "
    "717.4 -42.1 716.1 -42.3C714.9 -42.4 713.7 -42.5 712.7 -42.5C710.4 -42.5 708.4 -42 706.6 -41C704.9 -40.1 703.5 "
    "-38.7 702.5 -37C701.5 -35.3 701 -33.3 701 -31.1L701 0ZM720.8 0"
)
NAME_BOX = (2.4, -72.8, 719.0, 1.1)

NOTE = "<!-- {what} Made by tools/readme_icons.py; do not mend it by hand. -->\n"


def icon(name: str, size: int = 48) -> str:
    label, parts = ICONS[name]
    # The field of 24 stands in the middle of the plate with a rim of an eighth.
    scale = size * 0.70 / 24
    edge = (size - 24 * scale) / 2
    drawn = "".join(
        '    <path d="{}" {}/>\n'.format(parts[kind], look)
        for kind, look in (
            ("fill", 'fill="url(#warm)" fill-opacity=".20"'),
            ("line", 'stroke="url(#warm)"'),
            ("mark", 'stroke="#FBEBD6"'),
        )
        if kind in parts
    )
    return (
        NOTE.format(what="Autumn Natter, an icon of the README.")
        + f'<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 {size} {size}" fill="none" role="img" aria-label="{label}">\n'
        "  <defs>\n"
        '    <linearGradient id="bark" x1="0" y1="0" x2="1" y2="1"><stop stop-color="#372B23"/><stop offset="1" stop-color="#1B1613"/></linearGradient>\n'
        '    <linearGradient id="warm" x1="4" y1="3" x2="20" y2="21" gradientUnits="userSpaceOnUse"><stop stop-color="#FFC067"/><stop offset=".5" stop-color="#F58A32"/><stop offset="1" stop-color="#E2551C"/></linearGradient>\n'
        "  </defs>\n"
        f'  <rect x="1" y="1" width="{size - 2}" height="{size - 2}" rx="{size * 0.27:.1f}" fill="url(#bark)" stroke="#6A5140" stroke-width="1.2"/>\n'
        f'  <g transform="translate({edge:.2f} {edge:.2f}) scale({scale:.3f})" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">\n'
        + drawn
        + "  </g>\n</svg>\n"
    )


def leaf() -> str:
    """The drawing of the program's icon, without the root around it."""
    found = re.search(r"<svg[^>]*>(.*)</svg>\s*$", LEAF.read_text(encoding="utf-8"), re.S)
    if not found:
        sys.exit("no svg root in " + str(LEAF))
    return re.sub(r"<!--.*?-->\s*", "", found.group(1), flags=re.S).strip()


# The leaves of the banner: where each one is, how large, how far it is turned
# and how clearly it is seen. The far ones are small and faint.
FALLING = [
    (84, 66, 0.86, -28, 0.95), (196, 236, 0.52, 40, 0.62), (52, 246, 0.36, 78, 0.40), (262, 58, 0.30, 12, 0.34),
    (330, 268, 0.26, -62, 0.26), (1196, 232, 0.92, 24, 0.95), (1088, 60, 0.54, -46, 0.62), (1232, 74, 0.38, 66, 0.42),
    (1010, 262, 0.30, 100, 0.34), (944, 44, 0.24, -20, 0.24),
]


def banner(width: int = 1280, height: int = 300) -> str:
    """The leaf and the name of the program between falling leaves, over the rings of a tree."""
    body = leaf()
    x0, y0, x1, y1 = NAME_BOX
    scale = 0.98
    mark = 1.22  # of the leaf beside the name
    gap = 14
    whole = 128 * mark * 0.80 + gap + (x1 - x0) * scale
    left = (width - whole) / 2
    line = height / 2 - (y0 + y1) / 2 * scale
    rings = "".join(
        f'    <ellipse cx="{width * 0.5:.0f}" cy="{height * 1.55:.0f}" rx="{120 + n * 46 + 9 * math.sin(n * 1.7):.0f}" ry="{84 + n * 33 + 6 * math.cos(n * 2.1):.0f}"/>\n'
        for n in range(17)
    )
    falling = "".join(
        f'    <use href="#leaf" transform="translate({x} {y}) rotate({turn}) scale({size}) translate(-64 -62)" opacity="{seen}"/>\n'
        for x, y, size, turn, seen in FALLING
    )
    return (
        NOTE.format(what="Autumn Natter, the banner of the README.")
        + f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" fill="none" role="img" aria-label="Autumn Natter">\n'
        "  <defs>\n"
        '    <linearGradient id="bark" x1="0" y1="0" x2="1" y2="1"><stop stop-color="#2E241D"/><stop offset=".55" stop-color="#1D1815"/><stop offset="1" stop-color="#281B13"/></linearGradient>\n'
        '    <radialGradient id="glow" cx=".5" cy="1.1" r=".75"><stop stop-color="#E2551C" stop-opacity=".34"/><stop offset="1" stop-color="#E2551C" stop-opacity="0"/></radialGradient>\n'
        '    <linearGradient id="birch" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#FFF7EC"/><stop offset="1" stop-color="#F3D9BC"/></linearGradient>\n'
        f'    <clipPath id="plate"><rect width="{width}" height="{height}" rx="26"/></clipPath>\n'
        '    <g id="leaf">\n'
        + "\n".join("      " + one for one in body.splitlines())
        + "\n    </g>\n  </defs>\n"
        '  <g clip-path="url(#plate)">\n'
        f'    <rect width="{width}" height="{height}" fill="url(#bark)"/>\n'
        '  <g stroke="#F5B27A" stroke-opacity=".075" stroke-width="1.6">\n' + rings + "  </g>\n"
        f'    <rect width="{width}" height="{height}" fill="url(#glow)"/>\n'
        + falling
        + f'    <use href="#leaf" transform="translate({left - 128 * mark * 0.10:.1f} {height / 2 - 64 * mark:.1f}) scale({mark})"/>\n'
        f'    <path transform="translate({left + 128 * mark * 0.80 + gap - x0 * scale:.1f} {line:.1f}) scale({scale})" fill="url(#birch)" d="{NAME}"/>\n'
        "  </g>\n"
        f'  <rect x=".75" y=".75" width="{width - 1.5}" height="{height - 1.5}" rx="25.5" stroke="#6A5140" stroke-width="1.5"/>\n'
        "</svg>\n"
    )


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    pictures = {"banner.svg": banner()}
    pictures.update((name + ".svg", icon(name)) for name in ICONS)
    # A picture of an icon that is no longer drawn is taken away.
    for path in OUT.glob("*.svg"):
        if path.name not in pictures:
            path.unlink()
            print("gone  " + str(path.relative_to(ROOT)))
    for name, text in pictures.items():
        (OUT / name).write_text(text, encoding="utf-8")
        print("assets/readme/" + name)


if __name__ == "__main__":
    main()

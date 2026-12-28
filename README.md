<div align="center">
<img src="assets/readme/autumn-natter-plate.svg" width="112" height="112" alt="Autumn Natter: an autumn maple leaf with frost on its edges" />

# Autumn Natter

**A chat program for models that run on your own computer.**
It gives a local model a terminal, files, the web, a browser, a task list and more,
and keeps every conversation in your own folders.

[Features](#features) &middot; [Get started](#get-started) &middot; [Slash commands](#slash-commands) &middot; [Tools](#the-tools-menu) &middot; [Long chats](#long-conversations) &middot; [Engines](#engines) &middot; [MCP](#mcp-servers) &middot; [Remote mode](#remote-mode) &middot; [Build](#build)
</div>

Autumn Natter is a Rust program with a Tauri window. It starts a local inference server for the model you
choose (llama.cpp's `llama-server`, or [Strata](#engines)) and talks to it over the OpenAI compatible HTTP
interface. The model runs on your own cards, the chats are kept in your own data folder, and nothing of a
conversation leaves the machine unless you give the model a tool that reaches the web.

## Features

- <img src="assets/readme/chat.svg" width="20" height="20" alt="" /> **Chats kept per repository.** Each repository has its own list of chats and its own working folder. A side bar lists repositories and chats, with pinning, renaming and an archive.
- <img src="assets/readme/terminal.svg" width="20" height="20" alt="" /> **Tools a model can really use.** Terminal commands, file edits, web search, a browser, subchats, players that work at the same time, a task list, goals, a planning mode, MCP servers, and a suite for editing video and making infographics. [All of them are listed below](#the-tools-menu), and each one is a switch.
- <img src="assets/readme/shield.svg" width="20" height="20" alt="" /> **A sandbox for commands.** With bubblewrap a command sees only the working folder of the chat: no home folder, no network. File edits are made by the program itself and reach the same files whether the sandbox is on or off.
- <img src="assets/readme/folder.svg" width="20" height="20" alt="" /> **Files open beside the chat.** The model links the files and folders it names by their full path, and a press on such a link opens it in the general sidebar, at the line it points to. Text, code, Markdown, HTML, images, video, sound and PDF are shown there; anything else has a button that opens it with another program (or downloads it, in a browser on another computer). **Links to files** in the settings turns this off. **Open directory** in the menu of a repository in the side bar shows all of its files in the same place.
- <img src="assets/readme/sliders.svg" width="20" height="20" alt="" /> **The weights of a running model, open to you.** Look into any matrix of the loaded model, see what it would say after each of its layers, change its numbers and test what that did. [Live weights](#live-weights) has a window of its own in the side bar.
- <img src="assets/readme/think.svg" width="20" height="20" alt="" /> **Reasoning shown as it arrives.** In its own block, foldable, growing with its words, with the tools it led to inside it if you like. Or pick the **corporate** display, where the work folds into one activity card between the model's messages.
- <img src="assets/readme/plus.svg" width="20" height="20" alt="" /> **Pictures, videos, documents and files in a message.** Drop, paste or choose them. Pictures and videos go to a model that can see them; text files of any kind are sent in full; PDF and RTF documents have their text read out.
- <img src="assets/readme/snowflake.svg" width="20" height="20" alt="" /> **Long chats that do not run out.** When the context window fills, the model writes a handoff summary and the chat goes on from it. Nothing is removed from what you see.
- <img src="assets/readme/model.svg" width="20" height="20" alt="" /> **The settings of every model, on a page.** Context size, sampling, speculative decoding, checkpoints, chat template, extra arguments, and the exact command line the next answer will run.
- <img src="assets/readme/gpu.svg" width="20" height="20" alt="" /> **Every graphics card accounted for.** Cards are read from the machine and each can be turned on or off, with a video memory budget and a split across the enabled ones.
- <img src="assets/readme/settings.svg" width="20" height="20" alt="" /> **A look of your own.** Ten themes (light, dark, silver, corporate, neon, quiet, terminal, panels, bark, ledger; a fresh install starts in bark), a pixel-art form of any of them, a soft gradient and grid behind the chat, and autumn leaves that fall while the model writes. A short welcome flow sets the common choices on first start.
- <img src="assets/readme/code.svg" width="20" height="20" alt="" /> **The same program in a browser.** `--remote` serves the whole interface, settings included, to your network with no window at all.
- <img src="assets/readme/warning.svg" width="20" height="20" alt="" /> **Faults stated plainly.** A failed summary, a missing sandbox, a context that ran out mid-command: the block says what happened and what to do next.

## Get started

You need Rust 1.88 or newer (the build script installs it inside the checkout if it is missing), the web view of
your system, and a model file. Then:

    git clone https://github.com/frostyautumnleaf/autumn-natter
    cd autumn-natter
    ./run.sh --with-llama

`--with-llama` also builds llama.cpp in the checkout so you can chat at once. Without it the program can
install a ready-made llama.cpp build for your computer from its settings (see [Engines](#engines)). Put your
model files (GGUF) in the models folder, pick one in the top bar, and write a message. On the first start the
welcome flow asks where things live, how much context to give models, what the model may do, how the work is
shown, how long chats are summed up, the theme, and the port for other devices, and it lists the commands.
Every answer is a setting you can change later.

| Command | What it does |
| :-- | :-- |
| `./autumn-natter` | the window on this machine |
| `./autumn-natter --remote` | no window, a page for your network, settings included |
| `./autumn-natter --remote --port 9000` | the same on another port (8723 by default) |
| `./autumn-natter --data-dir <folder>` | keep chats and settings in another folder |
| `./autumn-natter --autumnengine` | offer [Autumn Engine](#autumn-engine) as an engine (with `--remote` too) |
| `./autumn-natter --version`, `--help` | the version, and every argument |
| `cargo test -p autumn-natter-core` | the rules of the chats, with no display needed |

## Lists and Markdown in the chat composer

Markdown is drawn as you write it: `- ` begins a list of dots, `1. ` a list of numbers and `- [ ] ` a list of tasks, and headings,
quotes, code, tables, links and **bold** words are shown too. The message looks the same in the chat after it is sent, and the
model gets the text as you wrote it.

| Key | What it does |
| :-- | :-- |
| **Shift+Enter** | A new line, which goes on with the list. On an empty item it ends the list. On a phone, Enter does this. |
| **Tab**, **Shift+Tab** | Move an item in or out. Numbers are counted again. |
| **Ctrl+Shift+8**, **7**, **9** | Turn the lines you chose into a list of dots, numbers or tasks, and back. |
| **Ctrl+B**, **Ctrl+I**, **Ctrl+E** | Bold, italic, code. |

A list you copy out of the chat is a list in the program you paste it into: a real one in an office program or a mail, and one with
its markers in a plain text editor. A list you copy from a web page comes into the chat composer as Markdown. Ctrl+Shift+V pastes
the bare words.

## Slash commands

Type `/` at the start of a message, or press the slash button beside the plus. The list has a line for each command and finds
them by name or by what they do: `/repeat` finds Evaluation. The command then stands in the line of the message, with the
field it needs. What is on in a chat stands in tags over the chat composer, and the cross of a tag stops it.

| Command | Written as | What it does |
| :-- | :-- | :-- |
| **Plan** | `/plan <text>` | Planning mode. The chat becomes a drawing board: the model writes a plan of the whole piece of work into the plan of the chat, asks you questions through a questionnaire, and changes the plan as you answer. When you release it, the plan becomes the first message of a fresh chat. |
| **Goal** | `/goal <text>` | A goal that belongs to the chat. The model sets acceptance criteria first, keeps working, and ends only by verifying completion or pausing. |
| **Orchestrate** | `/orchestrate <players> <context> <text>` | Make the chat the orchestrator of several chats that work at the same time. `/orchestrate 3 32768 Compare these libraries` gives it three players with 32,768 tokens each. The model splits the work and gives every player a name, a role, rules, context and a first task in one call. The players then generate concurrently, each in a slot of its own, and write back and forth with the orchestrator until it has what it needs to answer you. The Players tab of the side bar shows each of them at work, with the tokens per second it reads and writes. |
| **Evaluation** | `/evaluation <seed>` | Make the chat a deterministic evaluation chat: the model is loaded for it alone with temperature 0 and that seed, one answer at a time and no reuse of earlier work, so the same messages are answered the same way. |
| **Send when** | `/program` | Hold a message until an answer of the chat has the words you name, and send it then. |
| **Summarise** | `/summarise` | Write a handoff summary now, and go on from it. |

## The Tools menu

The **Tools** badge under the chat composer opens a menu with one switch per tool, in three sections. The
choices you make there are what the next new chat starts with.

| Tool | What the model can do |
| :-- | :-- |
| **Terminal commands** | Run one shell command or a whole script with loops, conditions and functions per call in the working folder, with the output written back into the block. Bash runs it where it is installed, and `sh` where it is not. A stopped command keeps the output it had produced, and a failed one ends with its exit code. |
| **File management** | Change or create files. Every change in a call is matched against the file as it was before, and the batch is written together or not at all. |
| **View images** | Look at images in the working folder or on the web. Many of them (named one by one, a whole folder, or a pattern such as `shots/*.png`) are put together on one sheet with a label for each, under the image or in its corner, which costs the model far less context than one image after another. Look at a video, GIF or other moving image as a sheet of its frames, each with its time: the model chooses how many frames, how far apart (in seconds or in frames), from which part and how large (a video needs ffmpeg). Crop parts out of an image to see a detail enlarged (the crops come back upright, in pixels of the original from its top-left corner). In the chat, the images of a call stand small at the end of its line; open the line to see what the model was given. An image open in a sidebar tab opens in a zoomable pop-up when clicked, and "Select area" crops it to attach to your message (with its coordinates as a note for the model) or to look at enlarged. |
| **Ask questions** | Stop and ask you a question, with up to five answers to choose from. |
| **Suggest next steps** | End an answer with up to three buttons, each one a next step. |
| **Media management** | Probe, cut, join and caption video; layer text, tables, charts and shapes into infographics and animations; render MP4, WebM, MOV, GIF or PNG. Needs `ffmpeg` for some jobs. |
| **Mock-up designing** | Draw working designs that you can try out: pages, screens of an app, posters or slides, on one canvas that opens in a tab of the general sidebar. The model lays the canvas out as the task asks for it: one large piece, a few directions to choose from, a way through an app with arrows, a grid of variants, or a layout of its own. Move and zoom the canvas, press a design to use it, point at a part of it to say what should change, and change its colours, sizes and other settings yourself. The designs are ordinary HTML files in the `designs` folder of the working folder, and each can be saved as a page or a picture. While they run on the canvas they reach nothing on the web except Google Fonts. Off until you switch it on. |
| **Manually summarise** | Put the conversation into a handoff summary on its own word. |
| **Track tasks** | Keep a task list per working folder that outlives the chat, and check it before ending an answer. |
| **Show progress** | Show what it is doing as a list that is always the last thing of the chat, and mark each item when it is done. The list belongs to the chat and stays through a summary and a restart. |
| **Name the chat** | Give the chat a short one-line name, first thing in a new chat. |
| **Offer files** | Offer files it made as download blocks under the answer. |
| **Offer step-by-step list** | Show the steps of the work in a block, one at a time. |
| **Search** | Search the web and read a page as plain text. |
| **Subchats** | Hand a long reading job, such as a web search, to a helper chat that opens in the side bar, so what it reads stays out of this chat's context. |
| **Agentic: Browser use** | Open public pages, read text and links, click, type and scroll, and manage tabs, shown in a browser panel in the side bar. |
| **Agentic: Computer use** | With a vision model, see screenshots and control the mouse and keyboard. See below. |
| **MCP servers** | The servers of [MCP](#mcp-servers) you added, each with its own switch. |

A fresh install starts with Track tasks, Show progress, Name the chat, Offer files and Offer step-by-step
list on, and every tool that touches your computer off.

An answer that changed files ends with a branch of them: every file with its added and removed lines, by folder. Click a
file to read the lines. Changes made by commands count too, except files git ignores and folders of more than 40,000 files.

### Computer use

Enable it in the Agentic section with a vision-enabled model. On Linux you also choose a target for the chat:

- **Real desktop** controls your open apps. X11 uses a separate Agent pointer. On Wayland, approve the desktop portal and share the monitors you want to use. Pointer actions move the system cursor.
- **Private workspace** starts a separate Wayland display with an orange Agent pointer. Ask the model to launch a native Wayland app by executable name. Single-instance apps may need a separate profile. Switch targets to return to your desktop, or turn off Computer use to close the private workspace.

`build.sh` installs the two packages Private workspace needs, `sway` and `grim`, on Debian/Ubuntu, Fedora and Arch
when run in a Wayland session (it may use `sudo`). For builds from X11, a headless shell, offline builds or a
plain `cargo build`, install them yourself if you want that target.

## Long conversations

A chat can continue indefinitely once space in the context window is reclaimed as it fills. The **Compaction**
setting decides how.

- `Off` leaves the chat alone until the context window is full.
- `Handoff summary`, the default, asks the model between two answers for a summary of the conversation. It starts either at a share of the context window (85 per cent by default) or when the space left falls below a number of tokens (10240 by default). Both are in the settings, and the welcome flow asks which you prefer.
- The players of an orchestration (`/orchestrate`) have a limit of their own, a share of their context or the space to keep free in it (4096 tokens by default), which is set beside the others.
- The first message you sent is never dropped, so the server keeps the cached prompt for it and for its files.
- The request for a summary is limited on purpose. It is given only the space left in the window, between 512 and 4096 tokens, images become text, and no tool is offered, because a model that answers a conversation full of tool calls with a tool call of its own makes the server fail where the summary should have been written.
- A summary that never arrived leaves its marker empty, and the marker offers `Write the summary again`. Nothing of the conversation is thrown away.
- The limit is watched while the model is writing, not only between answers. A model with a tool call larger than the space it has is cut at the point where the conversation reached the limit. What was written stays in the chat, the call is recorded after the summarisation with a `cancelled` mark, and its text is sent back as text. Three cut-offs in one answer means the text no longer fits any context window, and you are told.

A row above the chat shows the message whose answer you are reading, with steps to the one before and after. Its strip has a
bar for every message of yours and a tall mark for every summary, and its list searches messages, answers and summaries. A
click on a summary in the chat opens all of it.

The rule lives in `compaction_wanted` in `src/config.rs`, and the work in `run_handoff`, `maybe_compact` and
`make_room` in `src/engine.rs`.

When a summary is written, the program can also keep the last part of the conversation before it (a share of the window, or a number of tokens, following how the summary is set going) and place it above the summary, with the calls of the tools and without their results unless you ask for them. It is off by default and is set under Compaction in the Program settings.

## Engines

Under **Program** in the settings, choose which llama.cpp is run:

- **Newest, installed by Autumn Natter.** The newest build for this computer is downloaded from the llama.cpp releases, checked against its SHA-256, and kept under `engines` in the data folder. It can update itself when the program starts, and the build before it can be gone back to. A computer with no `llama-server` of its own starts with this.
- **My own build.** A folder that holds `llama-server`, or a llama.cpp checkout that was built.

The context size, sampling and everything else is kept **per model** in the Model tab. A model with no settings of
its own yet gets the context size you chose on the welcome screen.

[Strata-Laminated](https://github.com/frostyautumnleaf/Strata-Laminated) can be installed from the same place and
chosen for a model under **Engine** in the Model tab. It is compiled on this computer in the background (Linux
x86_64 with an NVIDIA or AMD card; git, a C++ compiler, Python 3.10 or newer and, for NVIDIA, the CUDA toolkit
are needed). It runs only the model families it was made for, and it takes video as video, with temporal frames,
as llama.cpp does.

The settings of a model are told to Strata in its own words: `-c` becomes `--context`, the KV cache type `--kv`,
the batch size `--set prefill=`, the checkpoints and cache ram `--set prompt-cache=` and
`--set conversation-cache-mib=`, the video memory budget `--set vram-reserve-mib=`, and the sampling goes with
every request. Settings with nothing like them on Strata's side are left out, and the Model tab underlines every
extra argument and says what Strata is told for it. Arguments written for llama.cpp are translated, for example
`-lzm on` to `--ple-io direct` and `-t` to `--pool-workers`; options of `strata launch` pass as they are.

Qwen4-35B-A3B has a shape of its own, so the installation also compiles Strata's `q4_lite` engine for it (NVIDIA
only, a further 10 to 20 minutes). The first start makes a small pack of the index and tokenizer under the Strata
model data folder. With drafting set to MTP, the draft layer is made from the `mtp-….gguf` file beside the model,
the file named in **Draft model file**, or `-mtp` in the extra arguments.

Strata is installed without a model and without any benchmark or tuning, and a start of it that would fetch a
file goes on without that file instead. The program never downloads a chat model for you: you point it at your
own files.

An engine never outlives the program. Closing Autumn Natter ends it in order, and when Autumn Natter crashes or is
killed, a small watcher beside the engine ends it and frees the graphics card, usually within two seconds. Only what
this copy of Autumn Natter started is ended.

Under the extra arguments field is a search over every argument of the chosen engine: llama.cpp, Strata, or
Autumn Engine when it is offered. Point at an argument, or use the arrow keys, to see what it does and which values
it takes; click it or press Enter to add it to the field. The lists of llama.cpp and Strata are read from the
installed engine, so they match its version; Strata's hold its `STRATA_…` settings too, which are written with `--set`. Arguments that Natter sets itself are shown greyed out, with the reason.

### Autumn Engine

Autumn Engine is a CUDA engine for Qwen4-35B-A3B on three cards, kept in a private repository, so the program
cannot fetch it. It is offered only when the program is started with `--autumnengine`; without the flag nothing
of it shows, and a model already set to it shows the choice greyed out and is not started.

With the flag, **Program** in the settings holds the folder of your own clone of the repository and a **Build**
button. The build runs `make` in that folder for the oldest card of this computer (`ARCH=sm_XY`, with the `nvcc`
on the PATH, or else the newest under `/usr/local/cuda*` and `/opt/cuda*`) and keeps the binary under
`engines/autumn` in the data folder, with a note of the commit it was built from. Pull the clone and press
**Build again** to update it; the Program tab, and the start of the engine, say when the sources changed since the
build. Linux x86_64, an NVIDIA card, `make` and the CUDA toolkit are needed.

Choose **Autumn Engine** under **Engine** in the Model tab. The context size, drafting (`--draft`, or `--no-mtp`
and `--ngram`), the loop adapter, the picture reader (`mmproj*.gguf` beside the model, and the picture token
limits), the thinking budget and the cards that are switched on are told to it in its own words, and the sampling
goes with every request. Several chats can be answered at the same time, each with the whole context size, by **Parallel
chats** or by `/orchestrate`. A **Chat template** of your own is used in place of the model's; one that cannot be read
stops the start and names the line. The n-gram table some models have stays on the SSD (`--offload-ngram-table`) unless
**Offload n-gram/lookup table** is Off. **Model load mode** has the engine's own words (`--load-mode`): on auto a model that
does not fit in memory is still run, its rarely used parts read from the SSD as they are needed. The KV cache type and
batch sizes have nothing like them there and are greyed out. Extra arguments the engine knows, such as `--lora`, pass as they are; ones
written for llama.cpp, such as `-t` or `-dev`, are left out, and the command line in the Model tab names them.

## Live weights

**Live weights** in the side bar opens a window in place of the chat. It looks into the model that is loaded and
changes it while it runs. A change holds from the next answer on. The file of the model is never written, so
unloading the model brings everything back.

**Every edit is recorded**, whether you made it by hand or a tool did, and each can be undone on its own, in any order.
The rows it changed are worked out again from the file and from the edits that stay, so nothing builds up, and with
every edit undone the model is its file again, byte for byte. If a later edit was worked out while the undone one was in
the model, the window says so. An undone edit stays in the list and can be put in again, at its old place among the
others.

The record is written to the drive before the weights are touched: what was asked for, what could be stored, when, and
what made it. It belongs to that one file of a model. After the model is unloaded, or after a crash, its edits are shown
as out, and one press puts them back. What an experiment changed and took back is recorded too, a list for each
experiment. The records are in `live-weights/record` in the data folder.

It works with the Qwen models that run on Strata (one card, from a GGUF file) and with every model of Autumn Engine. A
model of another family runs in Strata in an engine of its own, and llama.cpp cannot change weights while it runs. For
those the window says so and offers nothing else. A tool that the loaded model cannot be used with is grey in the list,
and says why: a model without experts has none to turn off, and Strata cannot stop an answer between two layers.

It is off until you press **Turn on**. The engine is then started with a door to its weights whose key only the
program has, and a web page cannot use it even with the key. **Turn off** closes it again.

| Tool | What it does |
| :-- | :-- |
| **Weights** | Every matrix by name, with what it is for, a picture of it and its numbers. Write numbers, or multiply, add, set, copy or add noise over rows and columns. Search all matrices for numbers, and narrow the search down. Compare the whole model with its file. |
| **Trace** | What the model would say if it stopped after each layer, and how likely a word of your choice is there. |
| **Compare traces** | Two texts, or one text before and after your changes, layer by layer. |
| **State map** | Texts as points: two are close when the model holds them in a similar state. |
| **Experts** | Which experts some texts use and others do not. Turn one off, or make it louder. |
| **Outliers** | Numbers far larger than the others of their matrix, and matrices unlike those of the other layers. |
| **Debugger** | Hold an answer between two layers, look at the state, change it, and go on layer by layer (Autumn Engine with a Qwen3.5 model). |
| **Change an answer** | Make the answer to a question begin with a word you choose, while other questions keep their answers. |
| **Directions** | Find what sets two groups of phrases apart, and push the answers that way: while the model runs, or in its weights. |
| **Turn experts off** | Turn off the experts your kind of questions uses least, and see what that costs. |
| **Ready-made edits** | Turn layers up, down or off, add noise, make the model surer, or make a word rarer. (Layers cannot be moved between the graphics card and the main memory while the model runs; the engine places them when it loads the model.) |
| **All edits** | Every edit ever made to this model. Undo any one of them while the others stay, and put it in again. |
| **Kept edits** | Give the changes a name and put them in again another time. None is put in by itself; the program can remind you of one when its model is loaded. |
| **Before and after** | The same questions to the changed model and to the model of the file. |
| **Test an edit** | Does it change what it should, and nothing else? About three in ten questions are held back and decide on their own. |
| **Where it is decided** | Which layer, and which part of it, an answer depends on. |
| **Self-improvement** | The model proposes changes of its own weights, and tasks that code can check decide. A change passes only if it wins on tasks nobody has seen before. |
| **Results** | What the experiments found, to be read again. |

Strata decides by timing which experts the processor computes and which the graphics card, so the same question gets
slightly different answers. An experiment would take that for an effect. While Live weights is on, **Repeatable answers**
therefore starts Strata so that it answers the same way each time. That costs speed on a card that does not hold the
whole model (57 in place of 135 tokens per second for Qwen4-35B-A3B on an RTX 5070 Ti), so it can be switched off for
chatting with a changed model.

Every tool that claims an effect tries the same change at places picked by chance as well, and says so when chance does
as much. What a matrix of few bits can hold is read back after each change, and the difference from what you asked
for is shown. While the weights are changed, **Edited weights** stands beside the name of the model in every chat.

## MCP servers

Under the **MCP** tab of the settings you add servers of the Model Context Protocol, and each one is a switch in the
Tools menu. A server is a program on this computer (`stdio`), a server on the network (`http`), or a few
functions of Python written in the settings, which the program runs for you with nothing but Python's own library.
Their tools reach the model as `mcp__<server>__<tool>`.

Two servers come with the program as **built in** rows, added with the port their application listens on:

- **Godot 4** over HTTP, from the Godot MCP Native plugin.
- **Blender**, from the official Blender Lab MCP server. The first time its tools are read, a pinned revision of its
  source is downloaded once, its SHA-256 is checked before a byte of it is opened, and a private Python environment
  with the `mcp` package is made under the data folder. After that nothing is downloaded. It needs Python 3.10 or
  newer and the Blender add-on running.

Both can point at an application on **another computer** by an address. Those links have no password and are not
encrypted, so use a trusted network or an SSH tunnel.

## Ad blocking in the browser

The browser reads the filter lists of [uBlock Origin](https://github.com/gorhill/uBlock) (uBlock filters, badware, EasyList and EasyPrivacy, fetched from the uBlock Origin project's mirror at start when they are missing or a week old, and kept in `adblock/` in the data folder). Its proxy refuses requests to the hosts that the lists name, and a style that hides the elements they name goes into every page. A webview cannot run the extension itself, so rules that need a path, a regular expression, a type of request, `:has-text()` or a scriptlet are left out, and none of uBlock Origin's code is in the program. It is switched off, and the lists are updated, under Browser in the Program settings.

## Remote mode

`./autumn-natter --remote` runs the same engine with no window and serves one page to your network: the chats, the
tools and every page of the settings. Nothing is pushed to the browser; the page polls. UPnP can open the port
beyond your network, only if you switch it on in the settings, on a port you choose.

Everything between the browser and the program is **encrypted end to end**: TLS 1.3 only, AES-256-GCM, and the hybrid
X25519MLKEM768 key exchange, so what is recorded today cannot be read later by a quantum computer. The program makes
a certificate of its own the first time (kept in `tls/` of the data folder, readable by its owner alone) and prints
its SHA-256 fingerprint when it starts. No authority vouches for it, so the browser warns once; compare the
fingerprint it shows with the one printed in the terminal. A plain `http://` address is sent on to the `https://`
one, and nothing is answered in the clear.

There is no password. Instead a browser that is new to the program is shown a code, and nothing else, until the user of
the host types that code in the terminal where `--remote` runs. The browser then holds a secret of its own in a cookie
and is not asked again. Typing `forget` there makes every browser ask again. The browsers let in are kept as hashes in
`tls/browsers.json`.

### Models on another computer

A computer that runs `--remote` can also lend its **models** to another Autumn Natter. In the window of the other
computer press the connect button at the top right and give the address of the host, such as `192.168.1.25:8723`.
A window pops up on the host's page asking its user to allow the connection, and nothing is answered until they do.
Both windows show the same **code**, worked out from the certificate the client was shown and from the request: if a
computer sits between the two, the codes differ, and the host's user refuses it. The client also holds to the first
certificate it saw for as long as the link stands. After that:

- the host's models, with the settings the host has for each, take the place of the local models list for as long as you stay connected;
- **everything else stays on your own computer**: the chats, the repositories, every tool, every file the model reads or writes, and every system prompt with its file paths. The host only runs the model;
- the requests and the answers go through a small bridge on your computer to the host, and the host loads the model you pick with its own settings of it.

Only computers on the local network can ask: a request from any other address is refused before anything is read, even when the router maps the port.

The link has the same encryption as the page (TLS 1.3, AES-256, post-quantum key exchange), and the permission lasts
until the host program is started again. An older Autumn Natter host, which spoke without encryption, is not
connected to. Pressing the button again disconnects. A chat's saved context is not kept while linked.

## Build

The window needs the web view of the system.

    Debian/Ubuntu:  sudo apt install libwebkit2gtk-4.1-dev build-essential libssl-dev libayatana-appindicator3-dev librsvg2-dev pkg-config
    Fedora:         sudo dnf install webkit2gtk4.1-devel openssl-devel libappindicator-gtk3-devel librsvg2-devel pkgconf-pkg-config
    Arch:           sudo pacman -S webkit2gtk-4.1 base-devel openssl libappindicator-gtk3 librsvg

To build and run in one command:

    ./run.sh                  # build, then open the window
    ./run.sh --remote         # build, then serve the page to the network
    ./run.sh --with-llama     # also build llama.cpp here, so you can chat

The script calls `./build.sh`, which keeps the toolchain, the crates and the build output under `./.local`, about
4 GB once built. `--fast` builds without LTO, `--debug` compiles fastest, `--check` only checks, and `--offline`
builds from a vendored copy. To build manually instead:

    cargo build --release     # the window lands in target/release

Run `./run.sh --help` for every flag of the build.

## Where things are kept

Chats, settings, the context of each chat, logs, repositories, the MCP database, and the edits and results of Live
weights (`live-weights`) are in the **data folder**
(`autumn_natter` under your config folder, or the one you give with `--data-dir` or in the settings). Models are read
from the models folder you choose. A chat's attachments sit in `.attachments` inside its working folder, and tasks
are kept in a database in the data folder, not in your repositories.

## Layout

The program is a workspace of two crates.

- `.` is the core: the engine, the settings, the store, the llama.cpp loader, every tool, the device list, UPnP and the page of the remote mode. It has no window, so it builds and tests with no web view.
- `src-tauri` is the desktop window: Rust on the back, and an HTML page under `frontend/` drawn by the web view of the system.

The page served to a browser is `web/page.html`, and it shares its scripts with the window (`frontend/*.js`, among them
the welcome flow in `welcome.js`). The two pages are kept in step, so a fault in the layout is found in a headless
browser with `tools/page-shot.js` before a user sees it. The pictures in this README are made by
`tools/readme_icons.py` from the icons of the program.

## Licence

MIT. See `LICENSE`.

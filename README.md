<div align="center">

<img src="assets/readme/banner.svg" width="100%" alt="Autumn Natter" />

### Chat with models that run on your own computer

Give a local model a terminal, your files, the web, your desktop, a design canvas and a team of helpers.<br />
Every conversation stays in your own folders.

[![Tests](https://github.com/frostyautumnleaf/autumn-natter/actions/workflows/rust.yml/badge.svg)](https://github.com/frostyautumnleaf/autumn-natter/actions/workflows/rust.yml)

[What it does](#what-it-does) &middot; [Get started](#get-started) &middot; [Tools](#tools) &middot; [Computer use](#computer-use) &middot; [Slash commands](#slash-commands) &middot; [Long chats](#long-chats) &middot; [Engines](#engines) &middot; [Live weights](#live-weights) &middot; [Remote mode](#remote-mode) &middot; [Build](#build)

<img src="assets/readme/screenshots/window.png" width="100%" alt="The window of Autumn Natter: the chats by repository on the left, an answer with the files it changed in the middle, and one of those files open beside it" />

</div>

Autumn Natter is a Rust program with a Tauri window. It starts an inference server on your computer for the model you
choose (llama.cpp's `llama-server`, or [Strata](#strata)) and gives the model tools to work with. The model runs on your
own cards and the chats are kept in your own data folder. Nothing of a conversation leaves the computer unless you give
the model a tool that reaches the web.

<h2 id="what-it-does"><img src="assets/readme/chat.svg" width="30" align="absmiddle" alt="" />&nbsp;What it does</h2>

<table>
<tr>
<td width="33%" valign="top"><img src="assets/readme/files.svg" width="36" alt="" /><br /><b>Works in your projects</b><br />Each repository has its own chats and working folder. The model runs commands, edits files, and shows every line it changed.</td>
<td width="33%" valign="top"><img src="assets/readme/design.svg" width="36" alt="" /><br /><b>Designs on a canvas</b><br />Pages, app screens and posters you can click through, on a canvas you move around and zoom.</td>
<td width="33%" valign="top"><img src="assets/readme/players.svg" width="36" alt="" /><br /><b>Leads a team</b><br />One chat hands parts of the work to several others, which all write at the same time.</td>
</tr>
<tr>
<td valign="top"><img src="assets/readme/images.svg" width="36" alt="" /><br /><b>Looks at images and video</b><br />A whole folder of images, or the frames of a video, on one labelled sheet, with details enlarged.</td>
<td valign="top"><img src="assets/readme/globe.svg" width="36" alt="" /><br /><b>Searches and browses</b><br />Web search, a browser it can click and type in, and a search over documents of your own.</td>
<td valign="top"><img src="assets/readme/media.svg" width="36" alt="" /><br /><b>Makes video and infographics</b><br />Cut, join and caption clips, and turn numbers into charts and animations.</td>
</tr>
<tr>
<td valign="top"><img src="assets/readme/fold.svg" width="36" alt="" /><br /><b>Keeps long chats going</b><br />When the context fills up, the model writes a summary and goes on from it. Nothing you see is removed.</td>
<td valign="top"><img src="assets/readme/shield.svg" width="36" alt="" /><br /><b>Runs commands in a sandbox</b><br />On Linux, a command sees only the chat's working folder: not your home folder, and not the network.</td>
<td valign="top"><img src="assets/readme/weights.svg" width="36" alt="" /><br /><b>Opens up the model</b><br />Look into the weights of the running model, change them, test the change, and undo it.</td>
</tr>
<tr>
<td valign="top"><img src="assets/readme/remote.svg" width="36" alt="" /><br /><b>Reaches your other devices</b><br />The same program as an encrypted page on your network, for a phone or another computer.</td>
<td valign="top"><img src="assets/readme/plug.svg" width="36" alt="" /><br /><b>Connects to other programs</b><br />MCP servers, with Godot 4 and Blender built in, or a few Python functions of your own.</td>
<td valign="top"><img src="assets/readme/chip.svg" width="36" alt="" /><br /><b>Sets up every model</b><br />Context, sampling, drafting and graphics cards for each model, and the exact command that will run.</td>
</tr>
<tr>
<td valign="top"><img src="assets/readme/pointer.svg" width="36" alt="" /><br /><b>Works in your programs</b><br />It reads what the windows on your desktop show, clicks and types, with a pointer of its own where the system allows one.</td>
<td valign="top"><img src="assets/readme/board.svg" width="36" alt="" /><br /><b>Thinks on a board with you</b><br />You both put up cards with ideas, facts and questions, and join them.</td>
<td valign="top"><img src="assets/readme/undo.svg" width="36" alt="" /><br /><b>Lets you take it back</b><br />Undo one file or everything an answer changed, or let the model work in a copy of the project first.</td>
</tr>
</table>

<h3><img src="assets/readme/think.svg" width="26" align="absmiddle" alt="" />&nbsp;Two ways to show the work</h3>

When an answer is finished, the work behind it folds into one line, such as *Worked for 2 minutes, 16 seconds*. Open the
line, and you see the work in the way you chose under **Show the work** in the settings. **Corporate** gathers all thoughts
and tool calls between two messages in one card. **Plain** gives each thought and each tool call a block of its own. This is
the same chat in both:

<table>
<tr>
<td width="50%" align="center"><img src="assets/readme/screenshots/corporate.png" width="100%" alt="The corporate display: one card of work between two messages, then the answer and the changed files" /><br /><b>Corporate</b></td>
<td width="50%" align="center"><img src="assets/readme/screenshots/plain.png" width="100%" alt="The plain display: a block for each thought and each file change, one of them open" /><br /><b>Plain</b></td>
</tr>
</table>

<h3><img src="assets/readme/design.svg" width="26" align="absmiddle" alt="" />&nbsp;Designs you can click through</h3>

Switch on **Mock-up designing** and ask for a page, an app or a poster. The model lays the canvas out to suit the task:
one large piece, a few directions to choose from, or a way through an app with arrows. Press a design to use it, point at
a part to say what should change, or set its colours and sizes yourself.

<img src="assets/readme/screenshots/canvas.png" width="100%" alt="The design canvas beside the chat, with four screens of a phone app joined by arrows" />

<h3><img src="assets/readme/players.svg" width="26" align="absmiddle" alt="" />&nbsp;A team that works at the same time</h3>

`/orchestrate 3 16384 <what you want>` turns the chat into the leader of three players with 16,384 tokens of context
each. The model gives every player a name, a role and a task. They work side by side and report back, and the side bar
shows each of them with its speed.

<img src="assets/readme/screenshots/players.png" width="100%" alt="A chat that leads three players, and the players in the side bar with their context and speed" />

<h3><img src="assets/readme/board.svg" width="26" align="absmiddle" alt="" />&nbsp;A board to think on</h3>

Switch on **Thinking board** to brainstorm, to find the cause of a problem or to make a decision. The board opens beside the
chat, and you and the model both put up cards, move them and join them. Press a card to ask for more like it, for arguments
against it or for evidence. When you are done, save the board as a file, or start a project from it.

<img src="assets/readme/screenshots/board.png" width="100%" alt="The thinking board beside the chat: what is known about a cold greenhouse, possible causes and next steps, joined by arrows" />

<h3><img src="assets/readme/undo.svg" width="26" align="absmiddle" alt="" />&nbsp;Nothing is final</h3>

Under every answer that changed files stands **Take back all**, and each file can be taken back on its own. This also covers
what terminal commands changed in the working folder. If you changed a file since, your lines stay, or the program asks first.

For a chat in a repository there is also the **Safe copy**, in the menu of the Sandbox badge. The model then works in a copy
of the project. You see every file and line that would change, run the program before and after, and take over all of it or
only the parts you like.

<img src="assets/readme/screenshots/safecopy.png" width="100%" alt="The safe copy beside the chat: the lines that would change, each with a tick, and the output of the program before and after" />

<h3><img src="assets/readme/images.svg" width="26" align="absmiddle" alt="" />&nbsp;Images on one sheet</h3>

The model puts many images on one labelled sheet, which costs far less context than one image after another. It does the
same with the frames of a video or GIF, and it can crop a part out to see a detail enlarged.

<img src="assets/readme/screenshots/images.png" width="100%" alt="Nine photos of a folder on one labelled sheet, and the one the model chose open beside the chat" />

<h3><img src="assets/readme/media.svg" width="26" align="absmiddle" alt="" />&nbsp;Your numbers as an infographic</h3>

With **Media management** the model turns text, tables and numbers into infographics and animations, and cuts, joins and
captions video. The result opens beside the chat.

<img src="assets/readme/screenshots/infographic.png" width="100%" alt="An infographic made from a table of weather measurements, open beside the chat" />

<h3><img src="assets/readme/plan.svg" width="26" align="absmiddle" alt="" />&nbsp;A plan before the work</h3>

<img align="right" src="assets/readme/screenshots/plan.png" width="440" alt="The questions of the model about a plan, with answers to choose from" />

`/plan` followed by what you want turns the chat into planning. The model looks around, asks what it cannot know, and lets
you answer by choosing. Then it writes the plan: the goal, what must be true at the end, the files it will touch, and the
steps.

Nothing is built until you say so. Read the plan, and write what should be different. When you say it is good, the
conversation about the plan is closed and the plan becomes the first message of the work, with the context free again.

<br clear="both" />

<h2 id="get-started"><img src="assets/readme/start.svg" width="30" align="absmiddle" alt="" />&nbsp;Get started</h2>

You need [Rust](https://rustup.rs) 1.94 or newer (the build script installs it inside the checkout if it is missing), the
[web view of your system](#build), and a model file (GGUF).

```bash
git clone https://github.com/frostyautumnleaf/autumn-natter
cd autumn-natter
./run.sh
```

A short welcome asks where things live, how much the model should remember, what it may do, and how the work is shown.
Every answer is a setting you can change later. If there is no `llama-server` on the computer, install a ready-made
llama.cpp under **Program** in the settings, or build one in the checkout with `./run.sh --with-llama`.

Then put your model in the models folder, pick it in the top bar, and write a message. The program never downloads a chat
model for you.

| Command | What it does |
| :-- | :-- |
| `./run.sh` | Build if needed, then open the window |
| `./run.sh --remote` | Build if needed, then serve the page to your network, with no window |
| `autumn-natter` | The built program: the window on this computer |
| `autumn-natter --remote --port 9000` | The page on another port (8723 by default) |
| `autumn-natter --data-dir <folder>` | Keep chats and settings in another folder |
| `autumn-natter --help` | Every argument |

<h2 id="tools"><img src="assets/readme/tools.svg" width="30" align="absmiddle" alt="" />&nbsp;Tools</h2>

The **Tools** badge under the chat composer has a line for every tool, with three positions:

- **On**: the model has the tool from the start.
- **On demand**: the model knows what the tool is for and loads it when it needs it. That keeps the context small.
- **Off**: the model does not have it.

What you choose there is what the next new chat starts with.

<img src="assets/readme/screenshots/tools.png" width="640" alt="The Tools menu, where each tool is off, on demand or on" />

A fresh install starts with Track tasks, Show progress, Name the chat, Offer files and Offer step-by-step list on.
Everything that touches your computer or the web is off until you switch it on.

Commands run in a sandbox made with [bubblewrap](https://github.com/containers/bubblewrap), which you control with the
**Sandbox** badge. There you can also allow the network, `pip install`, or `wget` and fetching. File edits are made by the
program itself, only in the working folder, whether the sandbox is on or off.

An answer that changed files ends with a list of them, by folder, with the lines added and removed. Click a file to read
the lines. The model links the files it names, and a click opens them beside the chat at the right line: text, code,
Markdown, HTML, images, video, sound and PDF.

<details>
<summary><b>Every tool</b></summary>
<br />

| Tool | What the model can do |
| :-- | :-- |
| **Terminal commands** | Run a command or a whole script in the working folder. A long one can go on in the background while the model does something else, and its result comes back by itself. A badge counts the running ones, and the **Terminal tasks** tab shows and stops them. |
| **Live Python** | Run Python that keeps its variables from one call to the next, with exact maths, and plots shown in the chat. It always runs in a sandbox of its own, with no network. Python is downloaded once (80 MB). |
| **File management** | Create and change files. The changes of one call are written together or not at all. |
| **View images** | Look at images in the working folder or on the web, many of them on one labelled sheet. Look at a video or GIF as a sheet of its frames, each with its time (a video needs `ffmpeg`). Enlarge parts of an image. See an HTML file as a browser draws it (needs Firefox and Python 3). |
| **Virtual screen** | Run a program that has a window, such as a game or an app it made, on a screen that exists only in memory. It sees pictures of it, clicks and types there, and your own screen, mouse and keyboard are not touched. Programs run as terminal commands do, in the sandbox when it is on, and draw with the processor unless the model asks for the graphics card (NVIDIA). Works on a computer without a desktop as well (Linux, needs `Xvfb`: package `xvfb` on Debian/Ubuntu, `xorg-x11-server-Xvfb` on Fedora, `xorg-server-xvfb` on Arch). |
| **Ask questions** | Stop and ask you a question, with up to five answers to choose from. |
| **Suggest next steps** | End an answer with up to three buttons, each one a next step. |
| **Media management** | Inspect, cut, join and caption video. Make infographics and animations from text, tables, charts and shapes. Render MP4, WebM, MOV, GIF or PNG. Video and sound need `ffmpeg`. |
| **Mock-up designing** | Draw working designs on a canvas beside the chat. They are ordinary HTML files in the `designs` folder of the working folder, and each can be saved as a page or a picture. On the canvas they reach nothing on the web except Google Fonts. The model checks its designs with Firefox and Python 3. |
| **Thinking board** | Put cards with ideas, facts and questions on a board beside the chat, and join them. A fact needs a source you can open. |
| **Manually summarise** | Put the conversation into a handoff summary when it chooses to. |
| **Track tasks** | Keep a task list for the working folder that outlives the chat, and check it before ending an answer. |
| **Show progress** | Show what it is doing as a list at the end of the chat, and tick each item off. |
| **Name the chat** | Give a new chat a short name. |
| **Offer files** | Offer files it made as download blocks under the answer. |
| **Offer step-by-step list** | Show the steps of some work in a block, one at a time. |
| **Search** | Search the web and read a page as plain text. |
| **Subchats** | Hand a long reading job to a helper chat, so that what it reads stays out of this chat's context. |
| **Second opinion** | Have the finished work checked by a fresh chat, which sees your messages, the result and the changed files, but not how the work was made. |
| **Agentic: Browser use** | Open public pages, read, click, type, scroll and manage tabs, in a browser panel in the side bar. |
| **Agentic: Private workspace** | Open and use programs on an invisible desktop of its own, which you can watch in the side bar (Linux). See [Computer use](#computer-use). |
| **MCP servers** | Use the [MCP servers](#mcp-servers) you added, each with its own switch. |

</details>

<details>
<summary><b>Sources: let the model search your own documents</b></summary>
<br />

The plus beside the chat composer has **Add RAG sources**. Drop files or folders there, and switch **RAG** on in the same
menu. Every chat of that working folder can then find the passages that match a question. The files are kept in `.sources`
in the working folder, and the index is kept in the data folder. It needs an embedding model, which you install under
**Program** in the settings.

</details>

<details>
<summary><b>Ad blocking in the browser</b></summary>
<br />

The browser uses the filter lists of [uBlock Origin](https://github.com/gorhill/uBlock): uBlock filters, badware, EasyList
and EasyPrivacy. They are fetched when they are missing or a week old, and kept in `adblock/` in the data folder. Requests
to the hosts they name are refused, and the elements they name are hidden.

A web view cannot run the extension itself, so rules that need a path, a regular expression, a type of request,
`:has-text()` or a scriptlet are left out. None of uBlock Origin's code is in the program. Switch it off, or update the
lists, under **Browser** in the Program settings.

</details>

<h2 id="computer-use"><img src="assets/readme/pointer.svg" width="30" align="absmiddle" alt="" />&nbsp;Computer use</h2>

Open **Computer use** in the side bar and say what should be done. The model works in the programs on your desktop: it opens
them, reads what their windows show, clicks and types.

<img src="assets/readme/screenshots/computer.png" width="100%" alt="Computer use: the task and its steps on the left, and on the right the text editor the model writes in, with its orange pointer and the companion that names the task" />

- **It reads a list, not pictures.** The list comes from the accessibility service of the system. Text that a program only
  draws is recognised on your processor. After each step the model hears only what changed, usually 20 to 80 tokens, where a
  picture of the screen costs 1,000 or more. A model that cannot see pictures can use it too.
- **It talks to you on the screen.** What it has to say appears in a few words beside the thing it is about and goes away by
  itself; a question stays until you answer. Click its companion to type to it right there. The window keeps every step to
  read later.
- **It opens your files by name.** Ask for "the shopping list on my desktop", and it comes up in the program you use for it.
- **You keep your pointer** wherever the system allows it. The model's own pointer shows where it is working.
- **You can stop it at any time**: in the window, at the companion on your screen, or by pushing your pointer into a corner
  of the desktop.
- **It has limits.** It never touches password and permission windows, and it is told to ask before it sends, buys, deletes or
  signs in.

It runs on Linux (KDE, Sway, GNOME and X11), Windows and macOS, on one screen or several. macOS asks you to allow
Accessibility and Screen Recording, and GNOME on Wayland asks once before the pointer moves. The text recognition is fetched
from Hugging Face when you press **Download** (13 MB, or 22 MB for Chinese and Japanese). A small model manages everyday
tasks of up to about ten steps and gets lost in longer ones.

<details>
<summary><b>Whose pointer moves on which system</b></summary>
<br />

| System | What happens |
| :-- | :-- |
| KDE, Windows | Plain clicks go by touch, and your pointer stays where it is. For a right click, the wheel or dragging it is borrowed for a moment and put back. |
| X11 | The model has a second pointer with its own keyboard, so you can go on working. In programs built on Chromium 137 to 159, such as Chrome and Electron, that pointer is there only for the moment of each action. |
| Sway, Hyprland | The model has a virtual pointer, and yours is put back after each action |
| macOS | Your pointer is borrowed for each click and put back |
| GNOME on Wayland | The model moves your pointer |

**Whose pointer** in the settings of the window changes this: always a pointer of its own, as far as the system allows it, or
always yours.

</details>

<details>
<summary><b>A private workspace instead of your desktop (Linux)</b></summary>
<br />

Switch on **Private workspace** in the Tools menu, and the model of a chat gets an invisible desktop of its own. It opens
programs there and works with them, and you watch in the side bar. Nothing on your own desktop moves. Programs opened there
run as you, outside the sandbox.

It needs `sway` and `grim`. `build.sh` installs them on Debian/Ubuntu, Fedora and Arch when it runs in a Wayland session (it
may use `sudo`). Otherwise install them yourself.

</details>

<details>
<summary><b>Speaking instead of typing</b></summary>
<br />

Switch on **Microphone in the message box** in the settings of the window. What you say in English is written down on this
computer and sent as a message. It is off by default, the speech model is 60 MB, and the microphone is open only after you
press it.

</details>

How all of this is built is in [docs/computer-use.md](docs/computer-use.md).

<h2 id="slash-commands"><img src="assets/readme/slash.svg" width="30" align="absmiddle" alt="" />&nbsp;Slash commands</h2>

Type `/` at the start of a message, or press the slash button. Commands are found by name or by what they do. What is on in
a chat stands as a tag over the chat composer, and the cross of a tag stops it.

| Command | Written as | What it does |
| :-- | :-- | :-- |
| **Plan** | `/plan <text>` | Plan a large piece of work before any of it is done. The model writes the plan, asks you questions, and changes the plan as you answer. When you release it, the plan becomes the first message of a fresh chat. |
| **Goal** | `/goal <text>` | Give the chat a goal. The model sets its own acceptance criteria and keeps working until it has verified them, or pauses. |
| **Orchestrate** | `/orchestrate <players> <context> <text>` | Let the chat lead several others that work at the same time, each with its own context. |
| **Evaluation** | `/evaluation <seed>` | Make answers repeatable: temperature 0, a fixed seed, one answer at a time. |
| **Send when** | `/program` | Hold a message until an answer has the words you name, then send it. |
| **Skills** | `/skills` | Give the model one or more [skills](#skills): what it has to know for a kind of work. They stay on for the chat until you take them off. |
| **Second opinion** | `/review` | Have a fresh chat check the finished work. It reports back, and the model corrects what is right. |
| **Summarise** | `/summarise` | Write a handoff summary now, and go on from it. |

<h2 id="writing-messages"><img src="assets/readme/write.svg" width="30" align="absmiddle" alt="" />&nbsp;Writing messages</h2>

Markdown is drawn as you write it: lists, tasks, headings, quotes, code, tables, links and **bold** words. The message looks
the same after it is sent, and the model gets the text as you wrote it. Drop, paste or choose pictures, videos, PDF and RTF
documents, and text files of any kind.

You can write while the model is working. **Enter** sends the message into the running answer, and the model reads it at its
next step. A command it is waiting for goes on in the background. **Shift+Enter** keeps the message until the answer has
ended; on a phone, hold the send button for that.

| Key | What it does |
| :-- | :-- |
| **Shift+Enter** | A new line, which goes on with the list. On an empty item it ends the list. On a phone, Enter does this. While an answer runs, it sends the message for afterwards. |
| **Tab**, **Shift+Tab** | Move an item in or out |
| **Ctrl+Shift+8**, **7**, **9** | Turn the lines you chose into a list of dots, numbers or tasks, and back |
| **Ctrl+B**, **Ctrl+I**, **Ctrl+E** | Bold, italic, code |
| **Ctrl+Shift+V** | Paste the bare words |
| **Ctrl+Shift+F** | Search all chats |

A list you copy out of the chat is a real list in the program you paste it into, and a list you copy from a web page comes
into the chat composer as Markdown.

**Search all chats** at the top of the side bar looks through every message of every repository, and a hit opens the chat at
that place. A **Temporary chat** is never saved: it is gone when you close it, with its files.

<h2 id="long-chats"><img src="assets/readme/fold.svg" width="30" align="absmiddle" alt="" />&nbsp;Long chats</h2>

When the context window fills up, the model writes a **handoff summary** and the chat goes on from it. Everything stays on
the screen, and your first message is never dropped. You choose when it starts: at a share of the context (85 per cent by
default), or when fewer than a number of tokens are left (10,240 by default). The players of an orchestration have a limit
of their own. You can also keep the last part of the chat beside the summary, or turn summaries off.

<img src="assets/readme/screenshots/long.png" width="100%" alt="A chat that reached its limit while the model was working, and the summary being written" />

A row above the chat shows the message whose answer you are reading. Its strip has a bar for each of your messages and a
tall mark for each summary, and its list searches messages, answers and summaries.

<details>
<summary><b>What happens in unusual cases</b></summary>
<br />

- The limit is watched while the model writes, not only between answers. An answer or a tool call that reaches it is cut
  there. What was written stays in the chat, and the model goes on after the summary. If the summary frees too little space
  and the limit is reached again, the answer ends and tells you to ask for the work in smaller parts.
- The summary is asked for at the end of the conversation as it stands, so the engine does not read the chat again. Its
  length is not limited. A model that calls a tool in place of writing it is asked again.
- If no summary arrives, nothing is lost: the marker in the chat offers **Write the summary again**.

The rule is `compaction_wanted` in `src/config.rs`, and the work is in `run_handoff`, `maybe_compact` and `make_room` in
`src/engine.rs`.

</details>

<h2 id="engines"><img src="assets/readme/chip.svg" width="30" align="absmiddle" alt="" />&nbsp;Models and engines</h2>

Each model has its own settings: context size, sampling, drafting, cache, chat template, thinking budget, and which graphics
cards it may use with how much memory. The page shows the exact command the next answer will run. Under the extra arguments
is a search over every argument of the engine, with what it does and the values it takes.

<img src="assets/readme/screenshots/model.png" width="640" alt="The settings of a model: its extra arguments, and the search over every argument of the engine" />

Under **Program** in the settings you choose the llama.cpp that is run:

- **Newest, installed by Autumn Natter.** The newest build for your computer is downloaded from the llama.cpp releases and
  checked against its SHA-256. It can keep itself up to date, and you can go back to the build before it.
- **My own build.** A folder that holds `llama-server`, or a llama.cpp checkout that was built.

An engine never outlives the program. If Autumn Natter crashes or is killed, a small watcher ends the engine and frees the
graphics card, usually within two seconds.

<h3 id="strata">Strata</h3>

[strata-autumn-edition](https://github.com/frostyautumnleaf/strata-autumn-edition) is installed from the same place and
chosen for a model under **Engine** in the Model tab. It runs the model families it was made for, and it takes video as
video. It is compiled on your computer in the background: that needs Linux x86_64, an NVIDIA or AMD card, git, a C++
compiler, Python 3.10 or newer and, for NVIDIA, the CUDA toolkit.

<details>
<summary><b>How the settings are told to Strata</b></summary>
<br />

- `-c` becomes `--context`, the KV cache type `--kv`, the batch size `--set prefill=`, the checkpoints and cache ram
  `--set prompt-cache=` and `--set conversation-cache-mib=`, and the video memory budget `--set vram-reserve-mib=`. The
  sampling goes with every request.
- Settings with nothing like them in Strata are left out. The Model tab underlines every extra argument and says what
  Strata is told for it.
- Arguments written for llama.cpp are translated, for example `-lzm on` to `--ple-io direct` and `-t` to `--pool-workers`.
  Options of `strata launch` pass as they are.
- Qwen4-35B-A3B has a shape of its own, so the installation also compiles the `q4_lite` engine for it (NVIDIA only, a
  further 10 to 20 minutes). With drafting set to MTP, the draft layer is made from the `mtp-….gguf` file beside the model,
  the file named in **Draft model file**, or `-mtp` in the extra arguments.
- Strata is installed without a model, a benchmark or tuning. A start that would fetch a file goes on without that file.

</details>

<h2 id="live-weights"><img src="assets/readme/weights.svg" width="30" align="absmiddle" alt="" />&nbsp;Live weights</h2>

**Live weights** in the side bar looks into the loaded model and changes it while it runs. See what the model would say
after each of its layers, find the numbers behind an answer, change them, and test whether the change did what it should
and nothing else.

<img src="assets/readme/screenshots/weights.png" width="100%" alt="Live weights: what the model would say after each of its layers" />

- **The file of the model is never written.** Unloading the model brings everything back.
- **Every edit is recorded** and can be undone on its own, in any order. With every edit undone, the model is its file
  again, byte for byte.
- **Chance is ruled out.** A tool that claims an effect tries the same change at places picked at random, and says so when
  that does as much.

It works with the Qwen models that run on Strata (one card, from a GGUF file). llama.cpp cannot change weights while it
runs. It is off until you press **Turn on**.

<details>
<summary><b>The tools of Live weights</b></summary>
<br />

| Tool | What it does |
| :-- | :-- |
| **Weights** | Every matrix by name, with what it is for, a picture of it and its numbers. Write numbers, or multiply, add, set, copy or add noise over rows and columns. Search all matrices for numbers, and narrow the search down. Compare the whole model with its file. |
| **Trace** | What the model would say if it stopped after each layer, and how likely a word of your choice is there. |
| **Compare traces** | Two texts, or one text before and after your changes, layer by layer. |
| **State map** | Texts as points: two are close when the model holds them in a similar state. |
| **Experts** | Which experts some texts use and others do not. Turn one off, or make it louder. |
| **Outliers** | Numbers far larger than the others of their matrix, and matrices unlike those of the other layers. |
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

A tool the loaded model cannot be used with is grey in the list and says why.

</details>

<details>
<summary><b>How edits are kept, and repeatable answers</b></summary>
<br />

The record is written to the drive before the weights are touched: what was asked for, what could be stored, when, and what
made it. It belongs to that one model file, in `live-weights/record` in the data folder. After the model is unloaded, or
after a crash, its edits are shown as out, and one press puts them back. What a matrix of few bits can hold is read back
after each change, and the difference from what you asked for is shown.

While Live weights is on, the engine has a door to its weights whose key only the program has. **Turn off** closes it again.
While the weights are changed, **Edited weights** stands beside the name of the model in every chat.

Strata decides by timing which experts run on the processor and which on the graphics card, so the same question gets
slightly different answers. An experiment would take that for an effect, so **Repeatable answers** makes Strata answer the
same way each time. That costs speed on a card that does not hold the whole model (57 in place of 135 tokens per second for
Qwen4-35B-A3B on an RTX 5070 Ti), so you can switch it off for chatting with a changed model.

</details>

<h2 id="skills"><img src="assets/readme/slash.svg" width="30" align="absmiddle" alt="" />&nbsp;Skills</h2>

A skill is a text that teaches the model one kind of work. Type `/skills`, tick one or several, and write your message. Two
come with the program:

- **Blender**: modelling, clothes, hair, materials, baking, rigs, animation, sets, pictures, films, checks and export, all
  with Blender's Python.
- **Godot**: scenes, GDScript, physics, cameras, interface, sound, shaders, opponents, networking, tests and export, for
  games and programs in Godot 4.

Both are long: about 79,000 tokens for Blender and 46,000 for Godot. Give the model a context of 128K or more for one of
them, and more for both. Their files of code lie ready in a folder, so the model copies them instead of typing them.

Add skills of your own under the **Skills** tab of the settings. A file of code in a skill, under a line with its name such
as `**tools/check.py**`, is laid ready for the model in the same way.

A skill chosen for the first message is part of the system prompt. Changed later, it goes in with your next message, so the
chat does not have to be read again; the next summary puts the skills that are on then into the system prompt.

<h2 id="mcp-servers"><img src="assets/readme/plug.svg" width="30" align="absmiddle" alt="" />&nbsp;MCP servers</h2>

Add servers of the Model Context Protocol under the **MCP** tab of the settings. Each one becomes a switch in the Tools menu.
A server is a program on this computer (`stdio`), a server on the network (`http`), or a few Python functions written in the
settings, which need nothing but Python itself. Two are built in:

- **Godot 4** over HTTP, from the Godot MCP Native plugin.
- **Blender**, from the official Blender Lab MCP server. It needs Python 3.10 or newer and the Blender add-on running. The
  first time, a fixed version of its source is downloaded and checked against its SHA-256.

Both can reach an application on **another computer** by its address. Those links have no password and are not encrypted, so
use a trusted network or an SSH tunnel.

<h2 id="remote-mode"><img src="assets/readme/remote.svg" width="30" align="absmiddle" alt="" />&nbsp;Remote mode</h2>

`autumn-natter --remote` runs the same program with no window and serves one page to your network: the chats, the tools and
every page of the settings.

- **Encrypted.** TLS 1.3 with AES-256-GCM and the post-quantum X25519MLKEM768 key exchange. The program makes its own
  certificate, so the browser warns you once. Compare the fingerprint it shows with the one in the terminal.
- **No password.** A browser that is new to the program shows a code, and you type that code in the terminal where the
  program runs. Typing `forget` there makes every browser ask again.
- **On your network only.** The router opens the port to the internet only if you switch on **Share on the network** (UPnP)
  in the settings.

### Models on another computer

A computer that runs `--remote` can also lend its models to another Autumn Natter. Press the connect button at the top right
of the window and give the address of the host, such as `192.168.1.25:8723`. Both computers show the same code, and the user
of the host allows the connection. The host then runs the model. The chats, tools and files stay on your own computer.

<details>
<summary><b>More about the connection</b></summary>
<br />

- The code is worked out from the certificate and the request. If a computer sits between the two, the codes differ, and the
  user of the host should refuse.
- The models of the host take the place of your own list for as long as you stay connected, with the settings the host has
  for each. The permission lasts until the host program is started again.
- Only computers on the local network can ask, even when the router maps the port.
- A chat's saved context is not kept while linked. An older host, which spoke without encryption, is not connected to.
- The certificate is in `tls/` in the data folder, readable by its owner alone. The browsers let in are kept as hashes in
  `tls/browsers.json`. A plain `http://` address is sent on to the `https://` one.

</details>

<h2 id="build"><img src="assets/readme/build.svg" width="30" align="absmiddle" alt="" />&nbsp;Build</h2>

The window needs the web view of your system:

| System | Packages |
| :-- | :-- |
| Debian, Ubuntu | `sudo apt install libwebkit2gtk-4.1-dev build-essential libssl-dev libayatana-appindicator3-dev librsvg2-dev pkg-config` |
| Fedora | `sudo dnf install webkit2gtk4.1-devel openssl-devel libappindicator-gtk3-devel librsvg2-devel pkgconf-pkg-config` |
| Arch | `sudo pacman -S webkit2gtk-4.1 base-devel openssl libappindicator-gtk3 librsvg` |

`./run.sh` calls `./build.sh`, which keeps the toolchain, the crates and the build output under `./.local`, about 4 GB once
built. `--fast` builds without link-time optimisation, `--debug` compiles fastest, `--check` only checks, and `--offline`
builds from a vendored copy. `./run.sh --help` lists every flag. To build by hand:

```bash
cargo build --release                  # the program is target/release/autumn-natter
cargo test -p autumn-natter-core       # the tests, with no display or model needed
```

<details>
<summary><b>Where things are kept</b></summary>
<br />

- **The data folder** holds chats, settings, the saved context of each chat, logs, repositories, tasks, thinking boards, safe
  copies, what is needed to take changes back, installed engines and the edits of Live weights. It is `autumn_natter` in your config folder, or the one you choose in the settings or with
  `--data-dir`.
- **The models folder** is the one you choose. Models are only read from it.
- **A chat's working folder** holds its attachments in `.attachments`, its sources in `.sources` and its designs in `designs`.

</details>

<details>
<summary><b>How the source is laid out</b></summary>
<br />

- `src` is the core: the engine, the settings, the store, every tool and the remote page. It has no window, so it builds and
  tests with no web view.
- `src-tauri` is the desktop window, and `frontend` the page it shows.
- `web/page.html` is the page served to a browser. It shares its scripts with the window (`frontend/*.js`), and the two pages
  are kept in step.
- `src/computer` is Computer use, explained in [docs/computer-use.md](docs/computer-use.md). `tests/desktop` runs it on
  invisible desktops.
- `tools` has the checks of the pages, and `readme_icons.py`, which draws the banner and the icons above.

</details>

## Licence

Copyright (C) 2026 frostyautumnleaf

Autumn Natter is free software under the **GNU Affero General Public License, version 3** (AGPL-3.0-only), with no warranty.
You may use, change and share it. Whoever passes it on, or lets others use a changed version over a network, must offer
them the source under the same licence. See [LICENSE](LICENSE).

Browser use and computer use contain code from [Unsloth Studio](https://github.com/unslothai/unsloth), AGPL-3.0-only,
Copyright 2026-present the Unsloth AI Inc. team: `frontend/page-agent.js`, a part of `frontend/agentic-browser.js`,
`src/page_proxy.rs`, `src/pipewire_capture.rs`, most of `src/agentic`, and parts of `budget.rs`, `keys.rs` and `rules.rs` in
`src/computer`. It was ported and changed for this program.

The Blender skill takes up the subjects of [blender-skills](https://github.com/EL4CTEO/blender-skills) by EL4CTEO, under the
[MIT licence](src/skills/LICENSE-blender-skills.txt).

Computer use follows [Autumn Air](https://github.com/frostyautumnleaf/autumn-air) (Apache-2.0, by the same author). The notes
it puts on the screen are set in DM Sans, under the
[SIL Open Font License](src/computer/stage/art/OFL-DMSans.txt).

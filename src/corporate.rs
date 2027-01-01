// Corporate display groups thinking and adjacent tool calls in activity cards. Assistant
// messages appear between the cards. The older work blocks can still be read from saved chats.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::command_words;
use crate::tasks;
use crate::rag;
use crate::planning;
use crate::mcp;
use crate::media;
use crate::mockup;
use crate::askuser;
use crate::display;
use crate::cropimage;
use crate::download;
use crate::editfile;
use crate::goal;
use crate::progress_list;
use crate::search;
use crate::steps;
use crate::suggest;
use crate::summarise;
use crate::tools;
use crate::viewimage;
use crate::viewpage;
use crate::viewvideo;

// Legacy marker retained to display saved cards created by earlier versions.
pub const NAME: &str = "work_log";

// Legacy marker retained to display saved cards created by earlier versions.
pub const FINISH_NAME: &str = "finish_answer";

// One block of work made by a real tool call. Fields for model-written headings and nested
// progress lines remain so saved cards from earlier versions can still be read.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct WorkBlock {
    // The header of the block, as it is shown.
    pub head: String,
    // The header the block takes once its call returns, where that is not the same text in the
    // past: a command said in words, from all of the command and not the part the block keeps.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub done_head: String,
    // The short lines under the header.
    #[serde(default)]
    pub lines: Vec<String>,
    // The tool the block means.
    #[serde(default)]
    pub tool: String,
    // The call the block means, so that a block is put right and not added twice while an
    // answer arrives.
    #[serde(default)]
    pub id: String,
    // The id the model gave the call. It connects the block shown while the call is being
    // written to the block that remains while the tool runs and after it returns.
    #[serde(default)]
    pub call_id: String,
    // True when the call returned, and true then only when it returned without remaining for an
    // error.
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub failed: bool,
    // What a call that changed a file did to it: lines put in, lines taken out.
    #[serde(default)]
    pub adds: i64,
    #[serde(default)]
    pub cuts: i64,
    // True when a terminal call only reads files with cat. It stays in the reading state until
    // the model has processed the output, then the card reports the read as complete.
    #[serde(default)]
    pub reading: bool,
    // The command a run of the terminal ran. The corporate display hides the block of the call,
    // so this is the only place a user can read what ran.
    #[serde(default)]
    pub command: String,
    // The file, or the files, a call worked on. Empty for a call that worked on nothing a name
    // reaches.
    #[serde(default)]
    pub file: String,
    // The number of images in a call, for singular and plural completed headings.
    #[serde(default)]
    pub image_count: usize,
    // The text that returned, short. An error is extracted from these, for no other block of
    // the call remains while the mode is on.
    #[serde(default)]
    pub output: String,
    // Nested blocks in legacy saved cards.
    #[serde(default)]
    pub sub: Vec<WorkBlock>,
    // True when this is a progress line from a legacy saved card.
    #[serde(default)]
    pub line: bool,
    // True when the block means several calls of one tool made one after another with nothing
    // of another type between. The calls are inside it, and its header is reported in the
    // plural.
    #[serde(default)]
    pub group: bool,
}

// The header of the one block while the model is thinking.
pub const THINKING: &str = "Thinking";

// The header of the one block when the model thought and did nothing else. A block that was at
// "Thinking" does not end at "Done", for the thinking is all of what the answer did.
pub fn thought_head(ms: u64) -> String {
    let secs = ((ms as f64) / 1000.0).round() as i64;
    let secs = if secs < 1 { 1 } else { secs };
    if secs == 1 {
        String::from("Thought for 1 second")
    } else {
        format!("Thought for {secs} seconds")
    }
}

// The header of the one block when nothing of the work is going on.
pub const WORKING: &str = "Working";

// A short live heading for the first user-visible line of a progress update.
pub fn live_head_from_text(text: &str) -> String {
    let line = text
        .lines()
        .find(|one| !one.trim().is_empty())
        .unwrap_or_default()
        .trim();
    if line.is_empty() {
        String::new()
    } else {
        one_line(String::from(line))
    }
}

// The header of the one block of an answer that came to its end with nothing of the work in it.
pub const DONE: &str = "Done";

// What every tool of the program is doing, did, is doing time after time and did time after
// time. A tool added to the program takes its row here: a check goes over all that are offered.
fn tool_words(name: &str) -> Option<[&'static str; 4]> {
    Some(match name {
        tools::TOOL_NAME => ["Running", "Ran", "Running commands", "Ran commands"],
        editfile::EDIT_NAME => ["Editing file", "Edited a file", "Editing files", "Edited files"],
        editfile::CREATE_NAME => ["Creating file", "Created a file", "Creating files", "Created files"],
        search::NAME => ["Searching the web", "Searched the web", "Searching the web", "Searched the web"],
        rag::NAME => ["Searching the sources", "Searched the sources", "Searching the sources", "Searched the sources"],
        display::NAME => ["Showing files", "Showed files", "Showing files", "Showed files"],
        download::NAME => ["Offering files", "Offered files", "Offering files", "Offered files"],
        suggest::NAME => ["Offering a next step", "Offered a next step", "Offering next steps", "Offered next steps"],
        steps::NAME => ["Writing the steps", "Wrote the steps", "Writing the steps", "Wrote the steps"],
        crate::python::NAME => ["Running Python", "Ran Python", "Running Python", "Ran Python"],
        crate::background::NAME => ["Looking at a background task", "Looked at a background task", "Looking at background tasks", "Looked at background tasks"],
        crate::chat_title::NAME => ["Naming the chat", "Named the chat", "Naming the chat", "Named the chat"],
        crate::toolload::NAME => ["Loading tools", "Loaded tools", "Loading tools", "Loaded tools"],
        progress_list::SHOW_NAME => ["Setting up the progress list", "Set up the progress list", "Setting up the progress list", "Set up the progress list"],
        progress_list::UPDATE_NAME => ["Updating the progress list", "Updated the progress list", "Updating the progress list", "Updated the progress list"],
        progress_list::CLEAR_NAME => ["Clearing the progress list", "Cleared the progress list", "Clearing the progress list", "Cleared the progress list"],
        viewimage::NAME | viewimage::ONE_NAME => ["Looking at a picture", "Viewed image", "Looking at pictures", "Viewed images"],
        viewpage::NAME => ["Looking at a page", "Viewed a page", "Looking at pages", "Viewed pages"],
        crate::virtualscreen::NAME => ["Using the virtual screen", "Used the virtual screen", "Using the virtual screen", "Used the virtual screen"],
        viewvideo::NAME => ["Looking at a video", "Viewed a video", "Looking at videos", "Viewed videos"],
        cropimage::NAME => ["Cropping an image", "Cropped image", "Cropping images", "Cropped images"],
        summarise::NAME => ["Summarising the conversation", "Summarised the conversation", "Summarising the conversation", "Summarised the conversation"],
        goal::CRITERIA_NAME => ["Setting acceptance criteria", "Set acceptance criteria", "Setting acceptance criteria", "Set acceptance criteria"],
        goal::UPDATE_NAME => ["Changing a goal criterion", "Changed a goal criterion", "Changing goal criteria", "Changed goal criteria"],
        goal::COMPLETE_NAME => ["Checking goal completion", "Verified goal completion", "Checking goal completion", "Verified goal completion"],
        goal::PAUSE_NAME => ["Waiting for user input", "Paused for user input", "Waiting for user input", "Paused for user input"],
        askuser::NAME => ["Asking you a question", "Asked you a question", "Asking you questions", "Asked you questions"],
        planning::ASK_NAME => ["Asking about the plan", "Asked about the plan", "Asking about the plan", "Asked about the plan"],
        planning::INIT_NAME => ["Writing the plan", "Wrote the plan", "Writing the plan", "Wrote the plan"],
        planning::EDIT_NAME => ["Updating the plan", "Updated the plan", "Updating the plan", "Updated the plan"],
        planning::READ_NAME => ["Reading the plan", "Read the plan", "Reading the plan", "Read the plan"],
        planning::END_NAME => ["Finishing the plan", "Finished the plan", "Finishing the plan", "Finished the plan"],
        tasks::CREATE_NAME => ["Creating a task", "Created a task", "Creating tasks", "Created tasks"],
        tasks::CREATE_MANY_NAME => ["Creating tasks", "Created tasks", "Creating tasks", "Created tasks"],
        tasks::VIEW_ALL_NAME => ["Viewing tasks", "Viewed tasks", "Viewing tasks", "Viewed tasks"],
        tasks::VIEW_ONE_NAME => ["Viewing a task", "Viewed a task", "Viewing tasks", "Viewed tasks"],
        tasks::EDIT_NAME => ["Editing a task", "Edited a task", "Editing tasks", "Edited tasks"],
        tasks::APPEND_NAME => ["Adding to a task", "Added to a task", "Adding to tasks", "Added to tasks"],
        tasks::COMPLETE_NAME => ["Completing a task", "Completed a task", "Completing tasks", "Completed tasks"],
        tasks::CANCEL_NAME => ["Cancelling a task", "Cancelled a task", "Cancelling tasks", "Cancelled tasks"],
        tasks::DELETE_NAME => ["Deleting a task", "Deleted a task", "Deleting tasks", "Deleted tasks"],
        media::PROJECT_NAME => ["Setting up the composition", "Set up the composition", "Setting up the composition", "Set up the composition"],
        media::LAYER_NAME => ["Editing a layer", "Edited a layer", "Editing layers", "Edited layers"],
        media::CUTOUT_NAME => ["Cutting out an image", "Cut out an image", "Cutting out images", "Cut out images"],
        media::CHECK_NAME => ["Checking the composition", "Checked the composition", "Checking the composition", "Checked the composition"],
        media::RENDER_NAME => ["Rendering the composition", "Rendered the composition", "Rendering the composition", "Rendered the composition"],
        media::PROBE_NAME => ["Looking at media", "Looked at media", "Looking at media", "Looked at media"],
        media::EDIT_NAME => ["Editing the timeline", "Edited the timeline", "Editing the timeline", "Edited the timeline"],
        media::CAPTIONS_NAME => ["Laying captions", "Laid captions", "Laying captions", "Laid captions"],
        media::CONVERT_NAME => ["Converting a file", "Converted a file", "Converting files", "Converted files"],
        mockup::BOARD_NAME => ["Designing board", "Designed board", "Designing boards", "Designed boards"],
        mockup::EDIT_NAME => ["Changing board", "Changed board", "Changing boards", "Changed boards"],
        mockup::LOOK_NAME => ["Looking at the boards", "Viewed the boards", "Looking at the boards", "Viewed the boards"],
        mockup::READ_NAME => ["Reading the canvas", "Read the canvas", "Reading the canvas", "Read the canvas"],
        mockup::CANVAS_NAME => ["Arranging the canvas", "Arranged the canvas", "Arranging the canvas", "Arranged the canvas"],
        crate::board::ADD_NAME => ["Putting cards on the board", "Put cards on the board", "Putting cards on the board", "Put cards on the board"],
        crate::board::CHANGE_NAME => ["Changing the board", "Changed the board", "Changing the board", "Changed the board"],
        crate::board::READ_NAME => ["Reading the board", "Read the board", "Reading the board", "Read the board"],
        crate::subchat::CREATE_NAME => ["Handing a task to a subchat", "Handed a task to a subchat", "Handing tasks to subchats", "Handed tasks to subchats"],
        crate::subchat::REVIEW_NAME => ["Getting a second opinion", "Got a second opinion", "Getting second opinions", "Got second opinions"],
        crate::subchat::REPLY_NAME => ["Answering the subchat", "Answered the subchat", "Answering the subchat", "Answered the subchat"],
        crate::subchat::ASK_NAME => ["Asking the main chat", "Asked the main chat", "Asking the main chat", "Asked the main chat"],
        crate::subchat::COMPLETE_NAME => ["Finishing the task", "Finished the task", "Finishing the task", "Finished the task"],
        crate::orchestra::ASSIGN_NAME => ["Giving the players their parts", "Gave the players their parts", "Giving the players their parts", "Gave the players their parts"],
        crate::orchestra::MESSAGE_NAME => ["Writing with the players", "Wrote with the players", "Writing with the players", "Wrote with the players"],
        crate::orchestra::WAIT_NAME => ["Waiting for the players", "Heard from the players", "Waiting for the players", "Heard from the players"],
        "browser_navigate" => ["Opening a page", "Opened a page", "Opening pages", "Opened pages"],
        "browser_snapshot" => ["Reading the page", "Read the page", "Reading the page", "Read the page"],
        "browser_find" => ["Finding page content", "Found page content", "Finding page content", "Found page content"],
        "browser_click" => ["Clicking the page", "Clicked the page", "Clicking the page", "Clicked the page"],
        "browser_move_mouse" => ["Moving over the page", "Moved over the page", "Moving over the page", "Moved over the page"],
        "browser_drag" => ["Dragging on the page", "Dragged on the page", "Dragging on the page", "Dragged on the page"],
        "browser_type" => ["Filling a page field", "Filled a page field", "Filling page fields", "Filled page fields"],
        "browser_select" => ["Changing a page option", "Changed a page option", "Changing page options", "Changed page options"],
        "browser_scroll" => ["Scrolling the page", "Scrolled the page", "Scrolling the page", "Scrolled the page"],
        "browser_press_key" => ["Pressing a page key", "Pressed a page key", "Pressing page keys", "Pressed page keys"],
        "browser_evaluate" => ["Running page JavaScript", "Ran page JavaScript", "Running page JavaScript", "Ran page JavaScript"],
        "browser_screenshot" => ["Taking a browser screenshot", "Took a browser screenshot", "Taking browser screenshots", "Took browser screenshots"],
        "browser_history" => ["Looking through browser history", "Looked through browser history", "Looking through browser history", "Looked through browser history"],
        "browser_tabs" => ["Managing browser tabs", "Managed browser tabs", "Managing browser tabs", "Managed browser tabs"],
        "browser_read_file" => ["Reading a workspace file", "Read a workspace file", "Reading workspace files", "Read workspace files"],
        "browser_edit_file" => ["Editing a workspace file", "Edited a workspace file", "Editing workspace files", "Edited workspace files"],
        name if crate::computer::tools::is_tool(name) => return crate::computer::words::plain(name),
        // Tools of older versions, still in the chats of them.
        "computer_use" => ["Using the computer", "Used the computer", "Using the computer", "Used the computer"],
        "computer_assist" => ["Studying the screen", "Studied the screen", "Studying the screen", "Studied the screen"],
        NAME => ["Writing the short", "Wrote the short", "Writing the short", "Wrote the short"],
        FINISH_NAME => ["Finishing the answer", "Finished the answer", "Finishing the answer", "Finished the answer"],
        _ => return None,
    })
}

/// The words of a tool of the program: while one call runs, once it returned, and both for several.
pub fn words_of(name: &str) -> Option<[&'static str; 4]> {
    tool_words(name)
}

// The text of what a call is, while it runs. The corporate header uses these, and so does the
// short block of the call.
fn doing_word(name: &str) -> &'static str {
    tool_words(name).map_or(WORKING, |words| words[0])
}

// The same text once the call returned. A search that returned is not 'Searching the web'.
fn done_word(name: &str) -> &'static str {
    tool_words(name).map_or("Worked", |words| words[1])
}

// The plural text of a run that is still going on.
fn doing_plural(name: &str) -> &'static str {
    tool_words(name).map_or("Working", |words| words[2])
}

// The same text in the plural, for several calls of one tool made one after another are in a
// block of their own whose header reports what the answer did, and not what one call did.
fn done_plural(name: &str) -> &'static str {
    tool_words(name).map_or("Worked", |words| words[3])
}

// True when a name has words of its own: a tool of the program, or one of a server of the user.
fn known(name: &str) -> bool {
    tool_words(name).is_some() || mcp::is_tool(name)
}

// A header of a call whose words depend on what it was called with: a command, an action on the
// computer, or a tool of a server of the user.
fn own_words(name: &str, args: &Value) -> Option<(String, String)> {
    if name == tools::TOOL_NAME {
        let command = args.get("command").and_then(Value::as_str).unwrap_or_default();
        return command_words::describe(command).map(|said| (said.doing, said.done));
    }
    if name == crate::background::NAME {
        return crate::background::own_words(args);
    }
    if name == crate::python::NAME {
        let what = crate::python::headline(args.get("code").and_then(Value::as_str)?);
        return (!what.is_empty()).then(|| (format!("Running Python: {what}"), format!("Ran Python: {what}")));
    }
    if crate::computer::tools::is_tool(name) {
        let doing = crate::computer::words::doing(name, args)?;
        // An objective reads the same before and after; the rest is worded by its answer.
        let done = if name == "pc_objective" { doing.clone() } else { String::from(crate::computer::words::plain(name)?[1]) };
        return Some((doing, done));
    }
    if name == crate::board::ADD_NAME {
        let many = args.get("cards").and_then(Value::as_array).map_or(0, Vec::len);
        let cards = if many == 1 { String::from("a card") } else { format!("{many} cards") };
        return (many > 0).then(|| (format!("Putting {cards} on the board"), format!("Put {cards} on the board")));
    }
    let (server, tool) = mcp::split_tool(name)?;
    let said = format!("{} on {}", tool.replace('_', " "), server.replace('_', " "));
    Some((format!("Calling {said}"), format!("Called {said}")))
}

// A word of a header and what it is about. What starts with a colon stands against the word.
fn headed(word: &str, what: &str) -> String {
    if what.is_empty() {
        String::from(word)
    } else if what.starts_with(':') {
        format!("{word}{what}")
    } else {
        format!("{word} {what}")
    }
}

// The files named by a standalone cat command, or nothing if it contains another shell command.
// Quotes and escaped spaces are read, but shell operators and expansions are rejected so a
// pipeline, command list or substituted path is never mistaken for a simple file read.
fn cat_files(command: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let mut escaped = false;
    let mut started = false;
    for ch in command.chars() {
        if ch == '\n' || ch == '\r' { return None; }
        if escaped {
            word.push(ch);
            started = true;
            escaped = false;
            continue;
        }
        match quote {
            Some('\'') => {
                if ch == '\'' { quote = None; } else { word.push(ch); }
                started = true;
            }
            Some('"') => {
                if ch == '"' { quote = None; }
                else if ch == '\\' { escaped = true; }
                else if matches!(ch, '$' | '`') { return None; }
                else { word.push(ch); }
                started = true;
            }
            Some(_) => unreachable!(),
            None => match ch {
                '\'' | '"' => { quote = Some(ch); started = true; }
                '\\' => { escaped = true; started = true; }
                ch if ch.is_whitespace() => {
                    if started { words.push(std::mem::take(&mut word)); started = false; }
                }
                '|' | '&' | ';' | '<' | '>' | '$' | '`' | '(' | ')' | '{' | '}' => return None,
                '*' | '?' | '[' | ']' => return None,
                _ => { word.push(ch); started = true; }
            },
        }
    }
    if quote.is_some() || escaped { return None; }
    if started { words.push(word); }
    let executable = words.first()?.rsplit(['/', '\\']).next()?;
    if executable != "cat" { return None; }

    let mut files = Vec::new();
    let mut options = true;
    for arg in words.into_iter().skip(1) {
        if options && arg == "--" { options = false; continue; }
        if options && arg.starts_with('-') {
            if arg == "-" { return None; }
            continue;
        }
        let name = arg.rsplit(['/', '\\']).next().filter(|part| !part.is_empty())?;
        files.push(String::from(name));
    }
    (!files.is_empty()).then_some(files)
}

fn reading_head(files: &[String], done: bool) -> String {
    format!("{} {}", if done { "Read" } else { "Reading" }, files.join(", "))
}

// Once the model has answered after a tool result, the contents have been processed and a
// reading card can move from its live wording to its completed wording.
pub fn finish_reads(blocks: &mut [WorkBlock]) -> bool {
    let mut changed = false;
    for block in blocks {
        if block.reading {
            if let Some(files) = cat_files(&block.command) {
                let done = reading_head(&files, true);
                if block.head != done {
                    block.head = done;
                    changed = true;
                }
            }
        }
        changed |= finish_reads(&mut block.sub);
    }
    changed
}

// The header of the one block for a call that is going on. A command carries the command, so
// far as it has been written, for a user who watches a long command wants to see which one it
// is.
pub fn head_of(name: &str, args: &Value) -> String {
    if !known(name) {
        let tool = name.replace('_', " ");
        return if tool.is_empty() {
            String::from(WORKING)
        } else {
            tool
        };
    }
    if name == tools::TOOL_NAME {
        if let Some(files) = cat_files(&command_of(name, args)) {
            return reading_head(&files, false);
        }
    }
    if let Some((doing, _)) = own_words(name, args) {
        return one_line(doing);
    }
    headed(doing_word(name), &short_of(name, args))
}

// The summary of a call: what it works on, in a few words. Nothing returns for a call that
// works on nothing.
fn short_of(name: &str, args: &Value) -> String {
    let text = |key: &str| -> String {
        args.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string()
    };
    match name {
        tools::TOOL_NAME => one_line(command_words::headline(&text("command"))),
        editfile::EDIT_NAME | editfile::CREATE_NAME => text("path"),
        search::NAME => one_line(text("query")),
        viewimage::NAME | viewimage::ONE_NAME | cropimage::NAME | viewpage::NAME | viewvideo::NAME | display::NAME => text("path"),
        crate::virtualscreen::NAME => after_colon(one_line(crate::virtualscreen::words(&args.to_string()))),
        crate::board::ADD_NAME | crate::board::CHANGE_NAME | crate::board::READ_NAME => one_line(crate::board::headline(name, args)),
        mockup::BOARD_NAME | mockup::EDIT_NAME => one_line(mockup::partial_words(name, &args.to_string())),
        rag::NAME | "browser_find" => after_colon(one_line(text("query"))),
        crate::toolload::NAME => after_colon(one_line(crate::toolload::partial_words(&args.to_string()))),
        tasks::CREATE_NAME => after_colon(one_line(text("name"))),
        tasks::CREATE_MANY_NAME => after_colon(one_line(tasks::partial_words(name, &args.to_string()))),
        name if crate::orchestra::is_tool(name) => after_colon(one_line(crate::orchestra::partial_words(name, &args.to_string()))),
        crate::subchat::CREATE_NAME => after_colon(one_line(text("task_details"))),
        crate::subchat::REPLY_NAME => after_colon(one_line(text("answer"))),
        crate::subchat::ASK_NAME => after_colon(one_line(text("question"))),
        crate::subchat::COMPLETE_NAME => after_colon(one_line(text("message"))),
        "browser_navigate" => after_colon(one_line(text("url"))),
        "browser_read_file" | "browser_edit_file" => after_colon(text("path")),
        _ => String::new(),
    }
}

fn after_colon(what: String) -> String {
    if what.is_empty() {
        what
    } else {
        format!(": {what}")
    }
}

// The first line of a command, for a command the model writes over several lines is not shown
// whole.
fn one_line(text: String) -> String {
    let line = text.lines().find(|one| !one.trim().is_empty()).unwrap_or_default();
    let line = line.trim();
    const ROOM: usize = 90;
    if line.chars().count() <= ROOM {
        return String::from(line);
    }
    let cut: String = line.chars().take(ROOM).collect();
    format!("{}…", cut.trim_end())
}

// The block of a call, as it is now in the summary of the work.
pub fn block_for(name: &str, id: &str, args: &Value) -> WorkBlock {
    let command = command_of(name, args);
    let read_files = (name == tools::TOOL_NAME)
        .then(|| cat_files(&command))
        .flatten();
    let said = own_words(name, args).filter(|_| read_files.is_none());
    let head = if let Some((doing, _)) = &said {
        one_line(doing.clone())
    } else if known(name) {
        if let Some(files) = &read_files {
            reading_head(files, false)
        } else {
            headed(doing_word(name), &short_of(name, args))
        }
    } else {
        name.replace('_', " ")
    };
    WorkBlock {
        head,
        done_head: said.map(|(_, done)| one_line(done)).unwrap_or_default(),
        lines: Vec::new(),
        tool: String::from(name),
        id: String::from(id),
        call_id: String::new(),
        done: false,
        failed: false,
        adds: 0,
        cuts: 0,
        command,
        file: file_of(name, args),
        image_count: image_count(name, args),
        output: String::new(),
        sub: Vec::new(),
        line: false,
        group: false,
        reading: read_files.is_some(),
    }
}

// The live part of a call, before its arguments are complete. The name and the useful part of
// the arguments are already read from the stream, so the card can show what the model is doing
// while it writes the call. `call_id` keeps this block attached to the same work once it runs.
pub fn streaming_block(
    name: &str,
    id: &str,
    call_id: &str,
    command: &str,
    target: &str,
) -> WorkBlock {
    let read_files = (name == tools::TOOL_NAME)
        .then(|| cat_files(command))
        .flatten();
    // What the call is about, as far as the stream has told it. Only some tools name it in
    // their header.
    let what = match name {
        tools::TOOL_NAME => command,
        editfile::EDIT_NAME | editfile::CREATE_NAME | search::NAME | display::NAME
        | suggest::NAME | steps::NAME | crate::chat_title::NAME | download::NAME | viewimage::NAME
        | viewimage::ONE_NAME | cropimage::NAME | viewpage::NAME | viewvideo::NAME | askuser::NAME
        | crate::virtualscreen::NAME | mockup::BOARD_NAME | mockup::EDIT_NAME => target,
        _ => "",
    }
    .trim();
    let args = if name == tools::TOOL_NAME {
        serde_json::json!({ "command": command })
    } else {
        Value::Null
    };
    let said = own_words(name, &args).filter(|_| read_files.is_none());
    let head = if (crate::agentic::is_browser(name) || crate::computer::tools::is_tool(name)) && !command.trim().is_empty() {
        // The words of a tool of the browser or the computer are made as the call is read.
        one_line(String::from(command.trim()))
    } else if let Some((doing, _)) = &said {
        one_line(doing.clone())
    } else if known(name) {
        if let Some(files) = &read_files {
            reading_head(files, false)
        } else if what.is_empty() {
            String::from(doing_word(name))
        } else {
            let what = if name == tools::TOOL_NAME { command_words::headline(what) } else { String::from(what) };
            headed(doing_word(name), &one_line(what))
        }
    } else {
        let doing = name.replace('_', " ");
        headed(&doing, &one_line(String::from(command.trim())))
    };
    WorkBlock {
        head,
        done_head: if name == tools::TOOL_NAME {
            said.map(|(_, done)| one_line(done)).unwrap_or_default()
        } else {
            String::new()
        },
        tool: String::from(name),
        id: String::from(id),
        call_id: String::from(call_id),
        command: if name == tools::TOOL_NAME {
            String::from(command)
        } else {
            String::new()
        },
        file: if matches!(
            name,
            editfile::EDIT_NAME
                | editfile::CREATE_NAME
                | viewimage::NAME
                | viewimage::ONE_NAME
                | cropimage::NAME
                | viewpage::NAME
                | viewvideo::NAME
                | display::NAME
                | download::NAME
        ) {
            cut(target, ROOM_FILE)
        } else {
            String::new()
        },
        image_count: 0,
        reading: read_files.is_some(),
        ..Default::default()
    }
}

// The command of a call, whole. The header of the block carries only the first line of it, for
// the header is read in a glance; the block carries all of it, for a command that failed is
// read from the beginning.
fn command_of(name: &str, args: &Value) -> String {
    if name != tools::TOOL_NAME {
        return String::new();
    }
    let text = args
        .get("command")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim();
    String::from(text)
}

// The item a call worked on: the file it edited, the image it checked, or the files it
// proposed. Two of a type are named on one line. A tool that takes one name and a tool that
// takes a list are read the same way here.
fn file_of(name: &str, args: &Value) -> String {
    match name {
        editfile::EDIT_NAME
        | editfile::CREATE_NAME
        | viewimage::NAME
        | viewimage::ONE_NAME
        | cropimage::NAME
        | viewpage::NAME
        | viewvideo::NAME
        | display::NAME
        | download::NAME => {
            let mut held: Vec<String> = Vec::new();
            for key in ["path", "paths"] {
                let Some(one) = args.get(key) else { continue };
                let mut add = |word: &str| {
                    let word = word.trim();
                    if !word.is_empty() && !held.iter().any(|was| was == word) {
                        held.push(String::from(word));
                    }
                };
                match one {
                    Value::String(text) => add(text),
                    Value::Array(list) => {
                        for part in list.iter().filter_map(Value::as_str) {
                            add(part);
                        }
                    }
                    _ => {}
                }
            }
            cut(&held.join(", "), ROOM_FILE)
        }
        _ => String::new(),
    }
}

fn image_count(name: &str, args: &Value) -> usize {
    if cropimage::is_crop(name) {
        return cropimage::count_of(&args.to_string()).max(1);
    }
    if !viewimage::is_look(name) {
        return 0;
    }
    viewimage::count_of(&args.to_string())
}

// Text cut to the space a part of the block has, with a marker that more text came after it.
fn cut(text: &str, room: usize) -> String {
    let count = text.chars().count();
    if count <= room {
        return String::from(text);
    }
    let kept: String = text.chars().take(room).collect();
    format!("{}\u{2026}", kept.trim_end())
}

// The command and the result of a call are shown whole: a result too big for the model was cut
// before it came here, and the user reads what the model reads.
const ROOM_FILE: usize = 200;

// A call returned: the header of its block is reported as an event, the marker of an error is
// with it, what a call that changed a file did to it is with it, and the text that returned is
// inside it. The block of the call itself is hidden while the mode remains, so this text is the
// only account of the run the user can read.
pub fn came_back(block: &mut WorkBlock, output: &str, ok: bool, adds: i64, cuts: i64) {
    settle(block);
    block.failed = !ok;
    if adds > 0 || cuts > 0 {
        block.adds = adds;
        block.cuts = cuts;
    }
    let text = output.trim();
    if !text.is_empty() {
        block.output = String::from(text);
    }
}

// Put the text of a call that returned into the header of its block: a search that returned
// searched, and a command that returned ran.
pub fn settle(block: &mut WorkBlock) {
    if block.done || block.tool.is_empty() {
        return;
    }
    block.done = true;
    if block.reading && cat_files(&block.command).is_some() {
        return;
    }
    if cropimage::is_crop(&block.tool) {
        let word = if block.image_count > 1 { "Cropped images" } else { "Cropped image" };
        block.head = block.head.replacen(doing_word(&block.tool), word, 1);
        return;
    }
    if viewimage::is_look(&block.tool) {
        let word = if block.image_count > 1 {
            "Viewed images"
        } else {
            "Viewed image"
        };
        block.head = block.head.replacen(doing_word(&block.tool), word, 1);
        return;
    }
    if !block.done_head.is_empty() {
        block.head.clone_from(&block.done_head);
        return;
    }
    if known(&block.tool) {
        let was = doing_word(&block.tool);
        block.head = block.head.replace(was, done_word(&block.tool));
    }
}

// A real tool call becomes its own work block. Assistant progress messages are stored on their
// assistant messages and rendered as separate sub-blocks by the page.
pub fn begin(blocks: &mut Vec<WorkBlock>, name: &str, id: &str, args: &Value) {
    blocks.push(block_for(name, id, args));
}

// The block of one call, searched for in all of the summary: a call is at the top, or inside
// the heading it was created under.
pub fn find_mut<'a>(blocks: &'a mut [WorkBlock], id: &str) -> Option<&'a mut WorkBlock> {
    for one in blocks.iter_mut() {
        if one.id == id {
            return Some(one);
        }
        if let Some(deeper) = find_mut(&mut one.sub, id) {
            return Some(deeper);
        }
    }
    None
}

// The header of the one block of an answer that came to its end. A block that was at "Thinking"
// does not end at "Done": when the answer did nothing but think, the thinking is all of what it
// did, and is reported with the time it took.
pub fn head_of_answer(blocks: &[WorkBlock], thought_ms: u64) -> String {
    let said = head_after(blocks);
    if said == DONE && thought_ms > 0 {
        return thought_head(thought_ms);
    }
    said
}

// The header of the one block when an answer is over: what the answer did, in the text of items
// that has happened. A search that returned is reported as a search that was created, and a
// command that returned as a command that ran. Repeated calls are counted across the answer.
pub fn head_after(blocks: &[WorkBlock]) -> String {
    let mut actions = Vec::new();
    gather_actions(blocks, &mut actions);
    let words: Vec<String> = actions.iter().map(action_summary).collect();
    if words.is_empty() {
        return String::from(DONE);
    }
    words.join(", ")
}

// A completed answer is summarized across all of its calls, in the order each tool first ran.
// Failed calls stay attached to their tool so an early error cannot make a later successful
// answer sound as if it failed overall.
#[derive(Default)]
struct ActionCounts {
    tool: String,
    succeeded: usize,
    failed: usize,
    images: usize,
}

fn gather_actions(blocks: &[WorkBlock], actions: &mut Vec<ActionCounts>) {
    for one in blocks {
        if !one.id.is_empty()
            && !one.tool.is_empty()
            && one.tool != NAME
            && one.tool != FINISH_NAME
        {
            let index = actions
                .iter()
                .position(|action| action.tool == one.tool)
                .unwrap_or_else(|| {
                    actions.push(ActionCounts {
                        tool: one.tool.clone(),
                        ..ActionCounts::default()
                    });
                    actions.len() - 1
                });
            if one.failed {
                actions[index].failed += 1;
            } else if one.done {
                actions[index].succeeded += 1;
                actions[index].images += one.image_count;
            }
        }
        gather_actions(&one.sub, actions);
    }
}

fn file_count_word(verb: &str, count: usize) -> String {
    format!(
        "{} {} {}",
        verb,
        count,
        if count == 1 { "file" } else { "files" }
    )
}

fn action_summary(action: &ActionCounts) -> String {
    let total = action.succeeded + action.failed;
    let summary = if action.tool == editfile::CREATE_NAME {
        let mut parts = Vec::new();
        if action.succeeded > 0 {
            parts.push(file_count_word("Created", action.succeeded));
        }
        if action.failed > 0 {
            parts.push(format!(
                "{} file {} failed",
                action.failed,
                if action.failed == 1 { "creation" } else { "creations" }
            ));
        }
        return parts.join(", ");
    } else if action.tool == editfile::EDIT_NAME {
        let mut parts = Vec::new();
        if action.succeeded > 0 {
            parts.push(file_count_word("Edited", action.succeeded));
        }
        if action.failed > 0 {
            parts.push(format!(
                "{} file {} failed",
                action.failed,
                if action.failed == 1 { "edit" } else { "edits" }
            ));
        }
        return parts.join(", ");
    } else if action.tool == tools::TOOL_NAME {
        if total == 1 {
            String::from("Ran a command")
        } else {
            format!("Ran {} commands", total)
        }
    } else if mcp::is_tool(&action.tool) {
        own_words(&action.tool, &Value::Null).map_or_else(String::new, |(_, done)| done)
    } else if cropimage::is_crop(&action.tool) {
        if action.images.max(action.succeeded) > 1 {
            String::from("Cropped images")
        } else {
            String::from("Cropped image")
        }
    } else if viewimage::is_look(&action.tool) {
        match action.images.max(action.succeeded) {
            0 | 1 => String::from("Viewed image"),
            many => format!("Viewed {many} images"),
        }
    } else if known(&action.tool) {
        if action.succeeded > 1 {
            format!("{} ({} calls)", done_plural(&action.tool), action.succeeded)
        } else {
            String::from(done_word(&action.tool))
        }
    } else {
        action.tool.replace('_', " ")
    };

    if action.failed == 0 {
        summary
    } else {
        format!("{} ({} failed)", summary, action.failed)
    }
}

// The blocks as the user is given them. Calls of one tool made one after another, with nothing
// of another type between, remain together in one block of their own: ten files made one after
// another read as "Created files (10)" with the ten under it, and not as ten blocks of the
// summary. The calls are in the same order, each with its own header, its file and what
// returned. Headings and lines of the summary are not calls, so a run of calls broken by one of
// them is two runs and two blocks.
pub fn grouped(blocks: &[WorkBlock]) -> Vec<WorkBlock> {
    let mut out: Vec<WorkBlock> = Vec::new();
    let mut at = 0;
    while at < blocks.len() {
        let one = &blocks[at];
        // What is inside a heading, or under a line of one, is put together the same way.
        if one.tool == NAME {
            let mut held = one.clone();
            held.sub = grouped(&one.sub);
            out.push(held);
            at += 1;
            continue;
        }
        if !run_of(one) {
            out.push(one.clone());
            at += 1;
            continue;
        }
        let mut run: Vec<WorkBlock> = vec![one.clone()];
        let mut next = at + 1;
        while next < blocks.len() && run_of(&blocks[next]) && blocks[next].tool == one.tool {
            run.push(blocks[next].clone());
            next += 1;
        }
        if run.len() == 1 {
            out.push(one.clone());
        } else {
            out.push(group_of(&run));
        }
        at = next;
    }
    out
}

// True for the block of a call that may be in a run of its type: a call of one tool, and not a
// heading or a line of the summary, and not a block that already means a run.
fn run_of(one: &WorkBlock) -> bool {
    !one.tool.is_empty()
        && one.tool != NAME
        && one.tool != FINISH_NAME
        && !one.line
        && !one.group
}

// The one block that means a run of calls of one tool. Its header is reported in the plural,
// with the number of calls in it, and it is done only when every call of the run returned. An
// error in any of them is an error in the run.
fn group_of(run: &[WorkBlock]) -> WorkBlock {
    let mut done = true;
    let mut failed = false;
    for one in run.iter() {
        if !one.done {
            done = false;
        }
        if one.failed {
            failed = true;
        }
    }
    let word = if done {
        done_plural(&run[0].tool)
    } else {
        doing_plural(&run[0].tool)
    };
    WorkBlock {
        head: format!("{} ({})", word, run.len()),
        tool: run[0].tool.clone(),
        done,
        failed,
        group: true,
        sub: run.to_vec(),
        ..Default::default()
    }
}

// The text the model gets when the corporate display is on. Its progress and final messages
// appear in the chat as it works.
pub fn system_prompt() -> String {
    String::from(
        "Corporate display is on. Your progress and final answer appear as ordinary chat messages. Thinking and tool calls appear in activity cards; private reasoning and tool syntax are hidden.\n\
         For multi-step work, start with one concise sentence describing your next action. Before each tool call, briefly say what it will do; after it returns, report the useful result before continuing. Keep each non-final message to one short line, avoid empty or repeated updates, and never reveal private reasoning.\n\
         When finished, give one accurate final answer with the result and any important limitation.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_call_that_came_back_is_said_in_the_words_of_a_thing_done() {
        let mut block = block_for(search::NAME, "c1", &json!({"query": "attention methods"}));
        assert_eq!(block.head, "Searching the web attention methods");
        settle(&mut block);
        assert_eq!(block.head, "Searched the web attention methods");
        assert!(block.done);
        assert!(!block.failed);
        assert_eq!(head_after(std::slice::from_ref(&block)), "Searched the web");
    }

    #[test]
    fn a_tool_a_server_added_is_called_by_its_own_name() {
        let block = block_for("notion_search", "c2", &json!({}));
        assert_eq!(block.head, "notion search");
        assert_eq!(head_of("notion_search", &json!({})), "notion search");
    }

    // Several calls of one tool made one after another, with nothing of another type between,
    // are in one block whose header is reported in the plural. A call of another tool between
    // them makes two runs and two blocks, and one call of a type is no run at all.
    #[test]
    fn calls_of_one_tool_one_after_another_stand_in_one_block() {
        let mut blocks = Vec::new();
        for at in 0..3 {
            let id = format!("c{at}");
            let path = format!("f{at}.ts");
            begin(&mut blocks, editfile::CREATE_NAME, &id, &json!({"path": path}));
            let found = find_mut(&mut blocks, &id).expect("the file the model made");
            came_back(found, &format!("Created '{path}'."), true, 10, 0);
        }
        begin(&mut blocks, tools::TOOL_NAME, "run", &json!({"command": "ls"}));
        let found = find_mut(&mut blocks, "run").expect("the run");
        settle(found);
        begin(&mut blocks, editfile::CREATE_NAME, "last", &json!({"path": "z.ts"}));
        let made = grouped(&blocks);
        assert_eq!(made.len(), 3, "the run of three, the run between, and the one after");
        assert!(made[0].group);
        assert_eq!(made[0].head, "Created files (3)");
        assert_eq!(made[0].sub.len(), 3);
        assert_eq!(made[0].sub[0].head, "Created a file f0.ts");
        assert_eq!(made[0].sub[0].file, "f0.ts", "a call keeps its own file");
        assert!(made[0].done, "every call of the run returned");
        assert!(!made[1].group, "one run of a kind is no run of its kind");
        assert_eq!(made[1].head, "Listed files");
        assert!(!made[2].group, "one call of a kind is no run");
        // The answer header summarizes all file calls, including the one after another tool.
        assert_eq!(head_after(&made), "Created 3 files, Ran a command");
    }

    #[test]
    fn the_final_heading_counts_created_and_edited_files() {
        let mut blocks = Vec::new();
        for (name, id, path, output) in [
            (
                editfile::CREATE_NAME,
                "c1",
                "new-a.md",
                "Created 'new-a.md'.",
            ),
            (editfile::EDIT_NAME, "e1", "old-a.md", "Edited 'old-a.md'."),
            (
                editfile::CREATE_NAME,
                "c2",
                "new-b.md",
                "Created 'new-b.md'.",
            ),
        ] {
            begin(&mut blocks, name, id, &json!({"path": path}));
            let call = find_mut(&mut blocks, id).expect("the file operation");
            came_back(call, output, true, 1, 0);
        }
        assert_eq!(
            head_after(&grouped(&blocks)),
            "Created 2 files, Edited 1 file"
        );
    }

    #[test]
    fn a_failure_remains_in_the_final_heading_after_later_success() {
        let mut first = block_for(search::NAME, "s1", &json!({"query": "first"}));
        came_back(&mut first, "network error", false, 0, 0);
        let mut second = block_for(tools::TOOL_NAME, "t1", &json!({"command": "pwd"}));
        came_back(&mut second, "/workspace", true, 0, 0);
        assert_eq!(
            head_after(&[first, second]),
            "Searched the web (1 failed), Ran a command"
        );
    }

    #[test]
    fn failed_file_operations_are_not_counted_as_changed_files() {
        let mut blocks = Vec::new();
        begin(
            &mut blocks,
            editfile::CREATE_NAME,
            "c1",
            &json!({"path": "already-there.md"}),
        );
        let call = find_mut(&mut blocks, "c1").expect("the file operation");
        came_back(call, "That file already exists.", false, 0, 0);
        assert_eq!(head_after(&grouped(&blocks)), "1 file creation failed");
    }

    // A group is done only when every call of it returned, so a run that is still going on is
    // reported in the plural of the text that is going on.
    #[test]
    fn a_run_that_is_still_going_on_is_said_in_the_words_of_a_thing_doing() {
        let mut blocks = Vec::new();
        begin(&mut blocks, editfile::EDIT_NAME, "e1", &json!({"path": "a.ts"}));
        let found = find_mut(&mut blocks, "e1").expect("the first edit");
        came_back(found, "Edited 'a.ts'.", true, 3, 1);
        begin(&mut blocks, editfile::EDIT_NAME, "e2", &json!({"path": "b.ts"}));
        let made = grouped(&blocks);
        assert_eq!(made.len(), 1);
        assert!(made[0].group);
        assert_eq!(made[0].head, "Editing files (2)");
        assert!(!made[0].done, "one call of the run is still going on");
    }

    // The header of an answer that thought and did nothing else reports how long the thinking
    // took, and not that the answer is done. The short the model wrote is no work of a call, so
    // an answer that wrote only the short still reports what it thought.
    #[test]
    fn an_answer_of_thinking_only_says_how_long_it_thought() {
        assert_eq!(thought_head(0), "Thought for 1 second");
        assert_eq!(thought_head(1400), "Thought for 1 second");
        assert_eq!(thought_head(12_400), "Thought for 12 seconds");
        let blocks = Vec::new();
        assert_eq!(head_of_answer(&blocks, 0), DONE);
        assert_eq!(head_of_answer(&blocks, 4200), "Thought for 4 seconds");
    }

    // The tool that closes the block of the answer is no work of a call: it is named nowhere in
    // the header, and it is in no run.
    #[test]
    fn the_tool_that_closes_the_block_names_no_work() {
        let mut blocks = Vec::new();
        begin(&mut blocks, tools::TOOL_NAME, "c1", &json!({"command": "ls"}));
        let found = find_mut(&mut blocks, "c1").expect("the run");
        settle(found);
        blocks.push(WorkBlock {
            head: String::from("the end of the work"),
            tool: String::from(FINISH_NAME),
            done: true,
            ..Default::default()
        });
        assert_eq!(head_after(&blocks), "Ran a command");
        let made = grouped(&blocks);
        assert_eq!(made.len(), 2, "the closing marker is no call of a run");
    }
}

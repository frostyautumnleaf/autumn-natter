//! What a window is made of, the same for every system: Linux (AT-SPI), Windows (UI Automation) and
//! macOS (the accessibility API) are read into this.

use super::geometry::Rect;

/// What a thing is. The systems have some 130 roles; a model needs to know what it can do with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Role {
    Window,
    Dialog,
    Alert,
    /// A part with a name of its own that other things lie in.
    Panel,
    Toolbar,
    StatusBar,
    /// A page of a browser or the text of an editor.
    Document,
    Heading,
    Text,
    Link,
    Button,
    /// A button that stays pressed.
    Toggle,
    Checkbox,
    Radio,
    Switch,
    TextBox,
    Password,
    Number,
    Choice,
    Slider,
    Progress,
    MenuBar,
    Menu,
    MenuItem,
    TabList,
    Tab,
    List,
    Item,
    Tree,
    TreeItem,
    Table,
    Row,
    Cell,
    Header,
    Image,
    /// An area the program draws by itself: what is in it is only in the picture.
    Canvas,
    Video,
    Tooltip,
    Notice,
    /// Text that was read from the picture, not told by the program.
    Seen,
    /// Nothing worth telling: a layer, a filler, a scroll bar.
    #[default]
    Plain,
}

impl Role {
    /// The word the model reads.
    pub fn word(self) -> &'static str {
        match self {
            Role::Window => "window",
            Role::Dialog => "dialog",
            Role::Alert => "alert",
            Role::Panel => "group",
            Role::Toolbar => "toolbar",
            Role::StatusBar => "status bar",
            Role::Document => "document",
            Role::Heading => "heading",
            Role::Text => "text",
            Role::Link => "link",
            Role::Button => "button",
            Role::Toggle => "toggle",
            Role::Checkbox => "checkbox",
            Role::Radio => "radio",
            Role::Switch => "switch",
            Role::TextBox => "text box",
            Role::Password => "password box",
            Role::Number => "number box",
            Role::Choice => "choice",
            Role::Slider => "slider",
            Role::Progress => "progress",
            Role::MenuBar => "menu bar",
            Role::Menu => "menu",
            Role::MenuItem => "menu item",
            Role::TabList => "tabs",
            Role::Tab => "tab",
            Role::List => "list",
            Role::Item => "item",
            Role::Tree => "tree",
            Role::TreeItem => "tree item",
            Role::Table => "table",
            Role::Row => "row",
            Role::Cell => "cell",
            Role::Header => "column",
            Role::Image => "image",
            Role::Canvas => "drawn area",
            Role::Video => "video",
            Role::Tooltip => "tooltip",
            Role::Notice => "notice",
            Role::Seen => "seen",
            Role::Plain => "part",
        }
    }

    /// Other things lie in it; it is told as a heading over them, not as a thing of its own.
    pub fn holds(self) -> bool {
        matches!(
            self,
            Role::Window
                | Role::Dialog
                | Role::Alert
                | Role::Panel
                | Role::Toolbar
                | Role::StatusBar
                | Role::Document
                | Role::MenuBar
                | Role::TabList
                | Role::List
                | Role::Tree
                | Role::Table
                | Role::Notice
                | Role::Plain
        )
    }

    /// Something can be done with it.
    pub fn works(self) -> bool {
        matches!(
            self,
            Role::Link
                | Role::Button
                | Role::Toggle
                | Role::Checkbox
                | Role::Radio
                | Role::Switch
                | Role::TextBox
                | Role::Password
                | Role::Number
                | Role::Choice
                | Role::Slider
                | Role::Menu
                | Role::MenuItem
                | Role::Tab
                | Role::Item
                | Role::TreeItem
                | Role::Cell
                | Role::Header
        )
    }

    /// Text can be typed into it.
    pub fn takes_text(self) -> bool {
        matches!(self, Role::TextBox | Role::Password | Role::Number)
    }

    /// What it shows is a picture.
    pub fn drawn(self) -> bool {
        matches!(self, Role::Image | Role::Canvas | Role::Video)
    }
}

/// Three-way: a thing that cannot be ticked has none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tick {
    On,
    Off,
    Partly,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct States {
    /// It has the keyboard.
    pub focused: bool,
    pub focusable: bool,
    pub selected: bool,
    pub tick: Option<Tick>,
    /// Some(true): it is unfolded; Some(false): it can be.
    pub open: Option<bool>,
    pub disabled: bool,
    pub read_only: bool,
    pub busy: bool,
    pub required: bool,
    pub wrong: bool,
    /// The button that Enter presses.
    pub default: bool,
    pub many_lines: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Element {
    /// Stays the same as long as the thing exists: what the system calls it.
    pub key: String,
    /// The thing it lies in, an index into the same list; None: the window itself.
    pub parent: Option<usize>,
    pub role: Role,
    pub name: String,
    /// What a text box holds, what a choice shows, how far a slider is.
    pub value: Option<String>,
    /// An explanation, a placeholder.
    pub hint: String,
    /// Keys that do the same.
    pub keys: String,
    pub level: u8,
    pub states: States,
    /// Where it is on the desktop; empty when the system does not say.
    pub at: Rect,
    /// The top of something that folds out over the rest: a menu, the list of a choice.
    pub popup: bool,
    /// Lies in the window but is scrolled out of view, or in a part that is folded.
    pub hidden: bool,
    /// So much of what lies in it is scrolled out of sight.
    pub away: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Kind {
    #[default]
    Normal,
    Dialog,
    /// A taskbar, a dock, a menu bar of the desktop.
    Panel,
    /// A menu or a list that folds out, with a window of its own.
    Popup,
    /// A message of the desktop that goes away again.
    Notice,
    /// The desktop behind all windows.
    Back,
}

/// A window as the desktop describes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Window {
    pub key: String,
    /// The name of the program people know.
    pub app: String,
    pub app_id: String,
    pub title: String,
    pub pid: u32,
    /// With its title bar.
    pub frame: Rect,
    /// Without it: where the program draws.
    pub inside: Rect,
    /// With the shadow the program draws around it itself, where the desktop tells: Chromium counts
    /// its places from that corner.
    pub shadowed: Rect,
    pub kind: Kind,
    pub front: bool,
    pub minimized: bool,
    /// The desktop does not say where it is (GNOME): its frame starts at 0,0 until it is found in
    /// the picture by its words.
    pub lost: bool,
}

/// What a window told about itself.
#[derive(Clone, Debug, Default)]
pub struct Told {
    pub elements: Vec<Element>,
    /// How many things below, above or beside the visible part there are.
    pub beyond: usize,
    /// The places can be some pixels off and want to be compared with the picture (GTK 4).
    pub skewed: bool,
    /// Why there is nothing: the program does not answer or does not say what it shows.
    pub silent: Option<Silent>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Silent {
    /// It has no list of its elements: only the picture is left.
    Mute,
    /// It would have one, but had to be started with the list switched on (Chromium programs).
    NeedsRestart,
    /// It is busy.
    NoAnswer,
}

/// Only those of the list that are to stay, each still in the one it lay in.
pub fn kept(elements: Vec<Element>, keep: &[bool]) -> Vec<Element> {
    let mut place = vec![None; elements.len()];
    let mut out: Vec<Element> = Vec::new();
    for (at, mut element) in elements.into_iter().enumerate() {
        if keep[at] {
            element.parent = element.parent.and_then(|p| place[p]);
            place[at] = Some(out.len());
            out.push(element);
        }
    }
    out
}

/// Whether there is anything to read: marks for things inside a text are not.
pub fn says(text: &str) -> bool {
    text.chars().any(|c| !c.is_whitespace() && !c.is_control() && c != '\u{fffc}' && c != '\u{200b}' && c != '\u{feff}')
}

/// Text that fits a line: no line breaks, no runs of blanks, not longer than `most`.
pub fn one_line(text: &str, most: usize) -> String {
    let mut out = String::new();
    let mut blank = false;
    let mut count = 0;
    for c in text.chars() {
        // Marks for icons of a font and for things inside a text are nothing to read.
        if c == '\u{fffc}' || ('\u{e000}'..='\u{f8ff}').contains(&c) || c == '\u{200b}' || c == '\u{feff}' {
            continue;
        }
        if c.is_whitespace() || c.is_control() {
            blank = !out.is_empty();
            continue;
        }
        if blank {
            out.push(' ');
            count += 1;
            blank = false;
        }
        if count >= most {
            out.push('…');
            break;
        }
        out.push(c);
        count += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_made_to_fit_a_line() {
        assert_eq!(one_line("  a\n\n b\t\tc ", 50), "a b c");
        assert_eq!(one_line("\u{e8b8} Settings\u{fffc}", 50), "Settings");
        assert_eq!(one_line("abcdef", 3), "abc…");
        assert_eq!(one_line("abc", 3), "abc");
    }
}

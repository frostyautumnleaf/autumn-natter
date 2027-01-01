//! Skills: long instructions for a kind of work, which the user switches on for a chat.
//!
//! A chat sends its first system message unchanged for its whole life, so that the server does not read
//! it again. A skill that is on when the chat begins is part of that message. One that is switched on or
//! off later is told in a message of the system in front of the next message of the user, as a tool is
//! (see `crate::toolnotes`). When the chat is summarised, the head is read again in any case: it then
//! holds the skills that are on at that moment, and nothing of the others.
//!
//! Two skills come with the program. Those of the user are files of Markdown in the folder `skills` of
//! the data, with their name and description at the top, in the form other programs write a SKILL.md.

use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// The command of the chat composer.
pub const COMMAND_WORD: &str = "/skills";
pub const COMMAND_WORDS: &str = "Choose the skills of this chat. A skill is a long instruction for a kind of work. Those chosen before the first message become part of the system prompt. A change in a chat that has begun goes to the model with your next message, and into the system prompt when the chat is summarised.";

const MOST_NAME: usize = 60;
const MOST_ABOUT: usize = 400;
const MOST_WORDS: usize = 400_000;

/// What the id of a skill of the user begins with, so that it is never that of one of the program.
const OWN: &str = "own-";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Skill {
    pub id: String,
    pub name: String,
    /// What it is for, for the user who chooses.
    pub about: String,
    pub words: String,
    pub builtin: bool,
}

impl Skill {
    fn mark(&self) -> u64 {
        let mut made = std::collections::hash_map::DefaultHasher::new();
        self.words.hash(&mut made);
        made.finish()
    }

    /// Roughly how many tokens it takes.
    pub fn tokens(&self) -> usize {
        self.words.chars().count().div_ceil(4)
    }

    fn given(&self) -> Given {
        Given { id: self.id.clone(), name: self.name.clone(), mark: self.mark(), words: String::new() }
    }
}

/// A skill as the model of a chat was given it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Given {
    pub id: String,
    pub name: String,
    /// Tells one text of a skill from another.
    pub mark: u64,
    /// Its text, where it is part of the first system message. That message is made anew for every
    /// request, and must not change when the user writes the skill over.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub words: String,
}

/// What one message of the system said about the skills.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct News {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on: Vec<Given>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub off: Vec<String>,
}

// ---------------------------------------------------------------- what there is

fn builtin() -> [Skill; 2] {
    let one = |id: &str, name: &str, about: &str, words: &str| Skill {
        id: id.into(),
        name: name.into(),
        about: about.into(),
        words: words.trim().into(),
        builtin: true,
    };
    [
        one(
            "blender",
            "Blender asset creation",
            "Make 3D assets, characters, clothes, animations, sets, pictures and films with Blender's Python: modelling, UVs, materials, baking, rigs, checks and export to engines.",
            include_str!("skills/blender.md"),
        ),
        one(
            "godot",
            "Godot game development",
            "Build, run, test and debug games and programs in Godot 4: scenes, GDScript, physics, cameras, UI, sound, shaders, opponents, balance, networking, speed and export.",
            include_str!("skills/godot.md"),
        ),
    ]
}

fn dir() -> PathBuf {
    crate::config::paths().data.join("skills")
}

/// Those of the folder as they were read last, for the state of the page asks for them all the time.
static HELD: Mutex<Option<(PathBuf, Vec<Arc<Skill>>)>> = Mutex::new(None);

/// Every skill there is: those of the program first, then those of the user by name.
pub fn all() -> Vec<Arc<Skill>> {
    let dir = dir();
    let mut held = HELD.lock().unwrap_or_else(|broken| broken.into_inner());
    match &*held {
        Some((of, list)) if *of == dir => list.clone(),
        _ => {
            let list = read_all(&dir);
            *held = Some((dir, list.clone()));
            list
        }
    }
}

/// Read the folder again the next time, for a file may have been changed in an editor.
pub fn look_again() {
    *HELD.lock().unwrap_or_else(|broken| broken.into_inner()) = None;
}

fn read_all(dir: &Path) -> Vec<Arc<Skill>> {
    let mut own: Vec<Skill> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|one| {
            let path = one.path();
            let stem = path.file_stem()?.to_str()?.to_string();
            if path.extension()? != "md" || stem.starts_with('.') {
                return None;
            }
            let (name, about, words) = parts_of(&std::fs::read_to_string(&path).ok()?);
            if words.is_empty() {
                return None;
            }
            let name = if name.is_empty() { stem.clone() } else { name };
            Some(Skill { id: format!("{OWN}{stem}"), name, about, words, builtin: false })
        })
        .collect();
    own.sort_by_key(|one| (one.name.to_lowercase(), one.id.clone()));
    builtin().into_iter().chain(own).map(Arc::new).collect()
}

/// The skills of some ids, in the order of the list, so that the order they were chosen in does not
/// change the words of the head. An id of a skill that is gone is passed over.
pub fn chosen(ids: &[String]) -> Vec<Arc<Skill>> {
    if ids.is_empty() {
        return Vec::new();
    }
    all().into_iter().filter(|one| ids.contains(&one.id)).collect()
}

/// For the state of the page: every skill without its text.
pub fn listed() -> Vec<Value> {
    all().iter().map(|one| json!({ "id": one.id, "name": one.name, "about": one.about, "tokens": one.tokens(), "builtin": one.builtin })).collect()
}

/// The name, the description and the text of a file. The first two stand between two lines of `---`.
fn parts_of(file: &str) -> (String, String, String) {
    let file = file.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let head = file.trim_start().strip_prefix("---\n").and_then(|rest| {
        let end = rest.find("\n---").filter(|at| rest[at + 4..].lines().next().is_none_or(|line| line.trim().is_empty()))?;
        Some((rest[..end].to_string(), rest[end + 4..].trim().to_string()))
    });
    let Some((head, words)) = head else { return (String::new(), String::new(), file.trim().to_string()) };
    let field = |key: &str| {
        let mut lines = head.lines();
        let first = lines.find_map(|line| line.strip_prefix(key)?.strip_prefix(':'))?.trim().to_string();
        // A value may go on over lines that are set in.
        let more: Vec<&str> = lines.take_while(|line| line.starts_with([' ', '\t'])).map(str::trim).collect();
        let first = if matches!(first.as_str(), ">" | "|" | ">-" | "|-") { String::new() } else { first };
        let whole = std::iter::once(first.as_str()).chain(more).filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
        Some(match whole.as_bytes().first() {
            Some(b'"') => serde_json::from_str(&whole).unwrap_or_else(|_| whole.trim_matches('"').to_string()),
            Some(b'\'') => whole.trim_matches('\'').replace("''", "'"),
            _ => whole,
        })
    };
    (cut(&field("name").unwrap_or_default(), MOST_NAME), cut(&field("description").unwrap_or_default(), MOST_ABOUT), words)
}

fn cut(text: &str, most: usize) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(most).collect()
}

// ---------------------------------------------------------------- those of the user

/// Keep a skill of the user: a new one, or another text for one there is. Gives back its id.
pub fn save(id: &str, name: &str, about: &str, words: &str) -> Result<String, String> {
    look_again();
    // The text of a whole SKILL.md brings its name and description along.
    let (own_name, own_about, words) = parts_of(words);
    let pick = |given: &str, own: String, most: usize| if given.trim().is_empty() { own } else { cut(given, most) };
    let (name, about) = (pick(name, own_name, MOST_NAME), pick(about, own_about, MOST_ABOUT));
    if name.is_empty() {
        return Err("Give the skill a name".into());
    }
    if words.is_empty() {
        return Err("The skill has no instructions yet".into());
    }
    if words.chars().count() > MOST_WORDS {
        return Err(format!("The instructions are longer than {MOST_WORDS} characters"));
    }
    let held = all();
    if held.iter().any(|one| one.id != id && one.name.to_lowercase() == name.to_lowercase()) {
        return Err(format!("There is a skill named {name} already"));
    }
    let stem = if id.is_empty() {
        let plain = crate::mcp::slug_of(&name);
        let plain: String = if plain.is_empty() { "skill".into() } else { plain.chars().take(40).collect() };
        (1..)
            .map(|n| if n == 1 { plain.clone() } else { format!("{plain}_{n}") })
            .find(|stem| !dir().join(format!("{stem}.md")).exists())
            .unwrap_or(plain)
    } else {
        own_stem(&held, id)?
    };
    let file = format!("---\nname: {}\ndescription: {}\n---\n\n{words}\n", json!(name), json!(about));
    let (dir, path) = (dir(), dir().join(format!("{stem}.md")));
    let part = dir.join(format!(".{stem}.part"));
    let kept = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&part, file)).and_then(|()| std::fs::rename(&part, &path));
    look_again();
    kept.map_err(|why| format!("The skill could not be saved: {why}"))?;
    Ok(format!("{OWN}{stem}"))
}

pub fn remove(id: &str) -> Result<(), String> {
    look_again();
    let stem = own_stem(&all(), id)?;
    let gone = std::fs::remove_file(dir().join(format!("{stem}.md")));
    look_again();
    gone.map_err(|why| format!("The skill could not be removed: {why}"))
}

/// The name of the file of a skill of the user. Only one that is in the list has any, so an id cannot
/// name a file elsewhere.
fn own_stem(held: &[Arc<Skill>], id: &str) -> Result<String, String> {
    let one = held.iter().find(|one| one.id == id).ok_or("That skill is not there any more")?;
    if one.builtin {
        return Err("A skill of the program itself cannot be changed. Make a copy of it".into());
    }
    Ok(one.id[OWN.len()..].to_string())
}

// ---------------------------------------------------------------- what the model is told

/// The skills of a chat as its first system message holds them.
pub fn base(now: &[Arc<Skill>]) -> Vec<Given> {
    now.iter().map(|one| Given { words: with_files(one), ..one.given() }).collect()
}

/// The files a skill brings along: blocks of code under a line that begins with `**lib/name.gd**`, or whose
/// first line is a comment with the name, as in `# name.py: what it does`.
fn files_of(words: &str) -> BTreeMap<String, String> {
    let named = |text: &str| {
        let text = text.trim().trim_start_matches("res://");
        let path = Path::new(text);
        let plain = !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || "._-/".contains(c));
        let inside = path.components().all(|part| matches!(part, std::path::Component::Normal(name) if !name.to_string_lossy().starts_with('.')));
        // A name has an ending that begins with a letter: "3.5" is none.
        let ending = path.extension().and_then(|end| end.to_str()).is_some_and(|end| end.starts_with(|c: char| c.is_ascii_alphabetic()));
        (plain && inside && ending).then(|| text.to_string())
    };
    let mut found = BTreeMap::new();
    let mut before = "";
    let mut lines = words.lines();
    while let Some(line) = lines.next() {
        if !line.starts_with("```") {
            if !line.trim().is_empty() {
                before = line;
            }
            continue;
        }
        let block: Vec<&str> = lines.by_ref().take_while(|line| line.trim_end() != "```").collect();
        let above = before.strip_prefix("**").and_then(|rest| named(rest.split_once("**")?.0));
        let first = || {
            let line = block.first()?;
            let note = line.strip_prefix("# ").or_else(|| line.strip_prefix("// "))?;
            named(note.split_once(": ").map_or(note, |(name, _)| name))
        };
        if let Some(name) = above.or_else(first) {
            found.entry(name).or_insert_with(|| block.join("\n") + "\n");
        }
        before = "";
    }
    found
}

/// Where the files of the skills lie ready. The sandbox shows this folder too, to read only.
pub fn files_dir() -> PathBuf {
    let dir = crate::config::paths().data.join("skill_files");
    std::path::absolute(&dir).unwrap_or(dir)
}

/// The text of a skill, and where its files lie ready. Typing them again would cost a model more time than
/// the work itself. Without a folder the text alone does.
fn with_files(skill: &Skill) -> String {
    let files = files_of(&skill.words);
    if files.is_empty() {
        return skill.words.clone();
    }
    let dir = files_dir().join(&skill.id);
    if let Err(why) = lay_out(&dir, &files, skill.mark()) {
        eprintln!("The files of the skill {} could not be written: {why}", skill.name);
        return skill.words.clone();
    }
    format!(
        "THE FILES OF THIS SKILL LIE READY in the folder {}: {}. Copy those you need into the project with one command of the terminal, keep their folders, and change the copies, never the originals. To change a few lines of a copy, edit those lines and leave the rest. Do NOT type a file again: their text stands below so that you know what they can do.\n\n{}",
        dir.display(),
        files.keys().cloned().collect::<Vec<_>>().join(", "),
        skill.words
    )
}

fn lay_out(dir: &Path, files: &BTreeMap<String, String>, mark: u64) -> std::io::Result<()> {
    let (seal, mark) = (dir.join(".mark"), mark.to_string());
    if std::fs::read_to_string(&seal).is_ok_and(|held| held == mark) && files.keys().all(|name| dir.join(name).is_file()) {
        return Ok(());
    }
    if dir.exists() {
        std::fs::remove_dir_all(dir)?;
    }
    for (name, text) in files {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap_or(dir))?;
        std::fs::write(path, text)?;
    }
    std::fs::write(seal, mark)
}

fn block(name: &str, words: &str) -> String {
    format!("<skill name=\"{}\">\n{words}\n</skill>", name.replace('"', "'"))
}

fn names(list: impl IntoIterator<Item = String>) -> String {
    list.into_iter().map(|one| format!("\"{one}\"")).collect::<Vec<_>>().join(", ")
}

/// The part of the first system message. Nothing when no skill is on.
pub fn head(given: &[Given]) -> String {
    if given.is_empty() {
        return String::new();
    }
    let blocks: Vec<String> = given.iter().map(|one| block(&one.name, &one.words)).collect();
    format!(
        "ACTIVE SKILLS. The user has switched on for this chat: {}. A skill is a set of instructions for one kind of work. Follow it whenever what the user asks belongs to that work, and leave it aside for anything else. What the user says goes before it. A later message of the system may switch a skill off or another one on.\n\n{}",
        names(given.iter().map(|one| one.name.clone())),
        blocks.join("\n\n")
    )
}

/// What the model has to be told when the skills are not those it was last told of. A text that stands
/// in the conversation already is not sent a second time.
pub fn news(base: &[Given], earlier: &[&News], now: &[Arc<Skill>]) -> Option<(News, String)> {
    let mut active: BTreeMap<&str, &Given> = base.iter().map(|one| (one.id.as_str(), one)).collect();
    let mut seen = active.clone();
    for one in earlier {
        for id in &one.off {
            active.remove(id.as_str());
        }
        for given in &one.on {
            active.insert(&given.id, given);
            seen.insert(&given.id, given);
        }
    }
    let off: Vec<&Given> = active.values().filter(|one| !now.iter().any(|skill| skill.id == one.id)).copied().collect();
    let (mut new, mut other, mut again) = (Vec::new(), Vec::new(), Vec::new());
    for skill in now {
        // Another version of the program may have another text for its own skills. The one the chat has
        // is as good, and the new one comes with the next summary.
        let same = |given: &&Given| skill.builtin || given.mark == skill.mark();
        match (active.get(skill.id.as_str()), seen.get(skill.id.as_str())) {
            (Some(given), _) if same(given) => {}
            (None, Some(given)) if same(given) => again.push(skill),
            (None, None) => new.push(skill),
            _ => other.push(skill),
        }
    }
    if off.is_empty() && new.is_empty() && other.is_empty() && again.is_empty() {
        return None;
    }
    let called = |list: &[&Arc<Skill>]| names(list.iter().map(|one| one.name.clone()));
    let blocks = |list: &[&Arc<Skill>]| list.iter().map(|one| block(&one.name, &with_files(one))).collect::<Vec<_>>().join("\n\n");
    let mut parts = Vec::new();
    if !new.is_empty() {
        parts.push(format!(
            "IMPORTANT - SKILLS SWITCHED ON. The user has switched on: {}. A skill is a set of instructions for one kind of work. From now on, follow it whenever what the user asks belongs to that work, and leave it aside for anything else. What the user says goes before it.\n\n{}",
            called(&new),
            blocks(&new)
        ));
    }
    if !other.is_empty() {
        parts.push(format!(
            "IMPORTANT - SKILLS CHANGED. The user has written these skills anew, and they are on: {}. What follows takes the place of every earlier text of them.\n\n{}",
            called(&other),
            blocks(&other)
        ));
    }
    if !again.is_empty() {
        parts.push(format!(
            "IMPORTANT - SKILLS SWITCHED ON AGAIN. The user has switched on again: {}. Their instructions stand earlier in this conversation and apply from now on, whatever was said about them in between.",
            called(&again)
        ));
    }
    if !off.is_empty() {
        parts.push(format!(
            "IMPORTANT - SKILLS SWITCHED OFF. The user has switched off: {}. You MUST NOT follow their instructions any further, although they still stand earlier in this conversation.",
            names(off.iter().map(|one| one.name.clone()))
        ));
    }
    let on = new.iter().chain(&other).chain(&again).map(|one| one.given()).collect();
    Some((News { on, off: off.iter().map(|one| one.id.clone()).collect() }, parts.join("\n\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skill(id: &str, words: &str) -> Arc<Skill> {
        Arc::new(Skill { id: id.into(), name: id.to_uppercase(), words: words.into(), ..Default::default() })
    }

    #[test]
    fn a_change_is_told_once_and_a_text_is_never_sent_twice() {
        let (a, b) = (skill("a", "how to a"), skill("b", "how to b"));
        let first = base(&[a.clone()]);
        assert!(head(&first).contains("how to a") && head(&[]).is_empty());
        assert_eq!(news(&first, &[], &[a.clone()]), None);

        let (swap, words) = news(&first, &[], &[b.clone()]).unwrap();
        assert!(words.contains("how to b") && !words.contains("how to a") && words.contains("SWITCHED OFF") && words.contains("\"A\""));
        assert_eq!((swap.off.as_slice(), swap.on.len()), (["a".to_string()].as_slice(), 1));
        assert!(swap.on[0].words.is_empty(), "the text is in the words of the message");
        assert_eq!(news(&first, &[&swap], &[b.clone()]), None);

        let (both, words) = news(&first, &[&swap], &[a.clone(), b.clone()]).unwrap();
        assert!(words.contains("ON AGAIN") && !words.contains("how to a") && !words.contains("OFF"), "{words}");
        assert_eq!(news(&first, &[&swap, &both], &[a.clone(), b.clone()]), None);

        // A skill of the user that was written over is given anew, and one of the program is not.
        let (_, words) = news(&first, &[], &[skill("a", "another way")]).unwrap();
        assert!(words.contains("CHANGED") && words.contains("another way"));
        let newer = Arc::new(Skill { builtin: true, ..(*skill("a", "another way")).clone() });
        assert_eq!(news(&first, &[], &[newer]), None);
    }

    #[test]
    fn a_file_is_read_with_and_without_its_head() {
        let read = |text: &str| parts_of(text);
        let parts = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
        assert_eq!(read("---\nname: pdf\ndescription: Read a PDF.\nlicense: x\n---\n\n# How\n---\nmore"), parts("pdf", "Read a PDF.", "# How\n---\nmore"));
        assert_eq!(read("---\r\nname: \"A: \\\"b\\\"\"\r\ndescription: >\r\n  two\r\n  lines\r\n---\r\nx"), parts("A: \"b\"", "two lines", "x"));
        assert_eq!(read("# Only words\n"), parts("", "", "# Only words"));
        assert_eq!(read("---\nno end"), parts("", "", "---\nno end"));
    }

    #[test]
    fn a_skill_of_the_user_is_kept_changed_and_removed() {
        let _guard = crate::config::test_turn();
        // The folder is that of every test that writes: it can be set only once.
        crate::config::set_data_dir(PathBuf::from("uidata/engine-tests"));
        let clean = || { let _ = std::fs::remove_dir_all(dir()); look_again(); };
        clean();
        assert_eq!(all().len(), 2);
        assert!(save("", "", "", "words").is_err() && save("", "Name", "", " ").is_err());
        let id = save("", "My \"own\": tests", "For tests", "Do it well").unwrap();
        let twin = save("", "My own tests!", "", "---\nname: x\n---\nOther").unwrap();
        assert_ne!(id, twin);
        assert!(save("", "MY OWN TESTS!", "", "x").is_err(), "a name is there once");
        let find = |id: &str| all().into_iter().find(|one| one.id == id);
        let one = find(&id).unwrap();
        assert_eq!((one.name.as_str(), one.about.as_str(), one.words.as_str(), one.builtin), ("My \"own\": tests", "For tests", "Do it well", false));
        assert_eq!(find(&twin).unwrap().words, "Other");
        assert_eq!(save(&id, "Renamed", "", "Do it better").unwrap(), id);
        assert_eq!((find(&id).unwrap().name.as_str(), find(&id).unwrap().words.as_str()), ("Renamed", "Do it better"));
        for bad in ["blender", "own-../../x", "nothing"] {
            assert!(save(bad, "Name", "", "x").is_err() && remove(bad).is_err(), "{bad}");
        }
        assert_eq!(chosen(&[twin.clone(), "blender".into(), "gone".into()]).iter().map(|one| one.id.clone()).collect::<Vec<_>>(), ["blender".to_string(), twin.clone()]);
        remove(&id).unwrap();
        assert!(find(&id).is_none() && find(&twin).is_some());
        clean();
    }

    #[test]
    fn the_files_of_a_skill_are_found_and_laid_out() {
        let text = "Words\n\n**lib/a.gd** does it.\n```gdscript\nvar a := 1\n```\n\n```python\n# kit.py: tools\nx = 1\n\ny = 2\n```\n```python\n# no file, a note: x\nz\n```\n**../up.py**\n```\nbad\n```\n```text\n# /etc/x.cfg\n```\n**3.5**\n```\n1\n```";
        let files = files_of(text);
        assert_eq!(files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect::<Vec<_>>(), [("kit.py", "# kit.py: tools\nx = 1\n\ny = 2\n"), ("lib/a.gd", "var a := 1\n")]);

        let _guard = crate::config::test_turn();
        crate::config::set_data_dir(PathBuf::from("uidata/engine-tests"));
        let one = skill("files-test", text);
        let words = base(&[one.clone()])[0].words.clone();
        let dir = std::path::absolute(crate::config::paths().data.join("skill_files/files-test")).unwrap();
        assert!(words.contains(&dir.display().to_string()) && words.contains("kit.py, lib/a.gd") && words.ends_with(text));
        assert_eq!(std::fs::read_to_string(dir.join("lib/a.gd")).unwrap(), "var a := 1\n");
        #[cfg(target_os = "linux")]
        if crate::tools::jail_check().is_ok() {
            let here = std::env::temp_dir().join("natter-skill-files-test");
            let made = crate::tools::run(&format!("cp '{}/kit.py' . && cat kit.py; touch '{0}/new'", dir.display()), &here, true, Default::default(), std::time::Duration::from_secs(20));
            assert!(made.output.contains("y = 2") && made.output.contains("Read-only"), "{}", made.output);
            std::fs::remove_dir_all(here).unwrap();
        }
        // Another text takes the place of all files, and one that was deleted comes back.
        std::fs::remove_file(dir.join("kit.py")).unwrap();
        assert!(news(&[], &[], &[one]).unwrap().1.contains("LIE READY") && dir.join("kit.py").is_file());
        base(&[skill("files-test", "```python\n# new.py\n```")]);
        assert!(dir.join("new.py").is_file() && !dir.join("kit.py").exists());
        assert_eq!(base(&[skill("files-test", "only words")])[0].words, "only words");
        std::fs::remove_dir_all(dir).unwrap();

        for one in builtin() {
            let files = files_of(&one.words);
            for name in if one.id == "blender" { ["assetkit.py", "play.py", "palette.py"] } else { ["tools/shot.gd", "lib/health.gd", "autoload/net.gd"] } {
                assert!(files.contains_key(name), "{} has no {name}: {:?}", one.name, files.keys());
            }
        }
    }

    // The two of the program: up to about sixty-four thousand tokens each, and whole.
    #[test]
    fn the_skills_of_the_program_are_as_long_as_they_should_be() {
        for one in builtin() {
            let long = one.words.chars().count();
            assert!((150_000..=262_000).contains(&long), "{} has {long} characters", one.name);
            assert_eq!(one.words.matches("\n```").count() % 2, 0, "{} leaves a block of code open", one.name);
            assert!(!one.words.contains("</skill>") && one.about.chars().count() <= MOST_ABOUT);
        }
    }
}

use crate::util::Real;
use super::*;

struct Room {
    chat: String,
    real: PathBuf,
}

impl Drop for Room {
    fn drop(&mut self) {
        forget(&self.chat);
        let _ = fs::remove_dir_all(self.real.parent().unwrap());
    }
}

impl Room {
    fn new(name: &str) -> Room {
        let real = std::env::current_dir().unwrap().join("uidata/safe-copy").join(name).join("shop");
        let _ = fs::remove_dir_all(real.parent().unwrap());
        fs::create_dir_all(real.join("src")).unwrap();
        let real = real.real().unwrap();
        let room = Room { chat: format!("copytest{name}"), real };
        forget(&room.chat);
        room.write("src/main.py", &(1..=20).map(|n| format!("line {n}\n")).collect::<String>());
        room.write("src/old.py", "to go\n");
        room.write("notes.txt", "mine\n");
        room
    }
    fn write(&self, name: &str, text: &str) {
        let place = self.real.join(name);
        fs::create_dir_all(place.parent().unwrap()).unwrap();
        fs::write(place, text).unwrap();
    }
    fn there(&self, name: &str) -> String {
        fs::read_to_string(self.real.join(name)).unwrap_or_else(|_| String::from("(none)"))
    }
    fn copy(&self) -> PathBuf {
        place(&self.chat, &self.real)
    }
    fn change(&self, name: &str, text: &str) {
        let place = self.copy().join(name);
        fs::create_dir_all(place.parent().unwrap()).unwrap();
        fs::write(place, text).unwrap();
    }
    fn here(&self, name: &str) -> String {
        fs::read_to_string(self.copy().join(name)).unwrap_or_else(|_| String::from("(none)"))
    }
    fn listed(&self) -> Vec<String> {
        let made = pending(&self.chat);
        assert_eq!(made.problem, "");
        made.files.iter().map(|one| format!("{:?} {} +{} -{} {:?}{}", one.what, one.path, one.add, one.cut, one.meets, if one.ignored { " ignored" } else { "" })).collect()
    }
    fn take(&self, names: &[&str]) -> Done {
        let wanted = names.iter().map(|name| Wanted { path: (*name).into(), ..Wanted::default() }).collect();
        take_over(&self.chat, Some(wanted), false).unwrap()
    }
}

fn with_line(text: &str, n: usize, new: &str) -> String {
    text.lines().enumerate().map(|(at, line)| format!("{}\n", if at + 1 == n { new } else { line })).collect()
}

#[test]
fn the_project_stays_as_it_is_until_a_file_is_taken_over() {
    let _guard = config::test_turn();
    let room = Room::new("take");
    ensure(&room.chat, &room.real).unwrap();
    assert!(room.listed().is_empty());
    let main = room.here("src/main.py");
    room.change("src/main.py", &with_line(&with_line(&main, 2, "two"), 18, "eighteen"));
    room.change("src/new/page.py", "new\n");
    fs::remove_file(room.copy().join("src/old.py")).unwrap();
    assert_eq!(room.listed(), ["Edited src/main.py +2 -2 No", "New src/new/page.py +1 -0 No", "Deleted src/old.py +0 -1 No"]);
    assert_eq!((room.there("src/main.py"), room.there("src/old.py")), (main.clone(), "to go\n".into()), "nothing reached the project");

    // One of the two changes of a file, by its number, and then the rest.
    let shown = lines(&room.chat, "src/main.py");
    assert_eq!(shown["blocks"], 2);
    let mark = shown["mark"].as_str().unwrap().to_string();
    let part = |blocks: Vec<usize>, mark: &str| vec![Wanted { path: "src/main.py".into(), blocks: Some(blocks), mark: mark.into() }];
    assert!(take_over(&room.chat, Some(part(vec![2], "older")), false).unwrap_err().contains("since you looked"));
    take_over(&room.chat, Some(part(vec![2], &mark)), false).unwrap();
    assert_eq!(room.there("src/main.py"), with_line(&main, 18, "eighteen"));
    assert_eq!(room.listed()[0], "Edited src/main.py +1 -1 No", "the other change still waits");
    assert!(take_over(&room.chat, Some(part(vec![1], &mark)), false).is_err(), "and has another number now");

    let made = take_over(&room.chat, None, false).unwrap();
    assert_eq!(made.done, ["src/main.py", "src/new/page.py", "src/old.py"]);
    assert_eq!(room.there("src/main.py"), room.here("src/main.py"));
    assert_eq!((room.there("src/new/page.py").as_str(), room.there("src/old.py").as_str()), ("new\n", "(none)"));
    assert!(room.listed().is_empty() && pending(&room.chat).newer.is_empty());

    // Taken back, the changes wait in the copy again.
    step_back(&room.chat, &made.step, false).unwrap();
    assert_eq!(room.there("src/main.py"), with_line(&main, 18, "eighteen"));
    assert_eq!((room.there("src/new/page.py").as_str(), room.there("src/old.py").as_str()), ("(none)", "to go\n"));
    assert!(!room.real.join("src/new").exists());
    assert_eq!(room.listed(), ["Edited src/main.py +1 -1 No", "New src/new/page.py +1 -0 No", "Deleted src/old.py +0 -1 No"]);
    close(&room.chat).unwrap();
    assert!(!room.copy().exists() && room.there("src/old.py") == "to go\n");
}

#[test]
fn more_files_than_the_list_can_show_are_all_taken_over() {
    let _guard = config::test_turn();
    let room = Room::new("many");
    ensure(&room.chat, &room.real).unwrap();
    for n in 0..MOST_LISTED + 7 {
        room.change(&format!("made/{n}.txt"), "new\n");
    }
    let shown = pending(&room.chat);
    assert_eq!((shown.files.len(), shown.more, shown.add), (MOST_LISTED, 7, MOST_LISTED + 7), "the sum is that of all files");
    assert_eq!(changed(&room.chat).len(), MOST_LISTED + 7);
    let made = take_over(&room.chat, None, false).unwrap();
    assert_eq!(made.done.len(), MOST_LISTED + 7);
    assert_eq!(fs::read_dir(room.real.join("made")).unwrap().count(), MOST_LISTED + 7);
    assert!(room.listed().is_empty());
    let back = step_back(&room.chat, &made.step, false).unwrap();
    assert_eq!((back.done.len(), back.failed.len()), (MOST_LISTED + 7, 0));
    assert_eq!(fs::read_dir(room.real.join("made")).map_or(0, |left| left.count()), 0);
    assert!(!room.real.join("made").exists(), "the folder went with its last file");
    assert_eq!(pending(&room.chat).more, 7);
}

#[test]
fn what_the_user_changed_meanwhile_is_never_written_over() {
    let _guard = config::test_turn();
    let room = Room::new("meet");
    ensure(&room.chat, &room.real).unwrap();
    let main = room.here("src/main.py");
    room.change("src/main.py", &with_line(&main, 2, "model"));
    room.write("src/main.py", &with_line(&main, 15, "user"));
    room.change("notes.txt", "model\n");
    room.write("notes.txt", "user\n");
    room.write("more.txt", "from the user\n");
    assert_eq!(room.listed(), ["Edited notes.txt +1 -1 Clash", "Edited src/main.py +1 -1 Apart"]);
    assert_eq!(pending(&room.chat).newer, ["more.txt", "notes.txt", "src/main.py"]);

    // All or nothing: a clash in one file leaves the others alone too.
    let made = take_over(&room.chat, None, false).unwrap();
    assert_eq!((made.clash.as_slice(), made.done.len()), (["notes.txt".to_string()].as_slice(), 0));
    assert_eq!(room.there("src/main.py"), with_line(&main, 15, "user"));
    let made = room.take(&["src/main.py"]);
    assert_eq!(made.merged, ["src/main.py"]);
    let both = with_line(&with_line(&main, 2, "model"), 15, "user");
    assert_eq!(room.there("src/main.py"), both);

    // The user's side comes into the copy, where it can.
    let made = refresh(&room.chat).unwrap();
    assert_eq!((made.done, made.clash), (vec!["more.txt".to_string(), "src/main.py".into()], vec!["notes.txt".into()]));
    assert_eq!((room.here("src/main.py"), room.here("more.txt").as_str()), (both, "from the user\n"));
    assert_eq!(room.listed(), ["Edited notes.txt +1 -1 Clash"]);

    // Only when the user says so is their version replaced, and that can be taken back.
    let wanted = vec![Wanted { path: "notes.txt".into(), ..Wanted::default() }];
    let made = take_over(&room.chat, Some(wanted), true).unwrap();
    assert_eq!(room.there("notes.txt"), "model\n");
    close(&room.chat).unwrap();
    step_back(&room.chat, &made.step, false).unwrap();
    assert_eq!(room.there("notes.txt"), "user\n", "also after the copy is closed");
}

#[test]
fn a_change_that_is_not_wanted_is_let_go_and_can_come_back() {
    let _guard = config::test_turn();
    let room = Room::new("drop");
    ensure(&room.chat, &room.real).unwrap();
    room.change("notes.txt", "model\n");
    room.change("junk.txt", "junk\n");
    let made = drop_changes(&room.chat, &["notes.txt".into(), "junk.txt".into()]).unwrap();
    assert_eq!((room.here("notes.txt").as_str(), room.here("junk.txt").as_str()), ("mine\n", "(none)"));
    assert!(room.listed().is_empty());
    step_back(&room.chat, &made.step, false).unwrap();
    assert_eq!(room.listed(), ["New junk.txt +1 -0 No", "Edited notes.txt +1 -1 No"]);
    assert!(drop_changes(&room.chat, &["../../x".into()]).is_err());
}

#[test]
fn a_path_in_the_project_is_one_in_the_copy_and_back() {
    let _guard = config::test_turn();
    let room = Room::new("paths");
    ensure(&room.chat, &room.real).unwrap();
    let copy = room.copy();
    assert_eq!(shown(&copy.join("src/main.py")), room.real.join("src/main.py"));
    assert_eq!(inward(&copy, &room.real.join("src/main.py")), copy.join("src/main.py"));
    assert_eq!(inward(&copy, &room.real), copy);
    assert_eq!(inward(&copy, Path::new("/etc/hosts")), Path::new("/etc/hosts"));
    assert_eq!(inward(&room.real, &room.real.join("a")), room.real.join("a"), "a chat without a copy");
    let (real, copy_words) = (room.real.display().to_string(), copy.display().to_string());
    assert_eq!(words_out(&copy, &format!("{copy_words}/a and {copy_words}-two")), format!("{real}/a and {copy_words}-two"));
    assert_eq!(words_in(&copy, &format!("cat {real}/a")), format!("cat {copy_words}/a"));
    // The file tools and the commands meet the copy at the path of the project, sandbox or not.
    let place = crate::editfile::place_kept(&copy, &format!("{real}/notes.txt"), true).unwrap();
    assert_eq!(place, copy.real().unwrap().join("notes.txt"));
    if cfg!(target_os = "linux") && crate::tools::jail_check().is_ok() {
        for sandbox in [true, false] {
            let made = crate::tools::run(&format!("pwd; echo {sandbox} > {real}/notes.txt; cat {real}/notes.txt"), &copy, sandbox, crate::tools::Access::default(), Duration::from_secs(20));
            assert_eq!(made.output.trim(), format!("{real}\n{sandbox}"), "sandbox {sandbox}");
            assert_eq!((room.there("notes.txt"), room.here("notes.txt")), ("mine\n".into(), format!("{sandbox}\n")));
        }
    }
}

#[test]
fn a_repository_with_worktrees_and_built_folders_is_copied_right() {
    let _guard = config::test_turn();
    let git = |place: &Path, args: &[&str]| {
        let made = workspace::git_command(place).args(["-c", "user.name=t", "-c", "user.email=t@example.com"]).args(args).output().unwrap();
        assert!(made.status.success(), "{args:?} {}", String::from_utf8_lossy(&made.stderr));
        String::from_utf8_lossy(&made.stdout).trim().to_string()
    };
    let room = Room::new("git");
    room.write(".gitignore", "dist\n.env\ntarget\n");
    git(&room.real, &["init", "-q", "-b", "main"]);
    git(&room.real, &["add", "."]);
    git(&room.real, &["commit", "-qm", "one"]);
    let tree = room.real.parent().unwrap().join("tree");
    git(&room.real, &["worktree", "add", "-q", "-b", "side", tree.to_str().unwrap()]);
    let tree = tree.real().unwrap();
    fs::write(tree.join(".env"), "SECRET=1\n").unwrap();
    fs::create_dir_all(tree.join("target/debug")).unwrap();
    fs::write(tree.join("target/CACHEDIR.TAG"), "Signature: 8a477f597d28d172789f06886806bc55").unwrap();
    fs::write(tree.join("target/debug/app"), "built").unwrap();

    let chat = "copytestworktree";
    forget(chat);
    ensure(chat, &tree).unwrap();
    let copy = place(chat, &tree);
    assert_eq!(fs::read_to_string(copy.join("target/debug/app")).unwrap(), "built", "a small build comes along");
    fs::write(copy.join("notes.txt"), "model\n").unwrap();
    fs::write(copy.join(".env"), "SECRET=2\n").unwrap();
    fs::create_dir_all(copy.join("dist")).unwrap();
    fs::write(copy.join("dist/out.js"), "made").unwrap();
    git(&copy, &["commit", "-qam", "in the copy"]);
    assert_eq!((git(&copy, &["log", "--format=%s", "-1"]), git(&copy, &["branch", "--show-current"])), ("in the copy".into(), "side".into()));
    assert_eq!(git(&tree, &["log", "--format=%s", "-1"]), "one", "the real repository has no new commit");
    assert_eq!(git(&tree, &["status", "--porcelain"]), "", "and nothing changed there");
    let held = pending(chat);
    let names: Vec<(&str, bool)> = held.files.iter().map(|one| (one.path.as_str(), one.ignored)).collect();
    assert_eq!(names, [("notes.txt", false), (".env", true), ("dist/out.js", true)]);
    let made = take_over(chat, None, false).unwrap();
    assert_eq!(made.done, ["notes.txt"], "what git ignores is only taken when it is named");
    assert_eq!(fs::read_to_string(tree.join(".env")).unwrap(), "SECRET=1\n");
    forget(chat);
    assert!(!copy.exists());
}

#[test]
fn a_program_is_started_as_its_project_says() {
    let _guard = config::test_turn();
    let room = Room::new("guess");
    assert_eq!(program::guessed(&room.real), "");
    room.write("main.py", "");
    assert_eq!(program::guessed(&room.real), "python3 main.py");
    room.write("index.html", "");
    assert_eq!(program::guessed(&room.real), "index.html");
    room.write("package.json", r#"{"scripts":{"start":"x","dev":"vite"}}"#);
    room.write("pnpm-lock.yaml", "");
    assert_eq!(program::guessed(&room.real), "pnpm run dev");
}

// The page of the project as it was and as it is in the copy, from a server both start on the same port.
#[cfg(target_os = "linux")]
#[test]
fn both_programs_run_side_by_side() {
    if crate::viewpage::program(&["python3"]).is_none() || crate::tools::jail_check().is_err() {
        return;
    }
    let _guard = config::test_turn();
    let room = Room::new("program");
    room.write("index.html", "<title>Shop</title><body style='background:#fff'><h1>Old</h1>");
    room.write("say.py", "import os\nprint('one')\nprint(os.getcwd())\nopen('trace.txt','w').write('x')\n");
    ensure(&room.chat, &room.real).unwrap();
    room.change("index.html", "<title>Shop</title><body style='background:#fff'><h1>New</h1>");
    room.change("say.py", "import os\nprint('two')\nprint(os.getcwd())\nopen('trace.txt','w').write('x')\n");
    let run = |command: &str| {
        program::start(&room.chat, command, true, crate::tools::Access::default(), || {}).unwrap();
        let until = Instant::now() + Duration::from_secs(60);
        while program::is_running(&room.chat) {
            assert!(Instant::now() < until, "{}", program::about(&room.chat));
            std::thread::sleep(Duration::from_millis(50));
        }
        program::about(&room.chat)
    };
    let made = run("python3 say.py");
    let real = room.real.display();
    assert_eq!(made["before"]["output"], format!("one\n{real}\n"), "{made}");
    assert_eq!(made["after"]["output"], format!("two\n{real}\n"));
    assert_eq!((made["compared"]["cut"].clone(), made["compared"]["add"].clone()), (json!([1]), json!([1])));
    assert!(!room.real.join("trace.txt").exists(), "the older one does not run in the project itself");
    if crate::viewpage::program(&["firefox", "firefox-esr"]).is_some() {
        let made = run("python3 -m http.server 8123");
        for side in ["before", "after"] {
            assert_eq!((made[side]["title"].as_str(), made[side]["shots"].as_u64()), (Some("Shop"), Some(1)), "{made}");
            assert!(program::picture(&room.chat, side, 0).unwrap().starts_with("data:image/png"));
        }
        assert!(made["compared"]["share"].as_f64().is_some_and(|share| share > 0.0 && share < 0.2), "{made}");
    }
    // A program with a window: each on an invisible desktop of its own.
    if crate::viewpage::program(&["zenity"]).is_some() && crate::viewpage::program(&["sway"]).is_some() {
        room.write("ask.sh", "zenity --info --title Shop --text Closed\n");
        room.change("ask.sh", "zenity --info --title Shop --text 'Open until six'\n");
        let made = run("sh ask.sh");
        for side in ["before", "after"] {
            assert_eq!((made[side]["kind"].as_str(), made[side]["shots"].as_u64()), (Some("window"), Some(1)), "{made}");
        }
        assert!(made["compared"]["share"].as_f64().is_some_and(|share| share > 0.0 && share < 0.2), "{made}");
    }
}

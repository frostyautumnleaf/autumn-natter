use crate::util::Real;
use super::*;

fn room(name: &str) -> PathBuf {
    let at = std::env::temp_dir().join(format!("natter-mockup-{name}-{}", store::new_id()));
    std::fs::create_dir_all(&at).unwrap();
    at.real().unwrap()
}

fn call_as(at: &Path, name: &str, args: Value, jailed: bool, sees: bool) -> Opening {
    let watch = util::Watch::new(LONGEST);
    let attached = |name: &str| (name == "logo.png").then(|| b"attached".to_vec());
    run(name, &args.to_string(), &Around { workdir: at, sees, jailed, access: tools::Access::default(), attached: &attached, watch: &watch })
}

fn call(at: &Path, name: &str, args: Value) -> (bool, String) {
    let made = call_as(at, name, args, true, true);
    (made.report.ok, made.report.output)
}

fn good(at: &Path, name: &str, args: Value) -> String {
    let (ok, said) = call(at, name, args);
    assert!(ok, "{said}");
    said
}

fn put_board(at: &Path, id: &str, section: &str, html: &str) -> String {
    good(at, BOARD_NAME, json!({ "design": "Shop redesign", "id": id, "title": format!("Screen {id}"), "section": section, "html": html }))
}

fn only(at: &Path) -> Design {
    let mut found = all(&at.join(ROOT));
    assert_eq!(found.len(), 1);
    found.remove(0)
}

fn ids(design: &Design) -> Vec<&str> {
    design.canvas.boards.iter().map(|one| one.id.as_str()).collect()
}

fn text_at(at: &Path, name: &str) -> String {
    std::fs::read_to_string(at.join(ROOT).join("shop-redesign").join(name)).unwrap()
}

#[test]
fn boards_stand_in_their_rows_in_the_order_they_were_written() {
    let at = room("rows");
    let said = put_board(&at, "A1", "A. One", "<h1>a</h1>");
    assert!(said.contains("is on the canvas \"Shop redesign\", 1280 by 800 pixels (designs/shop-redesign/a1.html)"), "{said}");
    put_board(&at, "B1", "B. Two", "<h1>b</h1>");
    // The third board belongs to the first row, and a call that names no design means the one worked on last.
    good(&at, BOARD_NAME, json!({ "id": "A2", "title": "A2 · Phone", "section": "A. One", "width": 390, "html": "<h1>c</h1>" }));
    let design = only(&at);
    assert_eq!(ids(&design), ["A1", "A2", "B1"]);
    let phone = design.board("a2").unwrap();
    assert_eq!((phone.title.as_str(), phone.width, phone.height), ("Phone", 390, 844));
    // What stands on the disk is a page that opens in any browser.
    assert_eq!(text_at(&at, "a1.html"), "<!doctype html>\n<h1>a</h1>\n");

    // Written again, a board keeps its place, its size and what the call does not name, and the page before is kept.
    let said = good(&at, BOARD_NAME, json!({ "design": "shop redesign", "id": "a1", "title": "Home", "html": "```html\n<!DOCTYPE html><p>new</p>\n```" }));
    assert!(said.contains("Board A1 \"Home\" is written anew"), "{said}");
    let design = only(&at);
    assert_eq!(ids(&design), ["A1", "A2", "B1"]);
    assert_eq!(design.board("A1").unwrap().section, "A. One");
    assert_eq!(text_at(&at, "a1.html"), "<!DOCTYPE html><p>new</p>\n");
    assert_eq!(text_at(&at, ".before/a1.html"), "<!doctype html>\n<h1>a</h1>\n");
    // Another name makes another canvas, and that is the newest then.
    good(&at, BOARD_NAME, json!({ "design": "Poster", "id": "1", "title": "Poster", "html": "<b>p</b>" }));
    assert_eq!(all(&at.join(ROOT)).len(), 2);
    assert!(good(&at, READ_NAME, json!({})).starts_with("Canvas \"Poster\""));
    std::fs::remove_dir_all(&at).unwrap();
}

#[test]
fn a_board_is_refused_or_answered_with_what_is_wrong_in_it() {
    let at = room("wrong");
    for (args, said) in [
        (json!({ "design": "x", "id": "A1", "title": "t" }), "needs `html`"),
        (json!({ "design": "x", "id": "../../a", "title": "t", "html": "<b>" }), "no id for a board"),
        (json!({ "design": "x", "id": "A1", "title": "t", "html": "<b>", "tweaks": [{ "name": "a b", "value": "1" }] }), "is neither"),
    ] {
        let (ok, words) = call(&at, BOARD_NAME, args);
        assert!(!ok && words.contains(said), "{words}");
    }
    assert!(!at.join(ROOT).exists(), "a refused call writes nothing");
    let watch = util::Watch::new(LONGEST);
    let around = Around { workdir: &at, sees: true, jailed: true, access: tools::Access::default(), attached: &|_| None, watch: &watch };
    let half = run(BOARD_NAME, r#"{"design":"x","id":"A1","html":"<b>abc"#, &around);
    assert!(!half.report.ok && half.report.output.contains("did not arrive whole"));
    for name in [EDIT_NAME, LOOK_NAME, READ_NAME] {
        assert!(call(&at, name, json!({ "board": "A1" })).1.contains("no design yet"));
    }

    let said = put_board(&at, "A1", "", r##"<html><body><button data-go="A2">x</button><img src="none.png">
        <script src="https://cdn.x.org/a.js"></script><script>const a = 1"##);
    for part in ["</script> is missing", "Not found, so not shown: none.png", "Not loaded: https://cdn.x.org/a.js", "not there yet: A2"] {
        assert!(said.contains(part), "{part}: {said}");
    }
    let said = good(&at, BOARD_NAME, json!({ "id": "A2", "title": "t", "tweaks": [{ "name": "--gap", "value": "4" }], "html": "<p data-go=A1>x</p>" }));
    assert!(said.contains("Nothing in the page uses the tweak --gap") && !said.contains("not there yet"), "{said}");
    assert!(call(&at, READ_NAME, json!({ "design": "other" })).1.contains("There is: \"Shop redesign\""));
    assert!(call(&at, EDIT_NAME, json!({ "board": "C9", "old_string": "a", "new_string": "b" })).1.contains("There is no board C9"));
    std::fs::remove_dir_all(&at).unwrap();
}

#[test]
fn the_files_a_page_names_come_into_the_design_and_into_the_page() {
    let at = room("files");
    std::fs::create_dir_all(at.join("photos")).unwrap();
    std::fs::write(at.join("photos/my cat.png"), b"cat").unwrap();
    std::fs::write(at.join("cat.png"), b"other").unwrap();
    let said = put_board(&at, "A1", "", "<html><head></head><body><img src=\"photos/my%20cat.png\"><img src='logo.png?v=1'><i style=\"background:url(cat.png)\"></i></body></html>");
    assert!(said.contains("photos/my cat.png is now assets/my-cat.png") && said.contains("logo.png is now assets/logo.png"), "{said}");
    let text = text_at(&at, "a1.html");
    assert!(text.contains("src=\"assets/my-cat.png\"") && text.contains("'assets/logo.png?v=1'") && text.contains("url(assets/cat.png)"), "{text}");
    assert_eq!(text_at(&at, "assets/logo.png"), "attached");
    // Another file of the same name does not take the place of the first.
    std::fs::write(at.join("cat.png"), b"third").unwrap();
    assert!(put_board(&at, "A2", "", "<img src=\"cat.png\">").contains("cat.png is now assets/cat-2.png"));

    // A shared style, with a picture of its own, stands in the page the canvas shows.
    let said = good(&at, CANVAS_NAME, json!({ "files": [{ "name": "a.css", "text": "b{background:url(assets/cat.png)}" }] }));
    assert!(said.contains("<link rel=\"stylesheet\" href=\"a.css\">"), "{said}");
    put_board(&at, "A3", "", "<!doctype html><html><head><link rel=\"stylesheet\" href=\"a.css\"></head><body>x</body></html>");
    let page = page_of(&at.join(ROOT), "shop-redesign/a3").unwrap();
    assert!(page.starts_with("<!doctype html><html><head><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\""), "{}", &page[..200]);
    let css = page.split("href=\"data:text/css;base64,").nth(1).unwrap().split('"').next().unwrap();
    let css = String::from_utf8(util::b64_of(css).unwrap()).unwrap();
    assert_eq!(css, format!("b{{background:url(data:image/png;base64,{})}}", util::b64(b"other")));
    for wrong in ["../x.css", "a.html", ".a.css"] {
        assert!(!call(&at, CANVAS_NAME, json!({ "files": [{ "name": wrong, "text": "" }] })).0, "{wrong}");
    }
    std::fs::remove_dir_all(&at).unwrap();
}

#[test]
fn a_part_of_a_board_or_of_a_shared_file_is_replaced() {
    let at = room("edit");
    good(&at, CANVAS_NAME, json!({ "design": "Shop redesign", "files": { "a.css": "h1{color:red}" } }));
    put_board(&at, "A1", "", "<link rel=stylesheet href=a.css><h1>Old</h1><p>one</p>");
    good(&at, EDIT_NAME, json!({ "board": "a1", "edits": [{ "old_string": "Old", "new_string": "New" }, { "old_string": "one", "new_string": "two" }] }));
    assert!(text_at(&at, "a1.html").contains("<h1>New</h1><p>two</p>"));
    assert!(text_at(&at, ".before/a1.html").contains("<h1>Old</h1><p>one</p>"));
    let said = good(&at, EDIT_NAME, json!({ "board": "a.css", "old_string": "red", "new_string": "teal" }));
    assert!(said.contains("Used by A1"), "{said}");
    assert_eq!(text_at(&at, "a.css"), "h1{color:teal}");
    // A change that does not fit leaves the board and its version before as they were.
    assert!(!call(&at, EDIT_NAME, json!({ "board": "A1", "old_string": "nowhere", "new_string": "x" })).0);
    assert!(text_at(&at, ".before/a1.html").contains("Old"));
    let said = good(&at, READ_NAME, json!({ "board": "A1", "from_line": 2, "to_line": 2 }));
    assert_eq!(said, "a1.html, lines 2 to 2 of 2, as they stand in the file:\n<link rel=stylesheet href=a.css><h1>New</h1><p>two</p>\n");
    std::fs::remove_dir_all(&at).unwrap();
}

#[test]
fn the_canvas_is_arranged_by_the_model() {
    let at = room("arrange");
    for (id, section) in [("A1", "A"), ("A2", "A"), ("B1", "B")] {
        put_board(&at, id, section, "<b>x</b>");
    }
    good(&at, CANVAS_NAME, json!({
        "name": "Shop, second round",
        "copy": [{ "from": "A1", "to": "A3", "title": "Warmer" }],
        "boards": [{ "id": "b1", "title": "Checkout", "width": 820, "height": 1000 }],
        "remove": ["A2"]
    }));
    let design = only(&at);
    assert_eq!((design.slug.as_str(), design.canvas.name.as_str()), ("shop-redesign", "Shop, second round"));
    assert_eq!(ids(&design), ["A1", "A3", "B1"]);
    assert_eq!(design.board("A3").unwrap().title, "Warmer");
    assert_eq!((design.board("B1").unwrap().width, design.board("B1").unwrap().title.as_str()), (820, "Checkout"));
    assert!(!design.dir.join("a2.html").exists());
    good(&at, CANVAS_NAME, json!({ "order": ["B1", "A3"] }));
    assert_eq!(ids(&only(&at)), ["B1", "A3", "A1"]);
    // The old name still finds it, for the folder kept it.
    assert!(good(&at, READ_NAME, json!({ "design": "Shop redesign" })).contains("Shop, second round"));
    assert!(!call(&at, CANVAS_NAME, json!({ "copy": [{ "from": "A1", "to": "B1" }] })).0);
    std::fs::remove_dir_all(&at).unwrap();
}

#[test]
fn what_the_user_sets_is_kept_shown_and_told_to_the_model() {
    let at = room("tweaks");
    good(&at, BOARD_NAME, json!({
        "design": "Shop redesign", "id": "A1", "title": "Home",
        "tweaks": [
            { "name": "--accent", "value": "#e4572e" },
            { "name": "--round", "label": "Corners", "value": "12px", "min": 0, "max": 28, "unit": "px" },
            { "name": "data-density", "options": ["cosy", "compact"] },
            { "name": "help", "value": true }
        ],
        "html": "<style>b{color:var(--accent);border-radius:var(--round)}[data-density=compact] b{}[data-help=on] b{}</style><b>x</b>"
    }));
    let kinds: Vec<(String, String, String)> = only(&at).canvas.boards[0].tweaks.iter().map(|one| (one.name.clone(), one.kind.clone(), one.value.clone())).collect();
    let as_text = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
    assert_eq!(kinds, [as_text("--accent", "color", "#e4572e"), as_text("--round", "range", "12"), as_text("density", "choice", "cosy"), as_text("help", "switch", "on")]);
    let root = at.join(ROOT);
    let set = |name: &str, value: Value| change(&root, &json!({ "design": "shop-redesign", "op": "set", "boards": ["A1"], "name": name, "value": value })).unwrap();
    set("--round", json!("20"));
    set("density", json!("compact"));
    set("unknown", json!("x"));
    let page = page_of(&root, "shop-redesign/A1").unwrap();
    assert!(page.contains(r##""values":{"--accent":"#e4572e","--round":"20px","density":"compact","help":"on"}"##));
    let said = good(&at, READ_NAME, json!({}));
    assert!(said.contains("tweak --round: 20, set by the user (you wrote 12)") && said.contains("tweak --accent: #e4572e\n"), "{said}");
    // A page that is saved carries what the user set, and nothing of the canvas.
    let saver = Saver { workdir: at.clone(), jailed: true, access: tools::Access::default() };
    let (name, _, bytes) = saver.file("shop-redesign", "A1", "html").unwrap();
    let saved = String::from_utf8(bytes).unwrap();
    assert_eq!(name, "A1 Home.html");
    assert!(saved.contains(r#"r.style.setProperty("--round","20px")"#) && !saved.contains("natterBoard"), "{saved}");
    // The value of the model again is no value of the user.
    set("--round", json!("12"));
    set("density", Value::Null);
    assert!(only(&at).canvas.boards[0].values.is_empty());
    // A board written again keeps what the user set, as long as the setting is there.
    set("--round", json!("20"));
    put_board(&at, "A1", "", "<style>b{border-radius:var(--round)}</style>");
    assert_eq!(only(&at).canvas.boards[0].values.len(), 1);
    std::fs::remove_dir_all(&at).unwrap();
}

#[test]
fn the_user_moves_copies_and_takes_back() {
    let at = room("user");
    put_board(&at, "A1", "A", "<b>one</b>");
    put_board(&at, "A1", "A", "<b>two</b>");
    put_board(&at, "B1", "B", "<b>x</b>");
    let root = at.join(ROOT);
    let touched = only(&at).canvas.touched;
    let ask = |more: Value| {
        let mut asked = json!({ "design": "shop-redesign", "board": "A1" });
        asked.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        change(&root, &asked)
    };
    ask(json!({ "op": "move", "x": 12.4, "y": -30 })).unwrap();
    assert_eq!((only(&at).canvas.boards[0].x, only(&at).canvas.boards[0].y), (Some(12.0), Some(-30.0)));
    ask(json!({ "op": "tidy" })).unwrap();
    assert_eq!(only(&at).canvas.boards[0].x, None);
    let stamp = listed(Some(&root), "")["designs"][0]["boards"][0]["stamp"].clone();
    ask(json!({ "op": "swap" })).unwrap();
    assert!(text_at(&at, "a1.html").contains("one") && text_at(&at, ".before/a1.html").contains("two"));
    assert_ne!(listed(Some(&root), "")["designs"][0]["boards"][0]["stamp"], stamp);
    ask(json!({ "op": "copy" })).unwrap();
    assert_eq!(ids(&only(&at)), ["A1", "A2", "B1"]);
    ask(json!({ "op": "remove" })).unwrap();
    assert_eq!(ids(&only(&at)), ["A2", "B1"]);
    ask(json!({ "op": "restore" })).unwrap();
    assert_eq!(ids(&only(&at)), ["A2", "A1", "B1"]);
    assert!(text_at(&at, "a1.html").contains("one"));
    ask(json!({ "op": "title", "title": "Start" })).unwrap();
    assert_eq!(only(&at).board("A1").unwrap().title, "Start");
    assert!(ask(json!({ "op": "explode" })).is_err() && ask(json!({ "op": "restore" })).is_err());
    for slug in ["", "..", "../shop-redesign", ".before", "none"] {
        assert!(change(&root, &json!({ "design": slug, "op": "tidy" })).is_err(), "{slug}");
        assert!(page_of(&root, &format!("{slug}/A1")).is_err());
    }
    // None of it is work of the model, so which design is newest did not change.
    assert_eq!(only(&at).canvas.touched, touched);
    std::fs::remove_dir_all(&at).unwrap();
}

#[test]
fn a_page_put_into_the_folder_by_hand_is_a_board_and_a_broken_list_loses_none() {
    let at = room("loose");
    put_board(&at, "A1", "A", "<b>one</b>");
    let dir = at.join(ROOT).join("shop-redesign");
    std::fs::write(dir.join("Extra page.html"), "<b>by hand</b>").unwrap();
    assert_eq!(ids(&only(&at)), ["A1", "Extra page"]);
    std::fs::write(dir.join(LIST), "{ broken").unwrap();
    assert_eq!(ids(&only(&at)), ["Extra page", "a1"]);
    std::fs::write(dir.join(LIST), r#"{"name":"X","boards":[{"id":"Z","file":"../../secret.html","width":1,"height":1}]}"#).unwrap();
    std::fs::write(at.join("secret.html"), "secret").unwrap();
    assert_eq!(ids(&only(&at)), ["Extra page", "a1"]);
    std::fs::remove_dir_all(&at).unwrap();
}

// A command of the sandbox may make links anywhere, and the program reads and writes outside of the sandbox.
#[cfg(unix)]
#[test]
fn a_link_out_of_the_design_is_neither_read_nor_written_through() {
    use std::os::unix::fs::symlink;
    let (at, other) = (room("links"), room("links-other"));
    std::fs::write(other.join("secret.html"), "secret").unwrap();
    std::fs::write(other.join("secret.png"), "secret").unwrap();
    put_board(&at, "A1", "A", "<b>one</b>");
    let dir = at.join(ROOT).join("shop-redesign");
    symlink(other.join("secret.html"), dir.join("b1.html")).unwrap();
    symlink(other.join("secret.png"), dir.join("s.png")).unwrap();
    symlink(&other, at.join(ROOT).join("away")).unwrap();
    assert_eq!(ids(&only(&at)), ["A1"]);
    assert!(put_board(&at, "A2", "A", "<img src=\"s.png\">").contains("not shown: s.png"));
    assert!(!page_of(&at.join(ROOT), "shop-redesign/A2").unwrap().contains(&util::b64(b"secret")));
    // A design whose folder is a link leads out, and so does the folder of the versions.
    let (ok, said) = call(&at, BOARD_NAME, json!({ "design": "away", "id": "A1", "title": "t", "html": "<b>x</b>" }));
    assert!(!ok && said.contains("leads out of"), "{said}");
    std::fs::remove_dir_all(dir.join(BEFORE)).ok();
    symlink(&other, dir.join(BEFORE)).unwrap();
    std::fs::create_dir_all(dir.join(ASSETS)).ok();
    symlink(other.join("made.png"), dir.join(ASSETS).join("logo.png")).unwrap();
    put_board(&at, "B1", "A", "<b>new</b><img src='logo.png'>");
    put_board(&at, "A1", "A", "<b>two</b>");
    let left: Vec<_> = std::fs::read_dir(&other).unwrap().flatten().map(|one| one.file_name()).collect();
    assert_eq!(left.len(), 2, "{left:?}");
    assert_eq!(std::fs::read_to_string(other.join("secret.html")).unwrap(), "secret");
    assert!(text_at(&at, "b1.html").contains("<b>new</b><img src='assets/logo-2.png'>"));
    std::fs::remove_dir_all(&at).unwrap();
    std::fs::remove_dir_all(&other).unwrap();
}

// Starts Firefox: run it with `cargo test -p autumn-natter-core --lib boards_are_drawn -- --ignored --nocapture`.
#[test]
#[ignore]
fn boards_are_drawn_on_one_sheet_with_what_is_wrong_in_each() {
    for jailed in [true, false] {
        let at = room("look");
        std::fs::write(at.join("cat.png"), "no picture").unwrap();
        put_board(&at, "A1", "A", "<body style='margin:0;background:#fff'><h1>Fine</h1><p style='color:#999'>Too pale to read well</p><div style='width:1500px'>wide</div>");
        good(&at, BOARD_NAME, json!({ "id": "A2", "title": "Phone", "width": 390, "tweaks": [{ "name": "--ground", "value": "#123456" }],
            "html": "<body style='margin:0;background:var(--ground)'><script>localStorage.setItem('a', 1); if (localStorage.getItem('a') === '1') { document.body.append('stored'); } nothingHere();</script><img src='cat.png'>" }));
        let made = call_as(&at, LOOK_NAME, json!({}), jailed, true);
        println!("{}", made.report.output);
        assert!(made.report.ok && made.pictures.len() == 1 && made.pictures[0].parts.len() == 2, "{}", made.report.output);
        let (first, second) = made.report.output.split_once("A2 Phone").unwrap();
        assert!(first.contains("wider than the board") && first.contains("Too pale") && !first.contains("nothingHere"), "{first}");
        assert!(second.contains("nothingHere is not defined (a2.html, line 2)") && second.contains("no picture") && !second.contains("SecurityError"), "{second}");
        let one = call_as(&at, LOOK_NAME, json!({ "boards": ["A2"], "script": "document.body.textContent = 'x'.repeat(9)" }), jailed, true);
        let (picture, _) = viewimage::decode_rgba(&util::b64_of(one.pictures[0].data.split_once(',').unwrap().1).unwrap(), "a").unwrap();
        assert_eq!((picture.dimensions(), picture.get_pixel(380, 800).0), ((390, 844), [0x12, 0x34, 0x56, 255]));
        let blind = call_as(&at, LOOK_NAME, json!({}), jailed, false);
        assert!(blind.report.ok && blind.pictures.is_empty() && blind.report.output.contains("cannot see"));
        let saver = Saver { workdir: at.clone(), jailed, access: tools::Access::default() };
        let (name, kind, bytes) = saver.file("shop-redesign", "A2", "png").unwrap();
        assert_eq!((name.as_str(), kind, &bytes[1..4]), ("A2 Phone.png", "image/png", &b"PNG"[..]));
        std::fs::remove_dir_all(&at).unwrap();
    }
}

fn place(at: &Path, id: &str, place: &str) -> String {
    good(at, BOARD_NAME, json!({ "design": "Shop redesign", "id": id, "title": format!("The {id}"), "at": place, "width": 390, "html": "<b>x</b>" }))
}

fn spots(at: &Path) -> Vec<(String, f64, f64)> {
    let told = listed(Some(&at.join(ROOT)), "");
    let boards = told["designs"][0]["boards"].as_array().unwrap().clone();
    boards.iter().map(|one| (one["id"].as_str().unwrap().to_string(), one["at"]["x"].as_f64().unwrap(), one["at"]["y"].as_f64().unwrap())).collect()
}

#[test]
fn the_model_lays_the_canvas_out_as_the_task_asks_for_it() {
    let at = room("layout");
    // The layout may come before the first board.
    let said = good(&at, CANVAS_NAME, json!({
        "design": "Shop redesign",
        "notes": [{ "id": "title", "text": "From the cart to the order", "size": "title" }, { "id": "why", "text": "No card is typed again", "at": "below declined" }],
        "arrows": [{ "from": "cart", "to": "pay", "text": "pays" }, { "from": "pay", "to": "declined" }]
    }));
    assert!(said.contains("The arrow from cart to pay waits") && said.contains("there is no declined yet"), "{said}");
    place(&at, "cart", "");
    place(&at, "pay", "right of cart");
    let said = place(&at, "declined", "below pay");
    assert!(!said.contains("lie over") && !said.contains("yet"), "{said}");
    let told = listed(Some(&at.join(ROOT)), "");
    let design = &told["designs"][0];
    let found = spots(&at);
    let (cart, pay, declined) = (&found[0], &found[1], &found[2]);
    assert!(pay.1 > cart.1 + 390.0 + 200.0 && pay.2 == cart.2, "an arrow with words has room: {found:?}");
    assert!(declined.1 == pay.1 && declined.2 > pay.2 + 844.0, "{found:?}");
    assert!(cart.2 > 100.0, "the title stands over everything");
    assert_eq!((design["heads"].as_array().unwrap().len(), design["arrows"].as_array().unwrap().len()), (0, 2));
    assert_eq!((&design["boards"][0]["called"], &design["notes"][1]["size"]), (&json!("The cart"), &json!("text")));
    assert!(good(&at, READ_NAME, json!({})).contains("cart to pay \"pays\""));

    // Boards that lie over each other are named, and a wrong place is answered with the right words.
    let said = place(&at, "extra", &format!("{}, {}", pay.1 + 50.0, pay.2));
    assert!(said.contains("pay and extra lie over each other"), "{said}");
    let (ok, said) = call(&at, BOARD_NAME, json!({ "id": "cart", "at": "somewhere nice", "html": "<b>" }));
    assert!(!ok && said.contains("right of home"), "{said}");
    // What the user moved stays there, and what stands by it does not jump. When the board is gone, it stays as well.
    change(&at.join(ROOT), &json!({ "design": "shop-redesign", "op": "move", "board": "pay", "x": -900, "y": 10 })).unwrap();
    let now = spots(&at);
    assert_eq!((now[1].1, now[1].2), (-900.0, 10.0));
    assert_eq!(&now[2], declined);
    // What the model puts beside it from now on stands beside it as the user sees it.
    place(&at, "thanks", "below pay");
    let now = spots(&at);
    assert_eq!((now[4].0.as_str(), now[4].1), ("thanks", -900.0));
    assert!(now[4].2 > 10.0 + 844.0 && now[4].2 < 10.0 + 844.0 + 400.0, "{now:?}");
    good(&at, CANVAS_NAME, json!({ "remove": ["pay", "why", "extra", "thanks"] }));
    let now = spots(&at);
    assert_eq!((now.len(), &now[1]), (2, declined));
    assert_eq!(only(&at).canvas.notes.len(), 1);
    // A copy stands beside a board that was placed.
    good(&at, CANVAS_NAME, json!({ "copy": [{ "from": "declined", "to": "expired" }] }));
    let now = spots(&at);
    assert!(now[2].0 == "expired" && now[2].1 > declined.1 && now[2].2 == declined.2, "{now:?}");

    let (ok, said) = call(&at, CANVAS_NAME, json!({ "layout": "spiral" }));
    assert!(!ok && said.contains("rows, columns, grid"), "{said}");
    good(&at, CANVAS_NAME, json!({ "layout": "grid", "columns": 2, "boards": [{ "id": "declined", "at": "" }, { "id": "expired", "at": "auto" }] }));
    let now = spots(&at);
    assert!(now[0].2 == now[1].2 && now[2].1 == now[0].1 && now[2].2 > now[0].2, "{now:?}");
    std::fs::remove_dir_all(&at).unwrap();
}

#[test]
fn a_board_has_its_place_while_it_is_written() {
    let at = room("writing");
    let root = at.join(ROOT);
    // Without a folder there is only what is being written, and nothing is looked for on the disk.
    let told = listed(None, r#"[{"design":"New shop","id":"home","title":"Home","width":390},{"design":"New shop","id":"cart","at":"right of home","width":390}]"#);
    let design = &told["designs"][0];
    assert_eq!((&design["slug"], &design["name"]), (&json!("new-shop"), &json!("New shop")));
    let cart = &design["boards"][1];
    assert_eq!((&cart["draft"], &cart["stamp"], &cart["height"], &cart["at"]["x"]), (&json!(true), &json!(""), &json!(844), &json!(486.0)));
    assert!(!root.exists());

    put_board(&at, "A1", "", "<b>x</b>");
    let told = listed(Some(&root), r#"[{"id":"a1","width":820},{"id":"A2","at":"below A"},{"id":"../x"},7]"#);
    let boards = told["designs"][0]["boards"].as_array().unwrap();
    assert_eq!(boards.len(), 2);
    assert_eq!((&boards[0]["draft"], &boards[0]["width"], &boards[0]["height"]), (&json!(true), &json!(820), &json!(1100)));
    assert!(!boards[0]["stamp"].as_str().unwrap().is_empty() && boards[1]["stamp"] == "");
    assert_eq!(listed(Some(&root), "no list")["designs"][0]["boards"][0]["width"], 1280);
    std::fs::remove_dir_all(&at).unwrap();
}

#[test]
#[ignore = "needs Firefox"]
fn the_whole_canvas_is_seen_from_afar() {
    let at = room("afar");
    good(&at, CANVAS_NAME, json!({
        "design": "Shop redesign", "notes": [{ "id": "title", "text": "From the cart to the order", "size": "title" }, { "id": "why", "text": "Nobody types the card again here, for it is kept from the first order.", "at": "right of declined" }],
        "arrows": [{ "from": "cart", "to": "pay", "text": "pays" }, { "from": "pay", "to": "declined", "text": "bank says no" }]
    }));
    for (id, by, colour) in [("cart", "", "#e4572e"), ("pay", "right of cart", "#0d7680"), ("declined", "below pay", "#f7e463")] {
        good(&at, BOARD_NAME, json!({ "id": id, "title": format!("The {id}"), "at": by, "width": 390, "html": format!("<!doctype html><body style=\"margin:0;background:{colour};font:40px sans-serif\"><p>{id} & \"more\"</p><script>document.body.append('ran')</script></body>") }));
    }
    let made = call_as(&at, LOOK_NAME, json!({ "canvas": true }), false, true);
    assert!(made.report.ok && made.pictures.len() == 1, "{}", made.report.output);
    for part in ["The whole canvas", "cart The cart, 390 by 844:\n- Most of the board is empty", "Arrows: cart to pay"] {
        assert!(made.report.output.contains(part), "{part}: {}", made.report.output);
    }
    let bytes = util::b64_of(made.pictures[0].data.split(',').nth(1).unwrap()).unwrap();
    if let Ok(keep) = std::env::var("NATTER_TEST_PICTURES") {
        std::fs::write(Path::new(&keep).join("afar.png"), &bytes).unwrap();
    }
    let picture = viewimage::decode_rgba(&bytes, "afar").unwrap().0;
    for colour in [[0xe4, 0x57, 0x2e], [0x0d, 0x76, 0x80], [0xf7, 0xe4, 0x63]] {
        let many = picture.pixels().filter(|one| one.0[..3].iter().zip(&colour).all(|(a, b)| a.abs_diff(*b) < 6)).count();
        assert!(many > 10_000, "{colour:?} {many}");
    }
    std::fs::remove_dir_all(&at).unwrap();
}

use super::*;

fn reader(chat: &str, name: &str) -> Reader {
    Reader { chat: format!("{chat}{name}"), name: name.into(), workdir: std::env::current_dir().unwrap(), added: 0 }
}

fn fresh(name: &str) -> String {
    let chat = format!("boardtest{name}");
    forget(&chat);
    chat
}

fn call(chat: &str, who: &str, name: &str, args: Value) -> Made {
    run(chat, &reader(chat, who), name, &args.to_string())
}

fn card(chat: &str, id: &str) -> Card {
    look(chat).0.card(id).cloned().unwrap_or_else(|| panic!("no {id}"))
}

#[test]
fn a_fact_needs_a_source_and_nothing_is_put_up_twice() {
    let _guard = config::test_turn();
    let chat = fresh("add");
    let made = call(&chat, "", ADD_NAME, json!({ "title": "Why 4 twice?", "cards": [
        { "kind": "idea", "text": "The display draws the digit twice", "group": "Display" },
        { "kind": "fact", "text": "The log holds one token", "source": "Cargo.toml:3", "group": "display", "links": [{ "to": "#1", "how": "contradicts" }] },
        { "kind": "fact", "text": "Models often repeat digits" },
        { "kind": "fact", "text": "Digits are tokens", "source": "general knowledge" },
        { "kind": "fact", "text": "The buffer is flushed late", "source": "src/not-there.rs:12" },
        { "kind": "idea", "text": "The display could draw a digit twice." },
        { "kind": "question", "text": "Does it happen with other digits?", "links": [{ "to": "c9", "how": "relates" }] },
    ] }));
    assert!(made.ok, "{}", made.output);
    assert_eq!(made.added, ["c1", "c2", "c3"]);
    for words in ["Added c1 (idea), c2 (fact), c3 (question).\nGroups: Display (c1, c2).", "a fact needs a source", "\"general knowledge\" is no source", "src/not-there.rs is not there", "has it already as c1", "there is no card c9"] {
        assert!(made.output.contains(words), "{words}\n{}", made.output);
    }
    assert_eq!(card(&chat, "c2").group, "Display", "the same group in other letters");
    let (board, _) = look(&chat);
    assert_eq!((board.title.as_str(), board.threads.len()), ("Why 4 twice?", 1));

    let many: Vec<Value> = ["maple", "oak", "birch", "willow", "elm", "ash", "beech", "pine", "larch", "fir"].iter().map(|tree| json!({ "kind": "idea", "text": format!("Plant one {tree}") })).collect();
    let made = call(&chat, "", ADD_NAME, json!({ "cards": many }));
    assert!(made.added.len() == MOST_AT_ONCE && made.output.contains("2 more were left out"), "{}", made.output);
    let tired = Reader { added: MOST_IN_ANSWER - 1, ..reader(&chat, "") };
    let made = run(&chat, &tired, ADD_NAME, &json!({ "cards": ["Water the hedge", "Cut the lawn"] }).to_string());
    assert_eq!(made.added.len(), 1, "{}", made.output);
    let made = call(&chat, "", ADD_NAME, json!({ "cards": [{ "kind": "idea", "text": "A bench below the oak", "group": "where_to_sit" }] }));
    assert!(made.output.contains("Groups: where to sit (c13)."), "{}", made.output);
    forget(&chat);
}

#[test]
fn what_the_user_wrote_is_theirs() {
    let _guard = config::test_turn();
    let chat = fresh("theirs");
    by_hand(&chat, &json!({ "do": "add", "cards": [{ "text": "A game about leaves", "x": 40, "y": 60 }] })).unwrap();
    call(&chat, "", ADD_NAME, json!({ "cards": [{ "kind": "idea", "text": "A quiet puzzle" }] }));
    let asks = by_hand(&chat, &json!({ "do": "add", "cards": [{ "text": "Who plays it?" }, { "text": "For children?", "kind": "idea" }] })).unwrap();
    let kinds: Vec<Kind> = asks["cards"].as_array().unwrap().iter().map(|id| card(&chat, id.as_str().unwrap()).kind).collect();
    assert_eq!(kinds, [Kind::Question, Kind::Idea]);
    undo(&chat, false, None).unwrap();
    let made = call(&chat, "", CHANGE_NAME, json!({ "cards": [{ "card": "c1", "text": "A game about cars" }, { "card": "C2", "text": "A loud puzzle" }, { "card": "c2", "mark": "favourite" }, { "card": "c2", "mark": "out" }], "remove": ["c1"] }));
    assert_eq!((card(&chat, "c1").text.as_str(), card(&chat, "c2").text.as_str()), ("A game about leaves", "A loud puzzle"));
    for words in ["c1 is written by the user", "marked by the user", "say in \"why\"", "you cannot remove it"] {
        assert!(made.output.contains(words), "{words}\n{}", made.output);
    }
    by_hand(&chat, &json!({ "do": "change", "cards": ["c2"], "mark": "favourite" })).unwrap();
    let made = call(&chat, "", CHANGE_NAME, json!({ "cards": [{ "card": "c2", "mark": "out", "why": "dull" }] }));
    assert!(made.output.contains("favourite of the user"), "{}", made.output);
    assert!(made.output.contains("Changed on the board since you last saw it:\n- c2 is a favourite of the user"), "{}", made.output);
    let made = call(&chat, "", CHANGE_NAME, json!({ "cards": [{ "card": "c1", "mark": "out", "why": "done before" }] }));
    assert!(made.ok && card(&chat, "c1").why == "done before", "{}", made.output);
    let made = call(&chat, "", ADD_NAME, json!({ "cards": [{ "kind": "idea", "text": "game about leaves" }] }));
    assert!(made.output.contains("as c1, ruled out: done before"), "{}", made.output);
    let read = call(&chat, "", READ_NAME, json!({})).output;
    assert!(read.contains("RULED OUT (do not suggest these again)\nc1: A game about leaves - because: done before"), "{read}");
    forget(&chat);
}

#[test]
fn each_reader_is_told_what_the_others_did_and_only_that() {
    let _guard = config::test_turn();
    let chat = fresh("news");
    assert_eq!(unseen(&chat, &format!("{chat}Ada")), "", "nothing on an empty board");
    by_hand(&chat, &json!({ "do": "add", "cards": [{ "text": "Leaves that fall up" }] })).unwrap();
    assert_eq!(unseen(&chat, &chat), "On the board, since you last saw it:\n- the user added c1 (idea): Leaves that fall up", "the user began alone");
    assert_eq!(unseen(&chat, &chat), "", "told once");

    let made = call(&chat, "Ada", ADD_NAME, json!({ "cards": [{ "kind": "idea", "text": "Wind you can steer" }] }));
    assert!(made.output.contains("There were 1 cards on the board already"), "{}", made.output);
    let made = call(&chat, "Ben", READ_NAME, json!({}));
    assert!(made.output.contains("c2 (idea, by Ada): Wind you can steer"), "{}", made.output);
    let made = call(&chat, "Ben", ADD_NAME, json!({ "cards": [{ "kind": "idea", "text": "A storm as the last level", "links": [{ "to": "c2", "how": "leads_to" }] }] }));
    assert!(!made.output.contains("since you last"), "{}", made.output);
    let made = call(&chat, "Ada", CHANGE_NAME, json!({ "title": "Leaf game" }));
    assert!(made.output.contains("- Ben added c3 (idea): A storm as the last level\n- new threads: c3 leads to c2"), "{}", made.output);

    // Done and undone is nothing to tell. A card that came and went neither.
    by_hand(&chat, &json!({ "do": "change", "cards": ["c2"], "mark": "later" })).unwrap();
    by_hand(&chat, &json!({ "do": "change", "cards": ["c2"], "mark": "none" })).unwrap();
    by_hand(&chat, &json!({ "do": "add", "cards": [{ "text": "Never mind" }] })).unwrap();
    by_hand(&chat, &json!({ "do": "remove", "cards": ["c4"] })).unwrap();
    assert_eq!(unseen(&chat, &format!("{chat}Ada")), "");
    by_hand(&chat, &json!({ "do": "remove", "cards": ["c3"] })).unwrap();
    by_hand(&chat, &json!({ "do": "change", "cards": ["c2"], "text": "Wind you can steer and taste", "group": "Core" })).unwrap();
    assert_eq!(
        unseen(&chat, &format!("{chat}Ada")),
        "On the board, since you last saw it:\n- c2 now says: Wind you can steer and taste; is in the group \"Core\"\n- removed: c3 (\"A storm as the last level\")"
    );
    assert_eq!(card(&chat, "c2").by, USER, "their words now");
    by_hand(&chat, &json!({ "do": "add", "cards": [{ "text": "Another" }] })).unwrap();
    assert_eq!(card(&chat, "c5").text, "Another", "a number is never given twice");
    forget(&chat);
}

#[test]
fn steps_of_the_user_are_undone_around_the_work_of_the_model() {
    let _guard = config::test_turn();
    let chat = fresh("undo");
    by_hand(&chat, &json!({ "do": "add", "cards": [{ "text": "One", "x": 0, "y": 0 }, { "text": "Two", "x": 300, "y": 0 }] })).unwrap();
    by_hand(&chat, &json!({ "do": "connect", "from": "c1", "to": "c2", "how": "supports" })).unwrap();
    by_hand(&chat, &json!({ "do": "remove", "cards": ["c1"] })).unwrap();
    let made = call(&chat, "", ADD_NAME, json!({ "cards": [{ "kind": "idea", "text": "Three" }] }));
    assert_eq!(made.added, ["c3"]);
    assert!(look(&chat).0.threads.is_empty());
    undo(&chat, false, None).unwrap();
    let (board, _) = look(&chat);
    assert!(board.card("c1").is_some() && board.card("c3").is_some() && board.threads.len() == 1, "{board:?}");
    undo(&chat, false, None).unwrap();
    assert!(look(&chat).0.threads.is_empty());
    undo(&chat, true, None).unwrap();
    undo(&chat, true, None).unwrap();
    assert!(look(&chat).0.card("c1").is_none() && undo(&chat, true, None).is_err());
    undo(&chat, false, None).unwrap();
    undo(&chat, false, None).unwrap();
    undo(&chat, false, None).unwrap();
    assert_eq!(look(&chat).0.cards.iter().map(|one| one.id.as_str()).collect::<Vec<_>>(), ["c3"], "the model's card stays");
    assert!(undo(&chat, false, None).is_err());
    // It is there again after the program was started anew.
    let before = look(&chat).0;
    HELD.lock().unwrap().clear();
    assert_eq!(look(&chat).0, before);
    forget(&chat);
    assert!(look(&chat).0.cards.is_empty());
}

fn no_overlap(board: &Board) {
    for (n, one) in board.cards.iter().enumerate() {
        for two in &board.cards[n + 1..] {
            let (a, b) = (plane::area_of(one), plane::area_of(two));
            let apart = a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
            assert!(apart, "{} {a:?} lies on {} {b:?}", one.id, two.id);
        }
    }
    if board.layout == plane::Layout::Flow {
        return;
    }
    // No card stands in the frame of a group it is not in.
    for group in groups_of(board) {
        let all: Vec<_> = board.cards.iter().filter(|one| one.group == group).map(plane::area_of).collect();
        let (x, y) = (all.iter().map(|a| a.x).fold(f64::MAX, f64::min), all.iter().map(|a| a.y).fold(f64::MAX, f64::min));
        let (r, l) = (all.iter().map(|a| a.x + a.w).fold(f64::MIN, f64::max), all.iter().map(|a| a.y + a.h).fold(f64::MIN, f64::max));
        for other in board.cards.iter().filter(|one| one.group != group) {
            let a = plane::area_of(other);
            assert!(a.x >= r || a.x + a.w <= x || a.y >= l || a.y + a.h <= y, "{} stands in the group {group}", other.id);
        }
    }
}

#[test]
fn cards_find_a_place_without_lying_on_each_other() {
    let _guard = config::test_turn();
    let chat = fresh("plane");
    let text = |n: usize| format!("Thought number{n} {}", format!("word{n} ").repeat(n % 7 * 6));
    let mut first: HashMap<String, (f64, f64)> = HashMap::new();
    for round in 0..14 {
        let cards: Vec<Value> = (0..6)
            .map(|n| {
                let n = round * 6 + n;
                let group = ["Look", "Sound", "", "Rules", "People", ""][n % 6];
                let links = if n % 5 == 4 { json!([{ "to": format!("c{}", n / 2 + 1), "how": "supports" }]) } else { json!([]) };
                json!({ "kind": "idea", "text": text(n), "group": group, "links": links })
            })
            .collect();
        let made = call(&chat, "", ADD_NAME, json!({ "cards": cards }));
        assert_eq!(made.added.len(), 6, "{}", made.output);
        let (board, _) = look(&chat);
        no_overlap(&board);
        if round == 0 {
            first = board.cards.iter().map(|one| (one.id.clone(), (one.x, one.y))).collect();
        }
    }
    let (board, _) = look(&chat);
    assert!(first.iter().all(|(id, (x, _))| board.card(id).unwrap().x == *x), "what is there only ever moves down, with its group");
    for layout in ["columns", "flow", "clusters"] {
        by_hand(&chat, &json!({ "do": "tidy", "layout": layout })).unwrap();
        no_overlap(&look(&chat).0);
    }
    // What the user put somewhere stays there when the model lays the board out.
    by_hand(&chat, &json!({ "do": "move", "cards": [{ "card": "c3", "x": 77, "y": 91 }] })).unwrap();
    let put = (card(&chat, "c3").x, card(&chat, "c3").y);
    call(&chat, "", CHANGE_NAME, json!({ "layout": "clusters" }));
    assert_eq!((card(&chat, "c3").x, card(&chat, "c3").y), put);
    no_overlap(&look(&chat).0);
    forget(&chat);
}

#[test]
fn groups_that_come_in_one_call_stand_beside_each_other() {
    let _guard = config::test_turn();
    let chat = fresh("row");
    call(&chat, "", ADD_NAME, json!({ "cards": [
        { "kind": "question", "text": "Why so slow?", "group": "Problem" },
        { "kind": "idea", "text": "The list is read again for each product", "group": "Causes" },
        { "kind": "fact", "text": "It opens the file in the loop", "source": "the user said so", "group": "Evidence" },
        { "kind": "idea", "text": "The images are too large", "group": "Causes" },
        { "kind": "fact", "text": "All images are 41 KB", "source": "du says 41K", "group": "Evidence" },
    ] }));
    let tops: Vec<f64> = ["c1", "c2", "c3"].iter().map(|id| card(&chat, id).y).collect();
    assert_eq!(tops, [tops[0]; 3]);
    assert!(card(&chat, "c1").x < card(&chat, "c2").x && card(&chat, "c2").x < card(&chat, "c3").x);
    // A card dropped on another one slides off it, and does not go far.
    let on = card(&chat, "c1");
    by_hand(&chat, &json!({ "do": "move", "group": "Problem", "cards": [{ "card": "c5", "x": on.x + 12.0, "y": on.y + 50.0 }] })).unwrap();
    let there = card(&chat, "c5");
    assert!((there.x - on.x).abs() < 40.0 && there.y - on.y < 140.0, "{there:?}");
    no_overlap(&look(&chat).0);
    forget(&chat);
}

// The words of a thread stand between the cards it joins, so a group with such threads keeps its columns further apart.
#[test]
fn a_group_whose_threads_carry_words_leaves_room_for_them() {
    let _guard = config::test_turn();
    let chat = fresh("words");
    let cards = |group: &str, how: &str| -> Vec<Value> {
        (0..4).map(|n| json!({ "kind": "idea", "text": format!("{group} number {n}"), "group": group, "links": if n == 2 { json!([{ "to": "#1", "how": how }]) } else { json!([]) } })).collect()
    };
    call(&chat, "", ADD_NAME, json!({ "cards": cards("Quiet", "relates") }));
    let mut loud = cards("Loud", "supports");
    loud[2]["links"][0]["to"] = json!("#1");
    call(&chat, "", ADD_NAME, json!({ "cards": loud }));
    let step = |group: &str| {
        let xs: Vec<f64> = look(&chat).0.cards.iter().filter(|one| one.group == group).map(|one| one.x).collect();
        let left = xs.iter().copied().fold(f64::MAX, f64::min);
        xs.iter().map(|x| x - left).filter(|far| *far > 0.0).fold(f64::MAX, f64::min) - plane::WIDE
    };
    for again in [false, true] {
        if again {
            by_hand(&chat, &json!({ "do": "tidy", "layout": "clusters" })).unwrap();
        }
        assert_eq!((step("Quiet"), step("Loud")), (20.0, 92.0), "laid out again: {again}");
        no_overlap(&look(&chat).0);
    }
    // Two columns that stand close together stay so when words come later.
    call(&chat, "", ADD_NAME, json!({ "cards": [{ "kind": "idea", "text": "One more", "group": "Quiet", "links": [{ "to": "c1", "how": "contradicts" }] }] }));
    assert_eq!(step("Quiet"), 20.0);
    no_overlap(&look(&chat).0);
    forget(&chat);
}

#[test]
fn a_chain_of_causes_reads_from_left_to_right() {
    let _guard = config::test_turn();
    let chat = fresh("flow");
    call(&chat, "", ADD_NAME, json!({ "cards": [
        { "kind": "fact", "text": "The page loads twice", "source": "the log says GET / twice", "links": [{ "to": "#2", "how": "supports" }] },
        { "kind": "idea", "text": "A stray refresh", "links": [{ "to": "#3", "how": "leads_to" }] },
        { "kind": "idea", "text": "Double orders", "links": [{ "to": "#1", "how": "leads_to" }] },
        { "kind": "question", "text": "Since when?" },
    ] }));
    let made = call(&chat, "", CHANGE_NAME, json!({ "layout": "flow" }));
    assert!(made.ok, "a circle ends as well: {}", made.output);
    let (board, _) = look(&chat);
    no_overlap(&board);
    assert!(card(&chat, "c2").x < card(&chat, "c3").x);
    assert_eq!(open_ends(&board), ["questions without an answer: c4"]);
    call(&chat, "", ADD_NAME, json!({ "cards": [{ "kind": "fact", "text": "No refresh in the page source", "source": "Cargo.toml", "links": [{ "to": "c2", "how": "contradicts" }] }, { "kind": "idea", "text": "A robot reads along" }] }));
    let open = open_ends(&look(&chat).0);
    assert!(open.contains(&"c2 has both: c1 supports it, c5 contradicts it".to_string()) && open.contains(&"no fact for or against: c6".to_string()), "{open:?}");
    assert!(markdown(&chat).contains("- **Fact:** No refresh in the page source  \n  Source: Cargo.toml\n  - contradicts “A stray refresh”"), "{}", markdown(&chat));
    forget(&chat);
}

#[test]
fn a_source_is_split_into_the_file_and_the_line() {
    for (source, file) in [("src/main.rs:12", "src/main.rs"), ("src/main.rs:12:4", "src/main.rs"), ("a.log:3-9", "a.log"), ("C:\\x\\a.log:3", "C:\\x\\a.log"), ("notes.txt", "notes.txt")] {
        assert_eq!(file_in(source), file);
    }
}

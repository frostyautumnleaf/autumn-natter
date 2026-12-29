//! The board of a chat (`crate::board`): who works on it, what each of them is told, and what the tab of
//! the side bar asks for. A subchat and a player work on the board of the chat they belong to.

use super::*;
use crate::board::{self, Reader};

/// What the page knows of the board of the open chat without asking.
#[derive(Clone, Copy, Debug, Default)]
pub struct BoardSnap {
    pub cards: usize,
    pub rev: u64,
}

impl State {
    /// The chat the board belongs to.
    pub(super) fn board_of(&self, chat: &str) -> String {
        self.chat_of(chat).map_or_else(|| chat.to_string(), |one| self.folder_owner(one).meta.id.clone())
    }

    fn reader_of(&self, chat: &str) -> Reader {
        let Some(one) = self.chat_of(chat) else { return Reader { chat: chat.into(), ..Reader::default() } };
        // What this answer has added already: the calls since the last words that were written to the model.
        let added = one
            .messages
            .iter()
            .rev()
            .take_while(|message| message.role != "You")
            .filter(|message| message.tool_name == board::ADD_NAME && !message.failed)
            .map(|message| board::added_in(&message.tool))
            .sum();
        Reader { chat: chat.into(), name: one.meta.player.as_ref().map(|player| player.name.clone()).unwrap_or_default(), workdir: self.workdir_for(one), added }
    }

    /// What the user and the others did on the board, for the head of a message to this chat.
    pub(super) fn board_news(&self, chat: &str) -> String {
        match self.chat_of(chat) {
            // Without the tools of the board the model could do nothing with it.
            Some(one) if one.meta.tools.board => board::unseen(&self.board_of(chat), chat),
            _ => String::new(),
        }
    }

    /// The news of a chat and those of its board, for a message that goes to the model now.
    pub(super) fn news_for(&mut self, chat: &str) -> String {
        let board = self.board_news(chat);
        let news = self.chat_of_mut(chat).map(|one| crate::news::take(&mut one.meta.news)).unwrap_or_default();
        [news, board].into_iter().filter(|one| !one.is_empty()).collect::<Vec<_>>().join("\n\n")
    }

    pub(super) fn board_snap(&self) -> BoardSnap {
        let Some(chat) = self.chat() else { return BoardSnap::default() };
        let (cards, rev) = board::brief(&self.board_of(&chat.meta.id));
        BoardSnap { cards, rev }
    }

    /// Whether others than the model of this chat and the user work on the board.
    pub(super) fn board_is_shared(chat: &Chat) -> bool {
        chat.meta.orchestra.is_some() || chat.meta.player.is_some()
    }
}

/// Run a tool of the board for a chat. One card with a picture that is read is also shown to a model that
/// can see.
pub(super) fn run_tool(state: &Arc<Mutex<State>>, chat: &str, call: &ToolCall) -> (board::Made, Vec<attach::Incoming>) {
    let Some((owner, reader, sees)) = state.lock().ok().map(|guard| (guard.board_of(chat), guard.reader_of(chat), guard.pictures_can_go_in(chat))) else {
        return (board::Made { ok: false, output: String::from("The program is closing"), added: Vec::new() }, Vec::new());
    };
    let made = board::run(&owner, &reader, &call.name, &call.arguments);
    let one = serde_json::from_str::<Value>(&call.arguments).ok().and_then(|args| args["card"].as_str().map(String::from));
    let shown = match one {
        Some(id) if sees && made.ok && call.name == board::READ_NAME => pictures_of(&owner, &board::look(&owner).0, &[id]),
        _ => Vec::new(),
    };
    (made, shown)
}

fn pictures_of(owner: &str, held: &board::Board, ids: &[String]) -> Vec<attach::Incoming> {
    ids.iter()
        .filter_map(|id| held.card(id.trim_matches(|one| one == '[' || one == ']')))
        .filter(|card| !card.picture.is_empty())
        .filter_map(|card| Some((card.id.clone(), std::fs::read(board::picture(owner, &card.picture)?).ok()?)))
        .map(|(id, bytes)| attach::Incoming { name: format!("{id}.png"), mime: String::from("image/png"), data: format!("data:image/png;base64,{}", crate::util::b64(&bytes)), text: String::new() })
        .collect()
}

impl Engine {
    /// Everything the tab of the board asks for.
    pub fn board(&self, asked: &Value) -> Result<Value, String> {
        let word = |key: &str| asked[key].as_str().unwrap_or_default().to_string();
        let chat = {
            let state = self.state.lock().map_err(|_| "The program is closing")?;
            let chat = if word("chat").is_empty() { state.open_id() } else { word("chat") };
            state.board_of(&chat)
        };
        let done = |value: Value| Ok(value);
        let what = word("do");
        // The first card begins a chat where none is open.
        let chat = if chat.is_empty() && matches!(what.as_str(), "add" | "keep") {
            self.new_chat();
            let mut state = self.state.lock().map_err(|_| "The program is closing")?;
            if state.chat().is_none() {
                state.start_chat();
            }
            state.open_id()
        } else {
            chat
        };
        if chat.is_empty() {
            return match what.as_str() {
                "look" => done(json!({ "ok": true, "chat": "", "board": { "cards": [], "threads": [], "title": "", "layout": "clusters" }, "open": [], "rev": 0 })),
                _ => Err(String::from("There is no chat open")),
            };
        }
        match what.as_str() {
            "look" => {
                let (held, rev) = board::look(&chat);
                let open = board::open_ends(&held);
                let cards: Vec<Value> = held
                    .cards
                    .iter()
                    .map(|card| {
                        let mut value = json!(card);
                        value["h"] = json!(board::plane::height_of(card));
                        value
                    })
                    .collect();
                done(json!({
                    "ok": true, "chat": chat, "rev": rev, "open": open, "wide": board::plane::WIDE,
                    "board": { "title": held.title, "layout": held.layout, "cards": cards, "threads": held.threads },
                }))
            }
            "undo" | "redo" => {
                board::undo(&chat, what == "redo", asked["step"].as_u64().filter(|step| *step > 0))?;
                self.touch_board();
                done(json!({ "ok": true }))
            }
            // The user asks the model for something with cards: a message like any other.
            "ask" => {
                let (held, _) = board::look(&chat);
                let ids: Vec<&str> = asked["cards"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                let cards: Vec<&board::Card> = ids.iter().filter_map(|id| held.card(id)).collect();
                if cards.is_empty() {
                    return Err(String::from("These cards are not on the board any more"));
                }
                let text = board::asked(&word("what"), &cards, &word("words")).ok_or("That is not something to ask for")?;
                self.board_on();
                let sees = self.state.lock().is_ok_and(|state| state.pictures_can_go_in(&state.open_id()));
                let ids: Vec<String> = ids.into_iter().map(String::from).collect();
                let pictures = if sees { pictures_of(&chat, &held, &ids) } else { Vec::new() };
                done(json!({ "ok": self.prompt(text, pictures) }))
            }
            // A project of its own from an idea: its name and the words of the plan, which the user sends.
            "project" => {
                let (held, _) = board::look(&chat);
                let made = board::project(&held, &word("card")).ok_or("This card is not on the board any more")?;
                done(json!({ "ok": true, "name": made.0, "text": made.1 }))
            }
            "keep" => {
                let data = word("data");
                let bytes = crate::util::b64_of(data.rsplit_once(',').map_or(data.as_str(), |(_, data)| data)).ok_or("The picture did not come over whole")?;
                done(json!({ "ok": true, "picture": board::keep_picture(&chat, &bytes)? }))
            }
            "picture" => {
                let place = board::picture(&chat, &word("name")).ok_or("The picture is not there any more")?;
                let bytes = std::fs::read(place).map_err(|problem| problem.to_string())?;
                done(json!({ "ok": true, "data": format!("data:image/png;base64,{}", crate::util::b64(&bytes)) }))
            }
            "markdown" => done(json!({ "ok": true, "text": board::markdown(&chat) })),
            "save" => {
                let folder = self.folder_of(&chat).ok_or("This chat has no folder yet")?;
                let name = board::save(&chat, &folder)?;
                done(json!({ "ok": true, "path": name }))
            }
            // The boards of the other chats, those of the same repository first.
            "others" => {
                let state = self.state.lock().map_err(|_| "The program is closing")?;
                let mine = state.chat_of(&chat).map(|one| one.meta.repo_id.clone()).unwrap_or_default();
                let mut all: Vec<(bool, i64, Value)> = Vec::new();
                for id in board::kept().into_iter().filter(|id| *id != chat) {
                    let Some(meta) = state.chat_of(&id).map(|one| one.meta.clone()).or_else(|| state.store.load_chat(&id).map(|one| one.meta)) else { continue };
                    let (held, _) = board::look(&id);
                    if !held.cards.is_empty() {
                        all.push((meta.repo_id != mine, -meta.updated, json!({ "chat": id, "title": if held.title.is_empty() { meta.title } else { held.title }, "cards": held.cards.len(), "here": meta.repo_id == mine })));
                    }
                }
                all.sort_by_key(|(other, updated, _)| (*other, *updated));
                done(json!({ "ok": true, "boards": all.into_iter().take(40).map(|(_, _, one)| one).collect::<Vec<_>>() }))
            }
            _ => {
                let made = board::by_hand(&chat, asked)?;
                self.touch_board();
                done(made)
            }
        }
    }

    // A user who works on the board wants the model on it as well.
    fn board_on(&self) {
        let off = self.state.lock().is_ok_and(|state| state.chat().is_some_and(|chat| !chat.meta.tools.board || !chat.meta.code_enabled || chat.meta.tools.later.contains("board")));
        if off {
            self.set_tool_state("board", "on");
        }
    }

    fn touch_board(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.touch();
        }
    }
}

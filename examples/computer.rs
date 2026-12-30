//! Tries the tools of computer use by hand, without a model:
//!
//!     cargo run -p autumn-natter-core --example computer -- real 'pc_list' 'pc_click {"target": 12}'
//!     cargo run -p autumn-natter-core --example computer -- private 'pc_open {"program": "firefox"}'
//!     cargo run -p autumn-natter-core --example computer -- elements          (what the programs tell, as it comes)
//!     cargo run -p autumn-natter-core --example computer -- screens FOLDER    (a picture of every screen)
//!
//! `real` uses your own desktop and pointer. A call that starts with + is not the last one of its
//! message, so what changed is told after a later one. `sleep 500` waits. Environment:
//! NATTER_RECOGNITION=folder with the recognition files, POINTER=own|shared, OUT=folder for pictures,
//! NOSTAGE=1 for no pictures over the desktop, STAGE=autumn|maple|blue, COMPANION=mistral|drift|none.

use autumn_natter_core::computer::{self, files, hands, machine, session};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn main() {
    #[cfg(target_os = "linux")]
    autumn_natter_core::desktop::help_if_asked();
    // On macOS only the main thread may show windows, such as the model's pointer.
    #[cfg(target_os = "macos")]
    autumn_natter_core::computer::overlay::macos::with_main_loop(work);
    #[cfg(not(target_os = "macos"))]
    {
        work();
        computer::leave(0);
    }
}

fn work() {
    let all: Vec<String> = std::env::args().skip(1).collect();
    let set = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let out = PathBuf::from(set("OUT").unwrap_or_else(|| ".".into()));
    match all.first().map(String::as_str) {
        Some("elements") => machine::print_elements(),
        Some("screens") => {
            for (name, picture) in machine::screen_pictures() {
                match picture {
                    Ok(picture) => {
                        let place = PathBuf::from(all.get(1).map_or(".", String::as_str)).join(format!("{name}.png"));
                        picture.save(&place).expect("the picture is saved");
                        println!("{} {:?}", place.display(), picture.dimensions());
                    }
                    Err(problem) => println!("{name}: {problem}"),
                }
            }
        }
        Some(which @ ("real" | "private")) => {
            let reader = files::reader("latin");
            let mut wishes = session::Wishes { pictures: out.clone(), ..session::Wishes::default() };
            wishes.taste.pointer = set("STAGE").unwrap_or_else(|| "autumn".into());
            wishes.taste.companion = Some(set("COMPANION").unwrap_or_else(|| "mistral".into())).filter(|c| c != "none");
            let wanted = machine::Wanted {
                pointer: hands::Pointer::named(&set("POINTER").unwrap_or_default()),
                wishes,
                reader,
                stop: Arc::new(AtomicBool::new(false)),
                ended: Arc::new(|| println!("the stop button was pressed")),
                said: Arc::new(|text| {
                    println!("typed at the companion: {text}");
                    Ok(())
                }),
                overlay: set("NOSTAGE").is_none(),
            };
            let started = Instant::now();
            #[cfg(target_os = "linux")]
            let room = (which == "private").then(|| {
                let room = autumn_natter_core::computer::room::Room::open((1440, 900), || false).expect("the private workspace");
                println!("workspace open after {:?}, elements: {:?}", started.elapsed(), room.bus);
                Arc::new(std::sync::Mutex::new(room))
            });
            #[cfg(target_os = "linux")]
            let session = match &room {
                Some(room) => machine::private(room, wanted),
                None => machine::real(wanted),
            };
            #[cfg(not(target_os = "linux"))]
            let session = if which == "private" { Err(String::from("the private workspace needs Linux")) } else { machine::real(wanted) };
            let mut session = session.expect("the desktop");
            println!("open after {:?}, input: {}", started.elapsed(), session.hands_name());
            session.begin();
            let mut count = 0;
            for call in &all[1..] {
                let (last, call) = call.strip_prefix('+').map_or((true, call.as_str()), |rest| (false, rest));
                let (name, args) = call.split_once(' ').unwrap_or((call, "{}"));
                if name == "sleep" {
                    std::thread::sleep(Duration::from_millis(args.parse().unwrap_or(1000)));
                    continue;
                }
                let since = Instant::now();
                println!(">>> {call}");
                let answer = match serde_json::from_str(args).map_err(|e| e.to_string()).and_then(|args| session.reads(name, args)) {
                    Ok(op) => session.run(op, last),
                    Err(problem) => session::Answer { said: problem, ..session::Answer::default() },
                };
                println!("{} {}\n    ({:?}; look {:?}, reading {:?})", if answer.ok { "ok" } else { "NO" }, answer.text(), since.elapsed(), session.watcher.took.0, session.watcher.took.1);
                for shot in &answer.pictures {
                    count += 1;
                    let place = out.join(format!("look{count}.png"));
                    shot.image.save(&place).expect("the picture is saved");
                    println!("    picture {:?} {}", shot.image.dimensions(), place.display());
                }
            }
            session.end(false);
            std::thread::sleep(Duration::from_millis(200));
        }
        _ => println!("computer real|private CALL… | elements | screens FOLDER"),
    }
}

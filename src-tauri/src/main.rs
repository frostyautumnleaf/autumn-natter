// Autumn Natter. A chat program for models that run on this computer.
//
// This is the program the user runs. It reads the command line, then either starts the engine
// with no window and serves a page for the local network (--remote), or opens the desktop
// window. All the work lives in the core crate; this crate is the window and the command line.
//
// Run with --help to see the arguments.

mod browser_proxy;
mod commands;
mod desktop;

use std::path::PathBuf;
use std::process::ExitCode;

use autumn_natter_core::config;

// What the user requested on the command line.
struct Args {
    // Headless run with a browser server.
    remote: bool,
    // Port for the browser server.
    port: Option<u16>,
    // Another place for the program data.
    data_dir: Option<PathBuf>,
    // Offer Autumn Engine as an engine of the models (autumn.rs of the core).
    autumn_engine: bool,
    help: bool,
    version: bool,
}

fn main() -> ExitCode {
    // The reader of screen frames runs as this program, started by itself: a fault in the
    // library it uses cannot take the window down.
    #[cfg(target_os = "linux")]
    {
        let arguments: Vec<String> = std::env::args().collect();
        if arguments.get(1).map(String::as_str) == Some(autumn_natter_core::pipewire_capture::HELPER_FLAG) {
            autumn_natter_core::pipewire_capture::helper_main(&arguments[2..]);
        }
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("autumn-natter: {}", problem);
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    if args.help {
        print_help();
        return Ok(());
    }
    if args.version {
        println!("autumn-natter {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    // The data folder must be known before anything reads a path.
    if let Some(dir) = args.data_dir {
        config::set_data_dir(dir);
    }
    if args.autumn_engine {
        autumn_natter_core::autumn::offer();
    }
    config::ensure_dirs().map_err(|e| format!("cannot create the data folder: {}", e))?;

    let mut cfg = config::load();
    if let Some(port) = args.port {
        cfg.remote_port = port;
    }

    if args.remote {
        // The remote run has no window. It serves a page for other computers.
        return autumn_natter_core::remote::start(cfg);
    }
    desktop::run(cfg)
}

// Read the command line. Unknown arguments are an error, so a spelling mistake is not ignored.
fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        remote: false,
        port: None,
        data_dir: None,
        autumn_engine: false,
        help: false,
        version: false,
    };
    let items: Vec<String> = std::env::args().skip(1).collect();
    let mut index = 0;
    while index < items.len() {
        let item = items[index].clone();
        index += 1;
        match item.as_str() {
            "--remote" | "-r" => args.remote = true,
            autumn_natter_core::autumn::FLAG => args.autumn_engine = true,
            "--help" | "-h" => args.help = true,
            "--version" | "-V" => args.version = true,
            "--port" | "-p" => {
                let Some(value) = items.get(index) else {
                    return Err("--port needs a number".to_string());
                };
                index += 1;
                args.port = Some(
                    value
                        .parse::<u16>()
                        .map_err(|_| format!("{} is not a port number", value))?,
                );
            }
            "--data-dir" => {
                let Some(value) = items.get(index) else {
                    return Err("--data-dir needs a folder".to_string());
                };
                index += 1;
                args.data_dir = Some(PathBuf::from(value));
            }
            other => {
                return Err(format!(
                    "unknown argument {}. Run with --help for the list",
                    other
                ))
            }
        }
    }
    Ok(args)
}

fn print_help() {
    print!(
        "Autumn Natter {} - chat with a local model through llama.cpp

Usage:
  autumn-natter [arguments]

Arguments:
  -r, --remote        Start without a window and serve an encrypted (https)
                      page for other computers on the local network.
  -p, --port PORT     Port for the remote page. The settings file holds the
                      port when this is not given.
      --data-dir DIR  Keep the program data in another folder, over the
                      folder chosen in the settings.
      --autumnengine  Offer Autumn Engine as the engine of a model. It is
                      compiled from a clone of its private repository that
                      you name under Program in the settings.
  -h, --help          Show this text.
  -V, --version       Show the version.

Settings are stored in the autumn_natter folder of the program data of the
operating system, or in another folder chosen in the settings window;
--data-dir overrides that choice. The settings window also sets the folders
for llama-server, for the models, for the repositories, and for the
contexts the model processed.

Free software under the GNU Affero General Public License, version 3, with
no warranty. Source: https://github.com/frostyautumnleaf/autumn-natter
",
        env!("CARGO_PKG_VERSION")
    );
}

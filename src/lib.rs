// Autumn Natter. A chat program for models that run on this computer.
//
// The program starts llama-server as a child process and sends requests to it over the OpenAI
// compatible HTTP interface. It does not load a model by itself.
//
// This crate holds everything except the window: the engine, the settings, the store on disk,
// the llama.cpp user, the terminal tool, the device list, the UPnP mapping, the browser page of
// the remote mode, and the state as JSON.
//
// The desktop window lives in the sibling crate `src-tauri`. It is a Tauri window: Rust on the
// back, and an HTML page shown by the system web view. The page and the remote mode read the
// same state, so both show the same.
//
// Run the program with --help to see the arguments.

// The state of the page is one great json! call in web.rs. Every part of it is a step of the
// macro, and the calls of the chatting settings came near the limit the compiler goes by. The
// limit is raised for the crate so the state can grow without the compiler stopping over it.
#![recursion_limit = "512"]

pub mod adblock;
pub mod agentic;
pub mod arguments;
pub mod askuser;
pub mod background;
pub mod blender_mcp;
pub mod board;
pub mod changes;
pub mod chat_search;
pub mod chat_title;
pub mod attach;
pub mod autumn;
pub mod command_words;
pub mod computer;
pub mod config;
pub mod contexts;
pub mod cropimage;
pub mod corporate;
pub mod db;
pub mod destructive;
#[cfg(target_os = "linux")]
mod agent_pointer;
#[cfg(target_os = "linux")]
pub mod pipewire_capture;
#[cfg(target_os = "linux")]
mod wayland_windows;
#[cfg(target_os = "linux")]
mod wayland_workspace;
pub mod desk_windows;
pub mod desktop;
pub mod documents;
pub mod display;
pub mod download;
pub mod editfile;
pub mod embed;
pub mod engine;
pub mod engines;
pub mod reason;
pub mod gguf;
#[cfg(target_os = "linux")]
pub mod launcher;
pub mod link;
pub mod access;
pub mod front;
pub mod secure;
pub mod goal;
pub mod gpu;
pub mod greet;
pub mod media;
pub mod subchat;
pub mod orchestra;
pub mod evaluation;
pub mod live;
pub mod llama;
pub mod logs;
pub mod markdown;
pub mod migrate;
pub mod mockup;
pub mod page_proxy;
pub mod planning;
pub mod mcp;
pub mod proglog;
pub mod progress_list;
pub mod prompts;
pub mod python;
pub mod rag;
pub mod remote;
pub mod search;
pub mod sheet;
mod shell;
pub mod safecopy;
pub mod store;
pub mod steps;
pub mod strata_args;
pub mod strata_extra;
pub mod strata_q4;
pub mod suggest;
pub mod summarise;
pub mod tasks;
pub mod tether;
pub mod tokens;
pub mod news;
pub mod temporary;
pub mod toolload;
pub mod toolnotes;
pub mod undo;
pub mod tools;
pub mod upnp;
pub mod util;
pub mod viewimage;
pub mod viewpage;
pub mod viewvideo;
pub mod web;
pub mod workspace;

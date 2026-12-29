// Program settings and the place where Autumn Natter keeps its data.
//
// The settings file is a small JSON file. It lives in the program data directory. The directory
// name is always autumn_natter.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::proglog;

// Name of the data directory. Do not change it without a move step.
pub const APP_DIR_NAME: &str = "autumn_natter";

// Default port for the remote (browser) mode.
pub const DEFAULT_REMOTE_PORT: u16 = 8723;

fn default_remote_port() -> u16 {
    DEFAULT_REMOTE_PORT
}

// A switch of the Chatting section that is on unless the user turns it off.
fn on_by_default() -> bool {
    true
}

pub const TRUNCATE_CHARACTERS: &str = "characters";
pub const TRUNCATE_TOKENIZER: &str = "tokenizer";

fn truncate_by_characters() -> String {
    String::from(TRUNCATE_CHARACTERS)
}

fn truncation_chars() -> u32 {
    64_000
}

pub fn sanitize_truncation(word: &str) -> String {
    if word == TRUNCATE_TOKENIZER { String::from(TRUNCATE_TOKENIZER) } else { truncate_by_characters() }
}

// A limit too small for three parts and their notices says nothing of the result.
pub fn sanitize_truncation_chars(chars: i64) -> u32 {
    if chars <= 0 {
        return truncation_chars();
    }
    chars.clamp(2_000, 4_000_000) as u32
}

// A switch of the Chatting section that stays off until the user turns it on.
fn off_by_default() -> bool {
    false
}

// How llama.cpp splits a model across the selected graphics cards.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum GpuSplitMode {
    #[default]
    Layer,
    Row,
    Tensor,
}

impl GpuSplitMode {
    pub fn argument(self) -> &'static str {
        match self {
            Self::Layer => "layer",
            Self::Row => "row",
            Self::Tensor => "tensor",
        }
    }
}

impl<'de> Deserialize<'de> for GpuSplitMode {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = serde_json::Value::deserialize(deserializer)?;
        Ok(match value {
            serde_json::Value::String(word) => match word.to_ascii_lowercase().as_str() {
                "row" => Self::Row,
                "tensor" => Self::Tensor,
                _ => Self::Layer,
            },
            // Older settings stored this as a switch: true enabled multi-GPU tensor parallelism.
            serde_json::Value::Bool(true) => Self::Tensor,
            _ => Self::Layer,
        })
    }
}

// The embedding model of a set of settings that names none: the model of the program, at its
// biggest quantization, with its vision projector. See `crate::embed`.
fn default_embedding_model() -> String {
    String::from(crate::embed::DEFAULT_MODEL)
}

fn default_embedding_quant() -> String {
    String::from(crate::embed::DEFAULT_QUANT)
}

fn default_embedding_mmproj() -> String {
    String::from(crate::embed::DEFAULT_MMPROJ)
}

// How the server of the embeddings is run: whether the card is used at all, how many tokens are
// counted at once, how many threads of the computer the counting may use, and the length of one
// ask in tokens. The counting of the sources is a background job, so it is kept on the computer's
// own cores until the user says otherwise. See `crate::embed::Run`.
fn default_embedding_cpu_only() -> bool {
    crate::embed::RUN_CPU_ONLY
}

fn default_embedding_batch() -> u32 {
    crate::embed::RUN_BATCH
}

fn default_embedding_threads() -> u32 {
    crate::embed::RUN_THREADS
}

fn default_embedding_ctx() -> u32 {
    crate::embed::RUN_CTX
}

// ------------------------------------------------------------ compaction
//
// A chat goes on for ever once the size of the context is rebuilt on the way. The compaction
// reports how that is done: either nothing at all, or a handoff summary. The summary is written
// by the model itself when the conversation nears the end of its space, and the text before
// it are then left out of what goes back to the model. Only the first message of the user and
// the newest summary go on, beside the text that came after the summary.

// No compaction. The chat is sent whole until the space is removed.
pub const COMPACTION_OFF: &str = "off";
// The handoff summary. This is what a new set of settings is on.
pub const COMPACTION_HANDOFF: &str = "handoff";

// What falls in the background of a chat. Nothing falls unless the user requests it, so this is
// what a new set of settings is on.
pub const BACKGROUND_NONE: &str = "none";
// Autumn leaves fall behind the chat, drawn from the leaf of the program icon, and only while a
// model is answering. The effect is drawn by the page; the engine only carries the word.
pub const BACKGROUND_LEAVES: &str = "leaves";
// Pixelated rain falls behind the chat whenever the setting remains, whether a model is
// answering or not. Where the rain meets the chat composer box or a block of the chat, it gives
// a pixelated splash, unless the splash switch below is turned off. The effect is drawn by the
// page.
pub const BACKGROUND_RAIN: &str = "rain";

// The summarisation is set going by a share of the size of the context.
pub const COMPACT_BY_PERCENT: &str = "percent";
// The summarisation is set going by the least space that must be left over.
pub const COMPACT_BY_TOKENS: &str = "tokens";

// The most characters the handoff prompt may hold. The prompt is sent with all of the
// conversation, so a prompt of a novel would cost space of its own.
pub const GREATEST_HANDOFF_PROMPT: usize = 4096;

// The most characters the system prompt of the user may hold. The text of the pre-written
// prompts are not counted here: they are in the program and are of a size the program answers
// for. The whole block of text before the conversation, the pre-written prompts and the text of
// the user together, is kept under GREATEST_SYSTEM_PROMPT by the settings and by the chat.
pub const GREATEST_SYSTEM_PROMPT: usize = 8000;

// The prompt that is given to the model when it is requested the handoff summary. The user may
// write another one in the settings.
pub const DEFAULT_HANDOFF_PROMPT: &str = "Write a handoff summary of this session. Another AI will carry on the work, and it will see only the first message the user sent and your summary, so everything else it needs must be in your text. Write plain text with no styling, under these headings.\nRequest: what the user wants now, including every later change, correction, constraint and preference; quote exact wording where it matters.\nDone: what is finished, and for each item whether it was checked and what the check showed.\nIn progress: what is half done and where it stands.\nFacts: the file paths that matter with what each is for, commands that work, names and values needed again, errors seen and their cause, and approaches that failed so they are not tried again.\nNext: the steps left, in order, beginning with the very next action, and any question still waiting on the user.\nState only what really happened and mark what is unverified. If an earlier handoff summary is above, carry over what still matters from it, for it will be removed. Do not repeat the first message. Be brief: under each heading put only what the next AI needs in order to act, one line to an item, each fact once, with no account of how it was found. Write it straight out without drafting it first, and stop when the headings are covered.";

// The second request a handoff summary. The first is given all the space that is above after
// the text of the conversation, and a model with a great deal to say can fill that space to
// the end and stop in the middle of a sentence. The second ask carries the same conversation
// and a prompt that leans hard the other way, so the text comes to an end inside the space that
// is left.
pub const DEFAULT_HANDOFF_PROMPT_SHORT: &str = "Write a very short handoff summary of this session in plain text. The context window is nearly full, so be brief enough to finish. Another AI will carry on from the first message of the user and your text alone. In this order: what the user wants now, with any later correction or constraint; where the work stands, saying what is unverified; the file paths and values needed, one short line each; the very next action. Carry over what still matters from an earlier handoff summary. Give each item a single line, say nothing twice and leave out everything else. Write it straight out without drafting it first.";

// The prompts the program gave before these. A settings file that holds one was never written by
// the user, so it takes the prompt of now.
const EARLIER_HANDOFF_PROMPTS: [&str; 2] = [
    "Write a detailed but concise handoff summary for AI consumption (no styling) that can be given to an AI to continue working from the current state of the session. Include the context of the session that an AI needs to carry on. Say what has been done so far and what needs to be done next. The AI will only receive the first initial prompt that the user sent, along with this handoff summary. Name the file paths that matter, one short line each, with what each file is used for. Keep the summary to about three hundred words: it must come to an end, for a summary that runs on for ever leaves the space it was asked to free.",
    "Write a handoff summary of this session. Another AI will carry on the work, and it will see only the first message the user sent and your summary, so everything else it needs must be in your text. Write plain text with no styling, under these headings.\nRequest: what the user wants now, including every later change, correction, constraint and preference; quote exact wording where it matters.\nDone: what is finished, and for each item whether it was checked and what the check showed.\nIn progress: what is half done and where it stands.\nFacts: the file paths that matter with what each is for, commands that work, names and values needed again, errors seen and their cause, and approaches that failed so they are not tried again.\nNext: the steps left, in order, beginning with the very next action, and any question still waiting on the user.\nState only what really happened and mark what is unverified. If an earlier handoff summary is above, carry over what still matters from it, for it will be removed. Do not repeat the first message. Keep it to about three hundred words and be sure to finish.",
];
const EARLIER_HANDOFF_PROMPTS_SHORT: [&str; 2] = [
    "Write a very short handoff summary for AI consumption (no styling). The context window of the model is nearly full, so the whole summary must end within a few hundred words. Keep only what an AI needs to continue the work from this point: what is done, what is half done, and what to do next. Name the files that matter, one short line each. Do not repeat the conversation, do not review finished work, and do not add detail that is not needed to continue.",
    "Write a very short handoff summary of this session in plain text. The context window is nearly full, so finish within one hundred and fifty words. Another AI will carry on from the first message of the user and your text alone. In this order: what the user wants now, with any later correction or constraint; where the work stands, saying what is unverified; the file paths and values needed, one short line each; the very next action. Carry over what still matters from an earlier handoff summary. Leave out everything else.",
];

fn adopt_new_prompts(cfg: &mut Config) {
    if EARLIER_HANDOFF_PROMPTS.contains(&cfg.chat_compact_prompt.as_str()) {
        cfg.chat_compact_prompt = default_handoff_prompt();
    }
    if EARLIER_HANDOFF_PROMPTS_SHORT.contains(&cfg.chat_compact_prompt_short.as_str()) {
        cfg.chat_compact_prompt_short = default_handoff_prompt_short();
    }
}

// The time one call of a tool is given, of a new set of settings: ten minutes.
fn default_tool_seconds() -> u32 {
    600
}

// The share of the size of the context at which the handoff summary is requested.
fn default_compact_percent() -> u32 {
    85
}

// The least space that must be left over, in tokens. This is the number the second way of
// setting the summarisation going works from.
fn default_compact_reserve() -> u32 {
    10240
}

// The same for a player of an orchestration, whose context is often far smaller.
fn default_players_reserve() -> u32 {
    4096
}

// The share of the context that goes through a summarisation unchanged, and the same in tokens: where the way of
// summarising is a share, the first is used, and where it is a number of tokens, the second.
fn default_carry_percent() -> u32 {
    5
}

fn default_carry_tokens() -> u32 {
    4096
}

// The handoff prompt of a new set of settings.
fn default_handoff_prompt() -> String {
    String::from(DEFAULT_HANDOFF_PROMPT)
}

// The handoff prompt of the second ask, of a new set of settings.
fn default_handoff_prompt_short() -> String {
    String::from(DEFAULT_HANDOFF_PROMPT_SHORT)
}

// The share of the cards the model may work in. A number that is no share at all -- nothing, or
// more than a hundred -- is the share a new set of settings is on, so a settings file written
// when this field held mebibytes returns as a share instead of as a surprise.
pub fn sanitize_vram_budget(share: f64) -> f64 {
    if !(1.0..=100.0).contains(&share) {
        return 90.0;
    }
    share
}

// The space for steps of one answer, as the engine wants it. The setting is -1 for no
// limit, so the answer is None. A number below -1 is read as no limit too, for a ceiling of
// minus five means nothing. The engine crate keeps this line, so the setting of the window and
// the ceiling of the loop cannot drift apart.
pub fn engine_steps(setting: i64) -> Option<usize> {
    if setting < 0 {
        return None;
    }
    Some(setting as usize)
}

/// The values of the table offload for llama.cpp, the first one being where it starts.
pub const TABLE_OFFLOAD: &[&str] = &["on", "auto", "off"];
/// The same for Strata.
pub const STRATA_TABLE_OFFLOAD: &[&str] = &["direct", "mmap", "ram"];
/// The same for Autumn Engine.
pub const AUTUMN_TABLE_OFFLOAD: &[&str] = &["on", "off"];
/// Where Autumn Engine keeps the parts of a model beside the cards (`--load-mode`), the first one being where it starts.
pub const AUTUMN_LOAD_MODES: &[&str] = &["auto", "none", "mmap", "mlock", "mmap+mlock", "dio"];

/// A value of a setting that is one of a few words: the word itself, or the first of them for a
/// word that is none of them.
pub fn one_of(value: &str, words: &'static [&'static str]) -> &'static str {
    words.iter().find(|word| **word == value).copied().unwrap_or(words[0])
}

// Model settings. One entry per model file. The model path is the key.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelSettings {
    pub ctx_size: u32,
    // Index inside the KV cache type list in llama.rs.
    pub kv_index: usize,
    // Index inside the speculative decoding list in llama.rs.
    pub spec_index: usize,
    pub draft_model: String,
    pub draft_tokens: u32,
    // The three numbers ngram-mod is given, for the two choices of the settings panel that
    // request it. 0 keeps the number llama.cpp is on, so a set of settings written before these
    // fields existed guesses as it did: 24 for the length of the look-up, 64 for the most text
    // guessed at once and 48 for the least.
    pub ngram_match: i64,
    pub ngram_max: i64,
    pub ngram_min: i64,
    pub parallel: u32,
    pub batch_size: u32,
    pub ubatch_size: u32,
    // Kept under the old JSON key as an alias on read; old boolean settings migrate to a mode.
    #[serde(alias = "tensor_parallel")]
    pub split_mode: GpuSplitMode,
    pub vision: bool,
    // Sampling of one answer. The defaults are the values of this program, and they are sent to
    // the server on every start. The values are f64, so the settings file and the window show
    // 0.7, not the full form of an f32.
    pub temperature: f64,
    pub top_p: f64,
    pub top_k: u32,
    pub min_p: f64,
    // 1.0 turns the penalty off.
    pub repeat_penalty: f64,
    // 0.0 turns the penalty off.
    pub presence_penalty: f64,
    // The most tokens one answer may give. -1 leaves no limit.
    pub max_tokens: i64,
    // The seed of the random draw. -1 picks a new one on every start.
    pub seed: i64,
    // Set only for the run of an evaluation chat: the seed that makes the chat deterministic. It is
    // never saved with the settings of a model; the run it starts carries it, so a normal chat is
    // never answered by that run.
    #[serde(skip)]
    pub evaluation: Option<i64>,
    // Set only for a start with live weights: Strata then answers the same question the same way each time, so that an
    // experiment measures the change and not the timing. It is never saved either.
    #[serde(skip)]
    pub repeatable: bool,
    // Set only for the run of an orchestration: whose it is and how large. Never saved either, and
    // the run is shared with no chat outside of it. See `crate::orchestra`.
    #[serde(skip)]
    pub orchestra: Option<String>,
    // The most context checkpoints the server keeps per slot. 0 turns them off.
    pub ctx_checkpoints: i64,
    // The ceiling of the conversation memory in mebibytes. 0 turns the cache off, and -1 lifts
    // the limit.
    pub cache_ram: i64,
    // The server keeps the work of the prompt and reuses it on the next turn.
    pub cache_prompt: bool,
    // The space one image may take, for a model that can look at images. 0 keeps the value
    // inside the model file.
    pub image_min_tokens: i64,
    pub image_max_tokens: i64,
    // Stop the shift of the context when the conversation overflows the space. Good to use
    // when coding, where a shift cuts the text the model works on.
    pub no_context_shift: bool,
    // The projector that reads the images works on the card, by default. With the switch on, it
    // works on the CPU.
    pub mmproj_cpu: bool,
    // -1 means no limit. 0 stops thinking at once.
    pub reasoning_budget: i64,
    pub reasoning_message: String,
    // Custom jinja chat template. Empty uses the model's own embedded template.
    #[serde(default)]
    pub chat_template: String,
    // The file of a loop adapter, for a model on Strata that has one (Qwen4-35B-A3B): the middle
    // layers of the model then run twice for every word. Empty runs the model as it is.
    #[serde(default)]
    pub loop_adapter: String,
    // The engine the model runs on: empty for llama.cpp, "strata" for Strata, "autumn" for Autumn
    // Engine. See engines.rs and autumn.rs.
    #[serde(default)]
    pub engine: String,
    // Whether the n-gram or lookup table some models have is read from the disk as it is needed
    // instead of being held in memory. Each engine has its own words for it, so a model keeps one
    // for each: `-lzm` of llama.cpp, `--ple-io` of Strata, and `--offload-ngram-table` of Autumn Engine.
    pub table_offload: String,
    pub strata_table_offload: String,
    pub autumn_table_offload: String,
    // Index inside the model load mode list in llama.rs.
    pub load_index: usize,
    // The load mode for Autumn Engine, which has words of its own: one of AUTUMN_LOAD_MODES.
    pub autumn_load_mode: String,
    pub extra_args: String,
    // Send the arguments this program builds from the fields above. With the switch off, only
    // the text that connect the program to a server go out: the model, the address
    // and the port. A server of another build that knows none of the arguments of this program
    // is then run with a command line of the user's own, put into the field of the extra
    // arguments. The extra arguments are still sent last, so they win over the three words of
    // the connection, the model above all.
    pub send_default_args: bool,
    // How much of the cards the model may work in, as a share of what the cards hold together:
    // 90 means nine tenths of the cards, and the tenth is above. The fit of the model into the
    // cards is requested of llama.cpp always, so this is not a switch but a share. A number
    // outside one hundred is read as the share a new set of settings is on, which takes care of
    // a settings file written when this held mebibytes.
    pub vram_budget: f64,
    // One flag per detected device, in detection order.
    pub gpu_enabled: Vec<bool>,
}

impl Default for ModelSettings {
    fn default() -> Self {
        Self {
            ctx_size: 8192,
            kv_index: 1,
            spec_index: 0,
            draft_model: String::new(),
            draft_tokens: 4,
            ngram_match: 0,
            ngram_max: 0,
            ngram_min: 0,
            parallel: 1,
            batch_size: 512,
            ubatch_size: 128,
            split_mode: GpuSplitMode::Layer,
            vision: false,
            temperature: 0.7,
            top_p: 0.95,
            top_k: 20,
            min_p: 0.0,
            repeat_penalty: 1.0,
            presence_penalty: 0.0,
            max_tokens: -1,
            seed: -1,
            evaluation: None,
            repeatable: false,
            orchestra: None,
            ctx_checkpoints: 32,
            cache_ram: 8192,
            cache_prompt: true,
            image_min_tokens: 0,
            image_max_tokens: 0,
            no_context_shift: false,
            mmproj_cpu: false,
            reasoning_budget: -1,
            reasoning_message: String::new(),
            chat_template: String::new(),
            loop_adapter: String::new(),
            engine: String::new(),
            // mmap keeps the model in the file cache.
            load_index: 1,
            autumn_load_mode: AUTUMN_LOAD_MODES[0].to_string(),
            extra_args: String::new(),
            // The arguments of this program go out unless the user reports otherwise.
            send_default_args: true,
            table_offload: TABLE_OFFLOAD[0].to_string(),
            strata_table_offload: STRATA_TABLE_OFFLOAD[0].to_string(),
            autumn_table_offload: AUTUMN_TABLE_OFFLOAD[0].to_string(),
            vram_budget: 90.0,
            gpu_enabled: Vec::new(),
        }
    }
}

impl ModelSettings {
    // Merge a GPU list of a different length into the stored one.
    pub fn resize_gpus(&mut self, count: usize) {
        self.gpu_enabled.resize(count, true);
    }
}

// All program settings.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    // Directory that holds the llama-server binary, for a llama.cpp of the user's own.
    pub llama_dir: String,
    // Which llama.cpp is run: "managed" is the one this program installs, "custom" the one in
    // the directory above. Empty means custom when llama-server is in that directory and
    // managed otherwise, which keeps settings from before there was a choice as they were.
    #[serde(default)]
    pub llama_source: String,
    // The build that is installed: "cuda", "rocm", "vulkan" or "cpu". Empty or "auto" picks the
    // one that fits the computer.
    #[serde(default)]
    pub llama_backend: String,
    // Install a newer llama.cpp when the program starts and one is out.
    #[serde(default = "on_by_default")]
    pub llama_auto_update: bool,
    // The context size a model is given when it has no settings of its own yet: the one the user
    // chose on the welcome screen. 0 is the size of the program (`ModelSettings::default`), and so
    // is anything under the least a model can be given.
    #[serde(default)]
    pub default_ctx_size: u32,
    // Where Strata keeps what it prepares from a model. Empty means its own folder.
    #[serde(default)]
    pub strata_data_dir: String,
    // A clone of the Autumn Engine repository (github.com/frostyautumnleaf/autumn-engine), which
    // the engine is compiled from. The repository is private, so the program never fetches it:
    // the user clones it and names the folder here. Offered only when the program is started
    // with --autumnengine (see autumn.rs). Empty names none.
    #[serde(default)]
    pub autumn_engine_dir: String,
    // Directory that holds the model files.
    pub models_dir: String,
    // The embedding model that counts the words of the sources of retrieval, and its
    // quantization. The words are the ones the catalog in `src/embed.rs` knows; a word that
    // names nothing is read as the model of the program at the biggest quantization. Nothing is
    // downloaded by these settings alone: the model arrives when the Install button is pressed.
    #[serde(default = "default_embedding_model")]
    pub embedding_model: String,
    #[serde(default = "default_embedding_quant")]
    pub embedding_quant: String,
    // The vision projector of the embedding model, or `none` when the contents of a picture are
    // not wanted. A projector that is in the folder anyway is used, whatever is written here.
    #[serde(default = "default_embedding_mmproj")]
    pub embedding_mmproj: String,
    // How the server of the counting is run. On by default, the toggle keeps the counting on the
    // cores of the computer, so a search of the sources never takes the card the answers come
    // from. The three numbers are the batch of tokens counted at once, the threads the counting
    // may use - zero leaves the choice to llama.cpp - and the length of one ask in tokens. Each
    // is taken back into its bounds when the file is read; see `crate::embed::Run`.
    #[serde(default = "default_embedding_cpu_only")]
    pub embedding_cpu_only: bool,
    #[serde(default = "default_embedding_batch")]
    pub embedding_batch: u32,
    #[serde(default = "default_embedding_threads")]
    pub embedding_threads: u32,
    #[serde(default = "default_embedding_ctx")]
    pub embedding_ctx: u32,
    // Directory that holds the repositories. Empty means the default place.
    pub repositories_dir: String,
    // Another place for the settings, the conversations, the logs and the records of this
    // program. Empty means the usual place: the `autumn_natter` folder of the program data of
    // the operating system, or the folder `--data-dir` named.
    //
    // The text cannot be in the settings file alone, for the program must know where to look
    // before it can read a setting. The place is therefore kept in a marker file that always is
    // in the usual place: see `mark_file`. The folder must remain already - a word that names
    // no folder is no place - and nothing is moved: the program reads from the new place when
    // it starts again, and until then from the place it is reading from.
    #[serde(default)]
    pub data_dir: String,
    // Another place for the contexts the model has processed: the read conversation of each
    // chat, which llama-server writes and reads back. Empty means the `contexts` folder inside
    // the data folder. The folder is created when it is requested. Nothing is moved here
    // either: a conversation that is in the old place is read no more, and the chat is then
    // read through again from its first word.
    #[serde(default)]
    pub contexts_dir: String,
    // The theme the pages are drawn in: one of the words of `THEMES`. An
    // empty word markers a settings file written before there were three themes, and the switch
    // below answers for it.
    #[serde(default)]
    pub theme: String,
    // True when the theme is drawn in its pixel-art form: the colours of the theme above, with
    // all of the interface rebuilt out of squares - no rounded corner, no blur and no gradient.
    // It belongs to the theme rather than to a chat, so every theme has a standard and a
    // pixel-art form.
    #[serde(default)]
    pub theme_pixel: bool,
    // Draw the top and side bars with the page background instead of the raised surface.
    #[serde(default)]
    pub bars_match_background: bool,
    // True when this file was written by a program that knows the four themes. A file without
    // the word holds `corporate` for the ladder of grey, which now answers to `silver`: the
    // near-black theme took the older name. The marker is placed on when the settings are read,
    // and the file is written again, so the two are never mixed up again after that.
    #[serde(default)]
    pub skins_v2: bool,
    // The switch of the two themes that was before the third. It is kept in step with the theme
    // above, so that a settings file of this program can still be read by a program written
    // when there were two.
    pub dark_mode: bool,
    #[serde(default = "default_remote_port")]
    pub remote_port: u16,
    pub upnp_enabled: bool,
    // Model the user selected last.
    pub model_id: String,
    // Per model settings. The key is the full model path.
    pub model_settings: BTreeMap<String, ModelSettings>,
    // The presets of the settings of a model: named forms of all of those settings, which the
    // Model tab of the settings panel keeps for the user. A preset is tied to no model, for it
    // is one way of setting a model up rather than the setting of one model -- a chat of long
    // answers on the big card, say, or a chat that never shifts the context. The text is all of
    // the settings of a model, and are in the same format, so a preset and a model are
    // distinguished by the name alone.
    #[serde(default)]
    pub model_presets: BTreeMap<String, ModelSettings>,
    // Chatting. How the chat of the window shows the parts of an answer. Fold a thinking panel
    // up while the thinking of the model arrives.
    #[serde(default = "on_by_default")]
    pub chat_collapse_thinking: bool,
    // Let a thinking panel grow with its text instead of stopping at a height the user moves
    // in. Off, every thinking panel keeps the fixed height it always had.
    #[serde(default = "on_by_default")]
    pub chat_grow_thinking: bool,
    // Let a tool block that the model calls while thinking are inside the thinking panel of
    // that turn, instead of under it.
    #[serde(default = "on_by_default")]
    pub chat_tools_in_thinking: bool,
    // Fold a tool panel up while its command runs.
    #[serde(default = "on_by_default")]
    pub chat_collapse_tools: bool,
    // Make the model say what each terminal command does, in a `reason_summary` that heads the
    // block of the command. See `crate::reason`.
    #[serde(default = "on_by_default")]
    pub chat_reason_summary: bool,
    // The blocker of advertisements and trackers of the browser, with the filter lists of uBlock Origin. See `crate::adblock`.
    #[serde(default = "on_by_default")]
    pub browser_adblock: bool,
    // How a long result of a tool is truncated: `characters`, to a limit of characters that
    // shows its start, middle and end, or `tokenizer`, only when the model's tokenizer counts
    // that it does not fit.
    #[serde(default = "truncate_by_characters")]
    pub chat_truncation: String,
    #[serde(default = "truncation_chars")]
    pub chat_truncation_chars: u32,
    // Tell the model the day and the clock time of this computer once, in a message of the role
    // `system` at the start of the conversation. The line is not shown in the chat.
    #[serde(default = "on_by_default")]
    pub chat_date_new_chat: bool,
    // Give the text of a block of code the colours of their type.
    #[serde(default = "on_by_default")]
    pub chat_highlight: bool,
    // Let the markers of boldness mean boldness: a word held between two markers is written in
    // the heavier form of the letters. Turned off, the markers are read as part of the text of
    // the answer, as they were before.
    #[serde(default = "on_by_default")]
    pub chat_bold_markdown: bool,
    // Let the colours the model requests remain as colours: a run of text held between
    // `<green>` and `</green>`, or between the markers of the three other colours, is shown in
    // that colour. Turned off, the text is shown with no colour of their own. The markers are
    // taken out of the conversation that goes back to the model only while this is on, for the
    // page cannot paint what it no longer reads.
    #[serde(default = "on_by_default")]
    pub chat_colour_text: bool,
    // Let the model link the files it names: a link of markdown with the full path of a file is
    // drawn as a link, and a press opens the file in the general sidebar. The model is told that it
    // can, and where the working directory of the chat is. Turned off, the model is told nothing,
    // and such a link is drawn as the words and the path.
    #[serde(default = "on_by_default")]
    pub chat_file_links: bool,
    // Start Strata and Autumn Engine so that the Live weights window can look into the loaded
    // model and change it while it runs (`src/live`). Off, the engines are started without the
    // key and have no such door at all.
    #[serde(default)]
    pub live_weights: bool,
    // While live weights is on, ask Strata for repeatable answers. Its experiments need them, and
    // they cost speed on a card that does not hold the whole model.
    #[serde(default = "on_by_default")]
    pub live_repeatable: bool,
    // Read the chat as one piece of writing. The panels of the thoughts and of the calls then
    // are on the chat itself: no ground of their own, no line about them, and no rule of colour
    // down the left edge of a thought. The marker that opens a panel is beside its heading, for
    // with nothing drawn about a panel the far right of its header is far from the text.
    #[serde(default)]
    pub chat_seamless: bool,
    // How the work of the model is shown. "plain" is the chat as it has always was: the
    // thoughts in their panels and every call in a block of its own. "corporate" shows none of
    // that: one block means an answer, its header saying what the model is at, and the model
    // writes the summary of its work into that block with a tool of its own that no switch of
    // the user can remove. The other ways of laying the chat out have nothing to say when this
    // one remains, so the settings of them go grey over it.
    #[serde(default = "plain_display")]
    pub chat_display: String,
    // What the user set in the window "Computer use".
    #[serde(default)]
    pub computer: crate::computer::settings::Settings,
    // True once the screen the program puts up when it is started for the very first time has
    // been removed through. A set of settings written by the program is with false, so the
    // screen remains; a set of settings that came from a file of a program that had no such
    // screen is with true, for the user of it has chosen their way long before.
    #[serde(default = "welcomed_before")]
    pub welcomed: bool,
    // How many times an answer is asked over when the model came to its own end without a word,
    // a call or an error. A model that thought a while and then stopped has stated nothing of
    // the work it was given, and the same ask a second time very nearly always brings the text
    // back. 0 leaves a silence alone.
    #[serde(default = "silence_retries")]
    pub chat_silent_retries: i64,
    // The model is told to end every reply that makes no tool call with a marker (`engine::END_MARKER`), and a turn that
    // stops with words, no call and no marker is taken for an interruption: the model is asked to continue. On in a new
    // set of settings.
    #[serde(default = "on_by_default")]
    pub chat_end_marker: bool,
    // Show the heading over the chat: the message whose answer is being read, the steps to the
    // one before it and the one after, and a list of all the messages of the user to search. The
    // name is from the line of dashes that was there before, so a setting saved then still holds.
    #[serde(default = "on_by_default")]
    pub chat_userline: bool,
    // Draw the background of the chat as a faint grid of hairlines instead of as a solid colour.
    // The grid is the plain form of the background - the pixel-art appearance has its own check
    // of squares - and it is drawn in the colours of the theme, so it is legible in every skin
    // and never fights the rain, the leaves or the digits the cursor uncovers. Now and then one
    // line of the grid goes into a slow wavy oscillation and comes back to straight again, at a
    // place and a time drawn at random. All of it is on the screen: nothing of a chat is stored
    // the different for the grid, and a chat that is asked to stay still shows the grid with no
    // movement in it at all.
    #[serde(default = "on_by_default")]
    pub chat_grid: bool,
    // What falls behind the text of a chat: "none", or "leaves" for autumn leaves drawn from
    // the leaf of the program icon, which fall only while a model is answering. The leaves are
    // drawn by the page, and they never catch the pointer.
    #[serde(default = "default_background")]
    pub chat_background: String,
    // Whether the pixelated rain splashes where it meets the chat composer box and the blocks
    // of the chat. It is under the rain: with no rain falling there is nothing to splash. The
    // splashes are placed anew each time, so the same spot is never splashed twice over.
    #[serde(default = "on_by_default")]
    pub chat_rain_splash: bool,
    // Whether the cursor uncovers a field of random digits in the background of the chat. The
    // digits stand in rows and columns, in the colour of the leaf mark, and the soft round aura
    // about the pointer reveals them for as long as the pointer rests there: the edge of the
    // aura is feathered, so the digits come in with no line drawn anywhere, and it breathes
    // while the pointer stands still. All of it is on the screen, and nothing is stored.
    // The field is off until the user asks for it.
    #[serde(default = "off_by_default")]
    pub chat_cursor_digits: bool,
    // Show a message you sent with a little movement: its words leave the box to the right, and the
    // message opens at its place in the chat. The movement is only on the screen. Nothing about the
    // sending waits for it, and with this off the message is there at once.
    #[serde(default = "on_by_default")]
    pub chat_send_anim: bool,
    // Tell in plain words what the model reads before an answer, in place of the twig that grows
    // where the answer will appear.
    #[serde(default = "off_by_default")]
    pub chat_simple_reading: bool,
    // Keep the conversation of a chat that the model has worked its way through in a file of
    // the program, so the chat does not have to be read through again when it returns: after
    // another chat took the model, or after the program was shut down and started again. What
    // is in the file is what the model understood of the conversation, and not the conversation
    // itself -- that is where it always was -- so the file is only ever a saving of the
    // reading, and it may be deleted whenever the user likes.
    #[serde(default = "on_by_default")]
    pub chat_context_files: bool,
    // Write the saved context files in the compressed form described in `src/contexts.rs`: the
    // attention cache of the model is held as 16-bit numbers instead of plain text, which costs
    // a little of the reading for a great deal less space on the disk. Off by default, so
    // the files are in the form they have always was in until a user requests the other one.
    // Turning the switch off again leaves the files that were already written compressed --
    // they are still read -- and new ones go back to the plain form.
    #[serde(default)]
    pub chat_context_compression: bool,
    // How many terminal commands one answer may run. -1 leaves no limit, so a model may run a
    // command as often as it wants inside one answer.
    #[serde(default = "no_limit")]
    pub chat_max_tool_steps: i64,
    // How long one call of a tool is given to return within, in seconds. A call that is still
    // running when its time is removed is stopped, and the model is informed that it ran out of
    // time; a command that is stopped leaves behind everything it had printed. Nothing at all
    // gives a call no time to return within, which is the same as not having the feature at
    // all.
    #[serde(default = "default_tool_seconds")]
    pub chat_tool_timeout: u32,
    // How many round trips one answer may take in all: a round trip is one turn of the model,
    // and one more follows every command it requests. -1 leaves no limit, so an answer ends
    // only when the model stops by itself.
    #[serde(default = "no_limit")]
    pub chat_max_answer_steps: i64,
    // A paste of more than this many characters into the chat composer becomes a file
    // attachment instead of text in the box. 100 is the least, so a paste of a word or two
    // always stays a paste.
    #[serde(default = "default_pasted_text_char_limit")]
    pub pasted_text_char_limit: u32,
    // How wide the chat may be, in pixels. The width the chat always had is the least it can be
    // set to. The page keeps the chat within 80 per cent of the width of the window.
    #[serde(default = "default_chat_width")]
    pub chat_width: u32,
    // How long the model waits for an answer to a question it put to the user. When the time is
    // removed the user is asked no more, the model is informed that the user did not answer,
    // and it is left to go on as well as it can.
    #[serde(default = "default_ask_seconds")]
    pub ask_seconds: u32,
    // The same for a question the model flagged as one it cannot go on without. Nothing at all,
    // which is the default, waits until the user answers: a model that was set to ask only when
    // it must should not have its question removed for a user who stepped away from the
    // computer.
    #[serde(default)]
    pub ask_critical_seconds: u32,
    // Compaction. Either "off", which leaves the chat alone until the space is removed, or
    // "handoff", which asks the model for a handoff summary before the space is removed. A new
    // set of settings is on the handoff summary.
    #[serde(default = "default_compaction")]
    pub chat_compaction: String,
    // Which way the summarisation is set going: "percent" for a share of the size of the
    // context, "tokens" for the least space that must be left over.
    #[serde(default = "default_compact_by")]
    pub chat_compact_by: String,
    // The share of the size of the context at which the summary is requested.
    #[serde(default = "default_compact_percent")]
    pub chat_compact_percent: u32,
    // The least space that must be left over, in tokens. When the space left is this small or
    // smaller, the summary is requested.
    #[serde(default = "default_compact_reserve")]
    pub chat_compact_reserve: u32,
    // The last part of the conversation before the summary was asked for goes through the summarisation as it was
    // written, above the summary, so the model that goes on has the end of the work in front of it. Only with the
    // handoff summary on. Off in a new set of settings.
    #[serde(default)]
    pub chat_compact_carry: bool,
    // How much of it: this share of the context when the summarisation is set going at a share, and ...
    #[serde(default = "default_carry_percent")]
    pub chat_compact_carry_percent: u32,
    // ... this many tokens when it is set going at a number of tokens.
    #[serde(default = "default_carry_tokens")]
    pub chat_compact_carry_tokens: u32,
    // The carried part holds the calls of the tools and leaves their results out. On in a new set of settings.
    #[serde(default = "on_by_default")]
    pub chat_compact_carry_skip_results: bool,
    // When the players of an orchestration are summarised, which is set apart from the other chats: the context of a player is
    // the size the user gave the command, and often far smaller. "percent" for a share of that context, "tokens" for the least
    // space that must be left over in it. Only with the handoff summary on. See `crate::orchestra`.
    #[serde(default = "default_compact_by")]
    pub chat_players_compact_by: String,
    #[serde(default = "default_compact_percent")]
    pub chat_players_compact_percent: u32,
    // Not under the name `chat_players_compact_tokens`, which settings of before hold: that was the number of tokens a player
    // came to, and read as space to keep free it would summarise a player far too early.
    #[serde(default = "default_players_reserve")]
    pub chat_players_compact_reserve: u32,
    // The prompt that is sent to the model when it is requested the handoff summary. No longer
    // than GREATEST_HANDOFF_PROMPT characters.
    #[serde(default = "default_handoff_prompt")]
    pub chat_compact_prompt: String,
    // The prompt of the second ask: the one that is created when the first ran to the end of
    // the space. It leans towards a short summary, so the text come to an end. No longer
    // than GREATEST_HANDOFF_PROMPT characters.
    #[serde(default = "default_handoff_prompt_short")]
    pub chat_compact_prompt_short: String,
    // The text the user writes for the model to build on: the system prompt of the chat. Empty
    // gives no prompt of the user, and the chat then reads only the text of the program and the
    // flagged pre-written prompts. No longer than GREATEST_SYSTEM_PROMPT characters.
    #[serde(default)]
    pub chat_system_prompt: String,
    // The pre-written prompts the user put a marker on, by their ids. They are in front of the
    // text of the user, in the order of the table. A set of settings written before this was
    // reads with no marker at all.
    #[serde(default)]
    pub chat_system_prompts_on: Vec<String>,
    // Show the summaries in the heading over the chat. The name is from the line that was at the
    // right of the chat before, so a setting saved then still holds.
    #[serde(default = "on_by_default")]
    pub chat_timeline: bool,
    // The servers of the user's own, spoken to over MCP. They stand here and
    // not in a directory of their own, for the settings panel writes the whole list again
    // whenever one of them moves. A set of settings written before this was reads with no
    // server at all.
    #[serde(default)]
    pub mcp_servers: Vec<crate::mcp::Server>,
}

// The compaction of a new set of settings.
fn default_compaction() -> String {
    String::from(COMPACTION_HANDOFF)
}

// No background of its own.
fn default_background() -> String {
    String::from(BACKGROUND_NONE)
}

// Which way a new set of settings sets the summarisation going.
fn default_compact_by() -> String {
    String::from(COMPACT_BY_PERCENT)
}

// The compaction of a word the window sent. A word that is neither of the two gives the handoff
// summary, which is what a new set of settings is on.
pub fn sanitize_compaction(value: &str) -> String {
    match value.trim() {
        COMPACTION_OFF => String::from(COMPACTION_OFF),
        _ => String::from(COMPACTION_HANDOFF),
    }
}

// The background of a chat, from the word the window sent. Only the names the page can draw are
// kept: a word from an older window, or one the page cannot draw, leaves the chat on the
// background it always had.
pub fn sanitize_background(value: &str) -> String {
    match value.trim().to_ascii_lowercase().as_str() {
        BACKGROUND_LEAVES => String::from(BACKGROUND_LEAVES),
        BACKGROUND_RAIN => String::from(BACKGROUND_RAIN),
        _ => String::from(BACKGROUND_NONE),
    }
}

// The system prompt of the user as the settings keep it. The text is cut to
// GREATEST_SYSTEM_PROMPT characters, and the space at either end is taken off: a prompt of
// nothing but spaces is no prompt, and the chat then reads as if the box was empty.
pub fn sanitize_system_prompt(value: &str) -> String {
    let words = value.trim();
    if words.chars().count() <= GREATEST_SYSTEM_PROMPT {
        return String::from(words);
    }
    words.chars().take(GREATEST_SYSTEM_PROMPT).collect()
}

// The markers on the pre-written prompts as the settings keep them. Only ids of prompts the
// program knows are kept, each once, and in the order of the table and not the order the window
// sent: the text go in front of the conversation in one order whatever the page sent.
pub fn sanitize_prompt_ids(values: &[String]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for p in crate::prompts::lines() {
        let id = p["id"].as_str().unwrap_or("");
        if values.iter().any(|v| v == id) {
            kept.push(String::from(id));
        }
    }
    kept
}

// The way of setting the summarisation going. A word that is neither of the two gives the share
// of the space, which is what a new set of settings is on.
pub fn sanitize_compact_by(value: &str) -> String {
    match value.trim() {
        COMPACT_BY_TOKENS => String::from(COMPACT_BY_TOKENS),
        _ => String::from(COMPACT_BY_PERCENT),
    }
}

// The share of the size of the context. One per cent is the least, so a setting of zero does
// not request a summary on every message; a hundred per cent requests one when the space is
// full.
pub fn sanitize_compact_percent(value: i64) -> u32 {
    value.clamp(1, 100) as u32
}

// The least space that must be left over. One token is the least, and a number over a million
// is a mistake rather than a setting.
pub fn sanitize_compact_reserve(value: i64) -> u32 {
    value.clamp(1, 1_000_000) as u32
}

// The share of the context that is carried through a summarisation: a few per cent at the most.
pub fn sanitize_carry_percent(value: i64) -> u32 {
    value.clamp(1, 50) as u32
}

// The carried part in tokens: a number of tokens that means something, and not one that is the whole of a window.
pub fn sanitize_carry_tokens(value: i64) -> u32 {
    value.clamp(256, 200_000) as u32
}

// How many tokens of the end of the conversation go through a summarisation, for a window of `total` tokens. Nothing
// when the carrying is off, the summarisation is off, or the size of the window is not known.
pub fn carry_budget(cfg: &Config, total: u64) -> u64 {
    if !cfg.chat_compact_carry || sanitize_compaction(&cfg.chat_compaction) != COMPACTION_HANDOFF || total == 0 {
        return 0;
    }
    let wanted = if sanitize_compact_by(&cfg.chat_compact_by) == COMPACT_BY_TOKENS {
        u64::from(sanitize_carry_tokens(i64::from(cfg.chat_compact_carry_tokens)))
    } else {
        total * u64::from(sanitize_carry_percent(i64::from(cfg.chat_compact_carry_percent))) / 100
    };
    // Never more than a quarter of the window, so a small window is not filled by what goes through the summary.
    wanted.min(total / 4)
}

// The handoff prompt, kept inside the ceiling of its length. A field left empty gives the
// prompt of the program again, for a chat without a prompt would ask the model for nothing at
// all. The greatest length of the name of a preset, in characters. The name is read from a
// field of the settings panel and shown again in the menu of the presets, where a name longer
// than a line of the menu reads worse than the short one it was cut to.
pub const GREATEST_PRESET_NAME: usize = 60;

// The ten themes the pages can be drawn in. `light` is the pale ground the program is cut for,
// `dark` the same colours on a nearly black background, `silver` grey and white and the shades
// between them alone, `corporate` a nearly black background drawn in the same neutral ladder -
// the colours of the program are put away in those two as they are not elsewhere - and `neon` a
// night of blue-black with the hairlines lit. All of them has a second form drawn out of squares,
// was on by `Config::theme_pixel`.
pub const THEME_LIGHT: &str = "light";
pub const THEME_DARK: &str = "dark";
pub const THEME_SILVER: &str = "silver";
pub const THEME_CORPORATE: &str = "corporate";
pub const THEME_NEON: &str = "neon";
// The flat five: nearly black, without an accent colour, the work of the model as plain rows.
// `quiet` is the plainest, `terminal` compact with rows of fixed width, `panels` boxes each
// stretch of work, `bark` is warm with every step on a line, and `ledger` is ruled.
pub const THEME_QUIET: &str = "quiet";
pub const THEME_TERMINAL: &str = "terminal";
pub const THEME_PANELS: &str = "panels";
pub const THEME_BARK: &str = "bark";
pub const THEME_LEDGER: &str = "ledger";

// The skin a set of settings opens in when the user has chosen none: Bark, the warm dark one,
// for a pale page sent into a dark room costs the eye more than the other way about. It is the
// skin of a first run only - the word is written into the settings with the first save, and a
// theme the user chose is kept through every later read of them. It says nothing of the skin a
// settings file falls back to when its word of a theme is none of the ten: that remains the pale
// one, see `theme_word`.
pub const THEME_DEFAULT: &str = THEME_BARK;

// The text of the ten themes, in the order the settings panel and the marker of the browser
// page step through them.
pub const THEMES: [&str; 10] = [
    THEME_LIGHT,
    THEME_DARK,
    THEME_SILVER,
    THEME_CORPORATE,
    THEME_NEON,
    THEME_QUIET,
    THEME_TERMINAL,
    THEME_PANELS,
    THEME_BARK,
    THEME_LEDGER,
];

// The word of a theme. A word that is none of the ten answers as the pale theme, which is the
// skin the pages are drawn in when nothing of a theme is written down. An empty word is the
// marker of a settings file written before there were four themes, and the switch of the two
// that such a file holds answers for it - so a file of the two-theme program that was on the
// pale skin does not open dark, and does not change the answer a new set of settings gives
// either, which is `config::THEME_DEFAULT`.
pub fn theme_word(value: &str, dark: bool) -> String {
    match value {
        THEME_DARK => THEME_DARK,
        THEME_SILVER => THEME_SILVER,
        THEME_CORPORATE => THEME_CORPORATE,
        THEME_NEON => THEME_NEON,
        THEME_QUIET => THEME_QUIET,
        THEME_TERMINAL => THEME_TERMINAL,
        THEME_PANELS => THEME_PANELS,
        THEME_BARK => THEME_BARK,
        THEME_LEDGER => THEME_LEDGER,
        "" if dark => THEME_DARK,
        _ => THEME_LIGHT,
    }
    .to_string()
}

// The name a preset is kept under: the text the user wrote, with the space off the ends and the
// space inside made even, and cut to the length the menu holds. A name of nothing at all
// returns as nothing, which is how the caller learns that there was no name there to keep.
pub fn sanitize_preset_name(given: &str) -> String {
    let words = given.split_whitespace().collect::<Vec<_>>().join(" ");
    words.chars().take(GREATEST_PRESET_NAME).collect()
}

pub fn sanitize_handoff_prompt(value: &str) -> String {
    let text = value.trim();
    if text.is_empty() {
        return String::from(DEFAULT_HANDOFF_PROMPT);
    }
    if text.chars().count() <= GREATEST_HANDOFF_PROMPT {
        return text.to_string();
    }
    text.chars().take(GREATEST_HANDOFF_PROMPT).collect()
}

// The prompt of the second ask, kept inside the same ceiling. A field left empty gives the
// short prompt of the program again.
pub fn sanitize_handoff_prompt_short(value: &str) -> String {
    let text = value.trim();
    if text.is_empty() {
        return String::from(DEFAULT_HANDOFF_PROMPT_SHORT);
    }
    if text.chars().count() <= GREATEST_HANDOFF_PROMPT {
        return text.to_string();
    }
    text.chars().take(GREATEST_HANDOFF_PROMPT).collect()
}

// Whether the conversation of a chat has reached the point the settings set for the handoff
// summary. `used` is the space the conversation takes and `total` the space the server
// gives. The rule is here and nowhere else, so the field of the window and the check of the
// worker cannot drift apart.
pub fn compaction_wanted(cfg: &Config, used: u64, total: u64) -> bool {
    // Nothing is known of the space, so nothing can be stated about running out.
    if total == 0 {
        return false;
    }
    used >= compaction_room(cfg, total)
}

// Where the limit set for the handoff summary remains, in the text of the conversation: the
// least space that `compaction_wanted` answers as past the limit. It is requested by an item
// that is paid for out of the space the summarisation makes -- the report of a call that
// was stopped where the model wrote it -- which has to be measured against the limit and not
// against all of the window, for a conversation that remains past the limit is stopped at the
// first word of the answer. With the summarisation switched off, or with nothing known of the
// directory, no limit is set, and the greatest number is given: all of the space is then free.
pub fn compaction_room(cfg: &Config, total: u64) -> u64 {
    compaction_room_of(cfg, total, false)
}

// The same limit for one chat. A player of an orchestration goes by the settings of the players,
// and by the same rule as every other chat.
pub fn compaction_room_of(cfg: &Config, total: u64, player: bool) -> u64 {
    if sanitize_compaction(&cfg.chat_compaction) != COMPACTION_HANDOFF || total == 0 {
        return u64::MAX;
    }
    let (by, percent, reserve) = if player {
        (&cfg.chat_players_compact_by, cfg.chat_players_compact_percent, cfg.chat_players_compact_reserve)
    } else {
        (&cfg.chat_compact_by, cfg.chat_compact_percent, cfg.chat_compact_reserve)
    };
    if sanitize_compact_by(by) == COMPACT_BY_TOKENS {
        return total.saturating_sub(u64::from(reserve.max(1)));
    }
    // The least number that is past the share, so the rule answers the same way as the
    // multiplication it is beside.
    (total * u64::from(percent.clamp(1, 100))).div_ceil(100)
}

// Where the summarisation of the handoff begins, in the text of the conversation, for the line
// of it on the context meter. Nothing returns when the summarisation is switched off, or when
// nothing is known of the space, or when the place it begins at is beyond all of the
// space: there is then nothing to marker.
pub fn compaction_mark(cfg: &Config, total: u64, player: bool) -> Option<u64> {
    let room = compaction_room_of(cfg, total, player);
    if room == u64::MAX || room == 0 || room >= total {
        return None;
    }
    Some(room)
}

// The least a paste limit may be set to. Smaller numbers are lifted to it.
pub const LEAST_PASTE_LIMIT: u32 = 100;

// The most a paste limit may be set to, so one paste cannot request a file of more than a
// million characters.
pub const GREATEST_PASTE_LIMIT: u32 = 1_000_000;

// The place a paste of text turns into a file, in characters.
fn default_pasted_text_char_limit() -> u32 {
    6000
}

// The short wait of a question the model put to the user. Thirty seconds is long enough to read
// the question, weigh it and answer it, and short enough that a user who has removed away is
// not waited for while the model sits on its question.
fn default_ask_seconds() -> u32 {
    30
}

// The longest wait either type of question may be set to. A day of waiting is already all of a
// working day, and a wait longer than that is an error in the setting rather than a wish of the
// model.
pub const GREATEST_ASK_SECONDS: u32 = 24 * 60 * 60;

// Keep the paste limit inside the two bounds above.
pub fn sanitize_pasted_text_limit(value: u32) -> u32 {
    value.clamp(LEAST_PASTE_LIMIT, GREATEST_PASTE_LIMIT)
}

// The width the chat always had, and the least it can be set to. A chat no narrower than this
// is as readable as the chat always was.
pub const LEAST_CHAT_WIDTH: u32 = 780;

// The most the field of the window may hold, in pixels. The page keeps the chat within 80 per
// cent of the window as well, so a number above the width of the window is answered with the
// space the window has.
pub const GREATEST_CHAT_WIDTH: u32 = 4000;

// The width of the chat of the program, which is the least of it too.
fn default_chat_width() -> u32 {
    LEAST_CHAT_WIDTH
}

// Keep the width of the chat inside the two bounds above.
pub fn sanitize_chat_width(value: u32) -> u32 {
    value.clamp(LEAST_CHAT_WIDTH, GREATEST_CHAT_WIDTH)
}

// A number of steps with no ceiling. The Chatting settings hold -1 for it, and llama.cpp uses
// the same number for "as much as the model can think of".
fn no_limit() -> i64 {
    -1
}

// How many times an answer is asked over when the model came to its own end without a word, a
// call or an error in its own.
fn silence_retries() -> i64 {
    2
}

// The chat is shown as it has always been shown: the thoughts in their panels, and every call
// the model made in a block of its own.
pub const PLAIN_DISPLAY: &str = "plain";

// The chat is shown the corporate way: the thoughts and the calls are hidden whole, and one
// block means an answer, its header saying what the model is at and its body holding the
// summary of the work, which the model writes itself.
pub const CORPORATE_DISPLAY: &str = "corporate";

fn plain_display() -> String {
    String::from(PLAIN_DISPLAY)
}

// The settings of a program that has been started before this screen was.
fn welcomed_before() -> bool {
    true
}

// True when the settings request the corporate way of showing the work of the model. Any other
// word, and a word that is no word at all, is the plain way.
pub fn display_is_corporate(display: &str) -> bool {
    display == CORPORATE_DISPLAY
}

impl Default for Config {
    fn default() -> Self {
        Self {
            llama_dir: default_llama_dir(),
            llama_source: String::new(),
            llama_backend: String::new(),
            llama_auto_update: true,
            default_ctx_size: 0,
            strata_data_dir: String::new(),
            autumn_engine_dir: String::new(),
            models_dir: paths().models.display().to_string(),
            embedding_model: default_embedding_model(),
            embedding_quant: default_embedding_quant(),
            embedding_mmproj: default_embedding_mmproj(),
            embedding_cpu_only: default_embedding_cpu_only(),
            embedding_batch: default_embedding_batch(),
            embedding_threads: default_embedding_threads(),
            embedding_ctx: default_embedding_ctx(),
            repositories_dir: String::new(),
            // Both folders answer for themselves when the settings say nothing: the usual place
            // for the files of the program, and the `contexts` folder inside it for the
            // conversations of the model.
            data_dir: String::new(),
            contexts_dir: String::new(),
            theme: THEME_DEFAULT.to_string(),
            theme_pixel: false,
            bars_match_background: false,
            skins_v2: true,
            // The switch of the two themes that was before the third is kept in step with the
            // skin above, so a settings file of this program is read as the same skin by a
            // program written when there were two.
            dark_mode: THEME_DEFAULT == THEME_DARK,
            remote_port: DEFAULT_REMOTE_PORT,
            upnp_enabled: false,
            model_id: String::new(),
            model_settings: BTreeMap::new(),
            model_presets: BTreeMap::new(),
            chat_collapse_thinking: true,
            chat_grow_thinking: true,
            chat_tools_in_thinking: true,
            chat_collapse_tools: true,
            chat_reason_summary: true,
            browser_adblock: true,
            chat_truncation: truncate_by_characters(),
            chat_truncation_chars: truncation_chars(),
            chat_date_new_chat: true,
            chat_highlight: true,
            chat_bold_markdown: true,
            chat_colour_text: true,
            chat_file_links: true,
            live_weights: false,
            live_repeatable: true,
            chat_seamless: false,
            chat_display: plain_display(),
            computer: Default::default(),
            welcomed: false,
            chat_silent_retries: 2,
            chat_end_marker: true,
            chat_userline: true,
            chat_grid: true,
            chat_background: String::from(BACKGROUND_NONE),
            chat_rain_splash: true,
            chat_cursor_digits: false,
            chat_send_anim: true,
            chat_simple_reading: false,
            chat_context_files: true,
            chat_context_compression: false,
            chat_max_tool_steps: -1,
            chat_tool_timeout: default_tool_seconds(),
            chat_max_answer_steps: -1,
            pasted_text_char_limit: default_pasted_text_char_limit(),
            chat_width: default_chat_width(),
            ask_seconds: default_ask_seconds(),
            ask_critical_seconds: 0,
            // The handoff summary is between the first message of the user and the end of the
            // space, so a chat can go on for ever.
            chat_compaction: default_compaction(),
            chat_compact_by: default_compact_by(),
            chat_compact_percent: default_compact_percent(),
            chat_compact_reserve: default_compact_reserve(),
            chat_compact_carry: false,
            chat_compact_carry_percent: default_carry_percent(),
            chat_compact_carry_tokens: default_carry_tokens(),
            chat_compact_carry_skip_results: true,
            chat_players_compact_by: default_compact_by(),
            chat_players_compact_percent: default_compact_percent(),
            chat_players_compact_reserve: default_players_reserve(),
            chat_compact_prompt: default_handoff_prompt(),
            chat_compact_prompt_short: default_handoff_prompt_short(),
            chat_system_prompt: String::new(),
            chat_system_prompts_on: Vec::new(),
            chat_timeline: true,
            // No server of the user's own is in a new set of settings.
            mcp_servers: Vec::new(),
        }
    }
}

impl Config {
    // Settings for one model. A missing entry gives the default settings.
    pub fn model(&self, id: &str) -> ModelSettings {
        self.model_settings.get(id).cloned().unwrap_or_else(|| {
            let mut fresh = ModelSettings::default();
            if self.default_ctx_size >= 256 {
                fresh.ctx_size = self.default_ctx_size;
            }
            fresh
        })
    }
}

// Places on disk that belong to this program.
pub struct Paths {
    // autumn_natter directory.
    pub data: PathBuf,
    // settings.json inside the data directory.
    pub settings_file: PathBuf,
    // Chats that belong to no repository.
    pub chats: PathBuf,
    // The chats of the repositories. They is here and not inside a repository, for a repository
    // is the space a terminal command works in, and it must not hold the conversations of
    // the model that works in it.
    pub repo_chats: PathBuf,
    // The record of every repository: its name, when it was created and last used, whether it
    // is pinned. These is here for the same reason the conversations do, and not in the
    // directory of the repository beside the work.
    pub repo_records: PathBuf,
    // The logs of llama-server, one file for every start of it, the ten newest of them. The
    // Logs tab of the settings panel reads them.
    pub logs: PathBuf,
    // The contexts the model has processed, one file for every chat that had the keeping of
    // them switched on. They is here, and not in the directory of a repository, for a model
    // that works in a repository must not read or write over what another chat left of itself.
    // llama-server is given this folder when it starts, and it writes the files into it by
    // name.
    pub contexts: PathBuf,
    // Default repositories directory.
    pub repositories: PathBuf,
    // Default models directory.
    pub models: PathBuf,
}

// Return the OS default place for program data. Linux: $XDG_CONFIG_HOME or ~/.config. Windows:
// %APPDATA%.
fn base_config_dir() -> PathBuf {
    if let Some(dir) = dirs::config_dir() {
        return dir;
    }
    // Fall back to a hidden directory in the home directory.
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    home.join(".config")
}

use std::sync::OnceLock;

// Set by --data-dir. The first call wins, and it wins over the marker file below: a command
// line is reported to the program that is in front of it.
static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

// The place named by the marker file, read once for a run. A folder is not moved from under a
// program that is remaining: the conversations of a chat, the log of a server and the settings
// must all are in the one place for all of a run, so the folder the settings name is read from
// when the program starts again.
static DATA_MARK: OnceLock<Option<PathBuf>> = OnceLock::new();

// The file that names another place for the files of the program.
const MARK_FILE_NAME: &str = "data-dir.txt";

// The settings of the program, inside the data folder.
const SETTINGS_FILE_NAME: &str = "settings.json";

// The usual place for the files of this program.
fn default_data_dir() -> PathBuf {
    base_config_dir().join(APP_DIR_NAME)
}

// Where the marker file remains. It always is in the usual place, whatever the settings say and
// wherever `--data-dir` sent the files, for it is what the program reads to know where else to
// look - and a place that named a place in turn would be a scan with no end.
pub fn mark_file() -> PathBuf {
    default_data_dir().join(MARK_FILE_NAME)
}

// The place named by a marker file, and nothing for a marker that names no folder that remains.
// An empty file, text of another program's own, a folder on a disk that is not there today: all
// of them are answered by the usual place, which is where a program that cannot find its files
// must go.
pub fn read_mark(place: &Path) -> Option<PathBuf> {
    let said = fs::read_to_string(place).ok()?;
    let said = said.trim();
    if said.is_empty() {
        return None;
    }
    let dir = PathBuf::from(said);
    dir.is_dir().then_some(dir)
}

// Remain the marker for the folder the settings name, or take the marker away when they name
// none. The folder must remain already, so a spelling mistake costs nothing: the text of the
// old marker is then kept where they were, which is the place the program is reading from. When
// a marker is kept a folder that holds no settings of its own, the current settings are copied
// there, so a program that starts again at the new place starts with the settings it had - the
// conversations, the logs and the records are moved by the user, and not here.
pub fn point_data_dir(cfg: &Config) -> std::io::Result<()> {
    point_data_dir_at(&mark_file(), &paths().settings_file, cfg)
}

// The same, with the place of the marker file and the current settings file given: the tests
// remain a marker in a directory of their own rather than in the program data of this computer.
pub fn point_data_dir_at(
    place: &Path,
    settings: &Path,
    cfg: &Config,
) -> std::io::Result<()> {
    let said = cfg.data_dir.trim();
    if said.is_empty() {
        return match fs::remove_file(place) {
            Ok(()) => Ok(()),
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(why) => Err(why),
        };
    }
    let dir = PathBuf::from(said);
    if !dir.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("{} is not a folder", dir.display()),
        ));
    }
    if read_mark(place).as_deref() != Some(dir.as_path()) {
        if let Some(parent) = place.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(place, format!("{}\n", dir.display()))?;
        let there = dir.join(SETTINGS_FILE_NAME);
        if settings != there && !there.is_file() && settings.is_file() {
            let _ = fs::copy(settings, &there);
        }
    }
    Ok(())
}

// The place named by the marker file of the usual place, read once for a run.
fn marked_data_dir() -> Option<PathBuf> {
    DATA_MARK.get_or_init(|| read_mark(&mark_file())).clone()
}

// The place the files of this program are in: the directory of `--data-dir`, the directory of
// the marker file, or the usual place, in that order.
fn data_root() -> PathBuf {
    if let Some(dir) = DATA_DIR.get() {
        return dir.clone();
    }
    // A test that names no folder works in the one of the tests, never in the one of the user, where
    // the log of a server it plays would push out a real one.
    if cfg!(test) {
        return PathBuf::from("uidata/engine-tests");
    }
    if let Some(dir) = marked_data_dir() {
        return dir;
    }
    default_data_dir()
}

// Read the paths of this program.
pub fn paths() -> Paths {
    let data = data_root();
    Paths {
        chats: data.join("chats"),
        repo_chats: data.join("repo_chats"),
        repo_records: data.join("repo_records"),
        logs: data.join("logs"),
        contexts: data.join("contexts"),
        repositories: data.join("repositories"),
        models: data.join("models"),
        settings_file: data.join(SETTINGS_FILE_NAME),
        data,
    }
}

// Point the data directory somewhere else. Only the start-up code calls this, and it calls it
// before any other code reads the paths.
pub fn set_data_dir(dir: PathBuf) {
    // A command in the sandbox starts in its own folder, where a relative path means another place.
    let _ = DATA_DIR.set(std::path::absolute(&dir).unwrap_or(dir));
}

// The tests that write through the data folder take turns through this one lock, so no test
// empties the directory of another while it works.
#[cfg(test)]
pub fn test_turn() -> std::sync::MutexGuard<'static, ()> {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    // A test that failed while it held the lock leaves it poisoned. The tests share nothing
    // else, so the lock is taken anyway: every test then reports its own error instead of an
    // error in the test before it.
    TURN.lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

// Create the data directory and the folders inside it. The directories of the conversations and
// of the records are not made here: that text is in `chats.db` now, and the folders were all of
// the keeping before. `src/migrate.rs` takes what is in them into the database and retires the
// folders.
pub fn ensure_dirs() -> std::io::Result<()> {
    let p = paths();
    fs::create_dir_all(&p.data)?;
    fs::create_dir_all(&p.logs)?;
    fs::create_dir_all(&p.contexts)?;
    fs::create_dir_all(&p.models)?;
    Ok(())
}

// Read settings.json. A missing file gives the default settings. The file is in the directory
// of the data of this place, so a run that points the program at another folder with
// `--data-dir` reads the settings of that folder, and the directories of the model and of
// llama.cpp follow it.
pub fn load() -> Config {
    let file = paths().settings_file;
    let mut cfg: Config = match fs::read_to_string(&file) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => Config::default(),
    };
    adopt_new_prompts(&mut cfg);
    // A settings file written before the directory of the data could be chosen holds no word of
    // one. The marker file that sent this run to its folder is that word, so it is placed in
    // the settings: the field of the settings panel then shows where the files really remain,
    // and a writing of the settings remains the marker again in the same place instead of
    // taking it away.
    if cfg.data_dir.trim().is_empty() {
        if let Some(dir) = marked_data_dir() {
            if dir != default_data_dir() {
                cfg.data_dir = dir.display().to_string();
            }
        }
    }
    // A settings file written before there were three themes holds no word of one. The switch
    // of the two that such a file holds answers for it, so a chat that was on the dark theme
    // does not start up pale.
    cfg.theme = theme_word(&cfg.theme, cfg.dark_mode);
    // A file written before the fourth theme holds `corporate` for the ladder of grey. That
    // theme is called `silver` now, and the older name belongs to the near-black one, so the
    // word is turned over once and the file is written again with the marker of the four themes
    // on it.
    if turn_the_skin_words(&mut cfg) {
        let _ = save(&cfg);
    }
    // A settings file that names an embedding model this program does not know, or a quantization
    // that is not in the list of one, is read as the model of the program rather than as nothing
    // at all: a search of the sources would otherwise fail with no word about why.
    cfg.embedding_model = crate::embed::sanitize_model(&cfg.embedding_model);
    cfg.embedding_quant = crate::embed::sanitize_quant(&cfg.embedding_model, &cfg.embedding_quant);
    cfg.embedding_mmproj = crate::embed::sanitize_mmproj(&cfg.embedding_model, &cfg.embedding_mmproj);
    // The running of the counting is taken back into its bounds in the same breath: a file that
    // says a batch of nine million, or a thread count of four thousand, is read as the bound
    // nearest to what was written rather than as a server that will not start.
    let run = crate::embed::Run::new(
        cfg.embedding_cpu_only,
        cfg.embedding_batch,
        cfg.embedding_threads,
        cfg.embedding_ctx,
    );
    cfg.embedding_batch = run.batch;
    cfg.embedding_threads = run.threads;
    cfg.embedding_ctx = run.ctx;
    cfg
}

// Rename the theme words of a settings file written before the four themes existed. True is
// returned when the file was changed, which is when it is worth writing again. A file that
// already holds the four-theme marker is skipped, so the word `corporate` chosen after the
// change keeps its new meaning.
fn turn_the_skin_words(cfg: &mut Config) -> bool {
    if cfg.skins_v2 {
        return false;
    }
    if cfg.theme == THEME_CORPORATE {
        cfg.theme = THEME_SILVER.to_string();
    }
    cfg.skins_v2 = true;
    true
}

// Write settings.json. Parent directories are created when needed.
pub fn save(cfg: &Config) -> std::io::Result<()> {
    let p = paths();
    fs::create_dir_all(&p.data)?;
    let text = serde_json::to_string_pretty(cfg).unwrap_or_else(|_| String::from("{}"));
    // Write to a second file first, then rename. A crash cannot leave a short file behind.
    let tmp = p.data.join("settings.json.new");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, &p.settings_file)?;
    // The marker for another data folder is kept in step with the settings, so the place the
    // program looks in when it starts again is the place the user requested. An error here
    // reports that the folder written in the settings is no folder: the settings are written
    // either way, and the program keeps reading from the place it was reading from. It is
    // reported in the log of the program, for the settings panel has no word of its own to say
    // it with.
    if let Err(why) = point_data_dir(cfg) {
        proglog::note(
            proglog::FOLDERS,
            &format!("the data folder of the settings is not was: {}", why),
        );
    }
    Ok(())
}

// Directory that holds the repositories. Create it when it does not exist.
pub fn repositories_dir(cfg: &Config) -> PathBuf {
    let dir = if cfg.repositories_dir.trim().is_empty() {
        paths().repositories
    } else {
        PathBuf::from(&cfg.repositories_dir)
    };
    let _ = fs::create_dir_all(&dir);
    dir
}

// Where the conversations of the model would remain, from the text of the settings: the folder
// that was written, or the `contexts` folder inside the data folder. This makes nothing;
// `contexts_dir` below both reads and makes.
pub fn contexts_place(cfg: &Config) -> PathBuf {
    if cfg.contexts_dir.trim().is_empty() {
        paths().contexts
    } else {
        PathBuf::from(cfg.contexts_dir.trim())
    }
}

// The folder the contexts the model has processed are in: the read conversation of every chat
// that has the keeping of them switched on, which llama-server writes and reads back by name.
// Create it when it does not exist, as `repositories_dir` does. The conversations are the bulk
// of what a chat costs on a disk, which is why they may be put somewhere of their own, away
// from the rest of the files of the program.
pub fn contexts_dir(cfg: &Config) -> PathBuf {
    let dir = contexts_place(cfg);
    let _ = fs::create_dir_all(&dir);
    dir
}

// Search for the llama-server binary in the usual build places.
fn default_llama_dir() -> String {
    let mut tried: Vec<PathBuf> = Vec::new();
    if let Ok(env) = std::env::var("AUTUMN_NATTER_LLAMA_DIR") {
        if !env.trim().is_empty() {
            tried.push(PathBuf::from(env));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            tried.push(dir.to_path_buf());
            tried.push(dir.join("llama"));
            tried.push(dir.join("../llamacpp/build/bin"));
            tried.push(dir.join("../../llamacpp/build/bin"));
        }
    }
    // A checkout next to the program is common during development.
    if let Ok(cwd) = std::env::current_dir() {
        tried.push(cwd.join("llamacpp/build/bin"));
    }
    tried.push(PathBuf::from("/usr/local/bin"));
    tried.push(PathBuf::from("/usr/bin"));
    for dir in tried {
        if server_in(&dir).is_some() {
            return dir.display().to_string();
        }
    }
    String::new()
}

// Return the tokenizer of the same build as the server, if it is there. The words of a tool
// result are counted with the vocabulary of the model that is asked, and `llama-tokenize` is the
// only thing beside the server that reads them as the server reads them; it loads the vocabulary
// of the file and nothing else, so it costs the program a moment and no space on the card.
pub fn tokenize_in(dir: &Path) -> Option<PathBuf> {
    let names = [
        "llama-tokenize",
        "llama-tokenize.exe",
        "bin/llama/llama-tokenize",
        "bin/llama/llama-tokenize.exe",
        "bin/llama-tokenize",
        "bin/llama-tokenize.exe",
    ];
    // The folder of the server comes first, which also covers the build folders of a checkout.
    let beside = server_in(dir).and_then(|server| server.parent().map(Path::to_path_buf));
    beside
        .iter()
        .flat_map(|folder| ["llama-tokenize", "llama-tokenize.exe"].map(|name| folder.join(name)))
        .chain(names.iter().map(|name| dir.join(name)))
        .find(|candidate| candidate.is_file())
}

// Return the llama-server binary inside a directory, if it is there. The directory may also be
// a checkout of llama.cpp, whose builds are in its own folders.
pub fn server_in(dir: &Path) -> Option<PathBuf> {
    let folders = [
        "",
        "bin/llama",
        "bin",
        "build/bin",
        "build-cuda/bin",
        "build-hip/bin",
        "build-rocm/bin",
        "build-vulkan/bin",
        "build/bin/Release",
    ];
    folders
        .iter()
        .flat_map(|folder| {
            ["llama-server", "llama-server.exe"].map(|name| dir.join(folder).join(name))
        })
        .find(|candidate| candidate.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    // The word of a theme: the five words remain, a word that is none of them is read as the
    // pale theme, and an empty word -- the marker of a settings file written before there were
    // three -- answers with the switch of the two that such a file holds, so a chat that was on
    // the pale theme of that program does not start up dark, nor one that was on the dark theme
    // start up pale. A new set of settings holds the skin of a first run, and the old switch is
    // in step with it.
    #[test]
    fn the_word_of_a_skin_is_kept_or_read_as_the_pale_one() {
        assert_eq!(theme_word(THEME_LIGHT, false), "light");
        assert_eq!(theme_word(THEME_DARK, false), "dark");
        assert_eq!(theme_word(THEME_CORPORATE, true), "corporate");
        assert_eq!(theme_word(THEME_SILVER, false), "silver");
        assert_eq!(theme_word(THEME_NEON, false), "neon");
        assert_eq!(theme_word(THEME_QUIET, false), "quiet");
        assert_eq!(theme_word(THEME_TERMINAL, false), "terminal");
        assert_eq!(theme_word(THEME_PANELS, false), "panels");
        assert_eq!(theme_word(THEME_BARK, false), "bark");
        assert_eq!(theme_word(THEME_LEDGER, false), "ledger");
        assert_eq!(theme_word("", true), "dark");
        assert_eq!(theme_word("", false), "light");
        assert_eq!(theme_word("shiny_and_blue", true), "light");
        let fresh = Config::default();
        assert_eq!(theme_word(&fresh.theme, fresh.dark_mode), THEME_DEFAULT);
        // The skin of a first run is Bark. The switch of the two that was before the third is on
        // for the dark theme alone, as it is when a theme is chosen.
        assert_eq!(THEME_DEFAULT, THEME_BARK);
        assert!(!fresh.dark_mode, "the old switch is in step with the skin of a first run");
        // A settings file that names a theme keeps it.
        let held: Config = serde_json::from_str(&serde_json::to_string(&Config { theme: String::from(THEME_DARK), ..Config::default() }).unwrap()).unwrap();
        assert_eq!(held.theme, THEME_DARK);
        // The ten themes are stepped through from the pale one, whatever the skin of a first run
        // is: the menu of the settings panel and the marker of the browser page turn in the same
        // order they always have.
        assert_eq!(THEMES[0], THEME_LIGHT);
        // The list the pages step through holds every theme the program knows, once each, and
        // all of them is a word the settings panel can put on the page.
        assert_eq!(THEMES.len(), 10);
        for word in THEMES {
            assert_eq!(theme_word(word, false), word, "{} is a theme", word);
        }
    }

    // The pixel-art form belongs to the theme and not to a chat, so it is one word of the
    // settings: it is kept through a save and a read, a file written before it means the
    // standard form, and no other setting moves with it.
    #[test]
    fn the_pixel_art_form_of_a_skin_is_kept_with_the_skin() {
        let mut cfg = Config::default();
        assert!(!cfg.theme_pixel, "a new set of settings is drawn as usual");
        cfg.theme = THEME_NEON.to_string();
        cfg.theme_pixel = true;
        let text = serde_json::to_string(&cfg).unwrap_or_default();
        let back: Config = serde_json::from_str(&text).unwrap_or_default();
        assert_eq!(back.theme, THEME_NEON);
        assert!(back.theme_pixel, "the form is read back as it was written");
        // A file of the program written before the pixel-art form existed holds no word of it,
        // and is read as the standard form.
        let mut written = serde_json::to_value(&cfg).unwrap_or(serde_json::Value::Null);
        if let Some(map) = written.as_object_mut() {
            map.remove("theme_pixel");
        }
        let older: Config = serde_json::from_value(written).unwrap_or_default();
        assert_eq!(older.theme, THEME_NEON, "the theme of the file is read");
        assert!(!older.theme_pixel);
    }

    // How the counting of the sources runs. A new set of settings keeps it on the cores of the
    // computer; a settings file written before these four words existed is read as those
    // defaults; and a file that names numbers out of their bounds is taken back into them, so
    // the server is never started with arguments it would refuse.
    #[test]
    fn the_running_of_the_counting_is_kept_in_the_settings() {
        let fresh = Config::default();
        assert!(fresh.embedding_cpu_only, "the card is left to the answers by default");
        assert_eq!(fresh.embedding_batch, crate::embed::RUN_BATCH);
        assert_eq!(fresh.embedding_threads, crate::embed::RUN_THREADS);
        assert_eq!(fresh.embedding_ctx, crate::embed::RUN_CTX);
        // A file of the program written before the running could be chosen holds no word of it.
        let mut written = serde_json::to_value(&fresh).unwrap_or(serde_json::Value::Null);
        if let Some(map) = written.as_object_mut() {
            for word in [
                "embedding_cpu_only",
                "embedding_batch",
                "embedding_threads",
                "embedding_ctx",
            ] {
                map.remove(word);
            }
        }
        let older: Config = serde_json::from_value(written).unwrap_or_default();
        assert!(older.embedding_cpu_only, "an older file keeps the counting off the card");
        assert_eq!(older.embedding_batch, crate::embed::RUN_BATCH);
        assert_eq!(older.embedding_threads, crate::embed::RUN_THREADS);
        assert_eq!(older.embedding_ctx, crate::embed::RUN_CTX);
        // The four numbers read out of the settings are the bounds clamped, which is what
        // `load` does to every settings file it reads.
        let wild = Config {
            embedding_cpu_only: false,
            embedding_batch: 9_000_000,
            embedding_threads: 4000,
            embedding_ctx: 100_000,
            ..Config::default()
        };
        let run = crate::embed::Run::of(&wild);
        assert!(!run.cpu_only, "the choice of the card is kept as it was written");
        assert_eq!(run.batch, crate::embed::BATCH_MAX);
        assert_eq!(run.threads, crate::embed::THREAD_MAX);
        assert_eq!(run.ctx, crate::embed::CTX_MAX);
    }

    // The word `corporate` meant the ladder of grey before the near-black theme took the name.
    // A file that holds it without the marker of the four themes is such a file, and is read as
    // `silver`; a file with the marker holds the word for the new theme and is skipped.
    #[test]
    fn the_older_word_for_the_ladder_of_grey_is_turned_once() {
        let mut old = Config {
            theme: THEME_CORPORATE.to_string(),
            skins_v2: false,
            ..Config::default()
        };
        assert!(turn_the_skin_words(&mut old), "the file was turned");
        assert_eq!(old.theme, THEME_SILVER);
        assert!(old.skins_v2);
        // The same file, read again after it was written with the marker on it, remains as it
        // is: the word now names the near-black theme.
        let mut newer = Config {
            theme: THEME_CORPORATE.to_string(),
            skins_v2: true,
            ..Config::default()
        };
        assert!(!turn_the_skin_words(&mut newer), "nothing to turn");
        assert_eq!(newer.theme, THEME_CORPORATE);
        // A file that held another theme keeps it.
        let mut dark = Config {
            theme: THEME_DARK.to_string(),
            skins_v2: false,
            ..Config::default()
        };
        assert!(turn_the_skin_words(&mut dark));
        assert_eq!(dark.theme, THEME_DARK);
    }

    // The name a preset is kept under: the text the user wrote, with the space off the ends and
    // the space inside made even, and cut to the length the menu of the presets holds. A name
    // of nothing at all returns as nothing, which is how the caller learns that there was no
    // name there.
    #[test]
    fn the_name_of_a_preset_is_made_even() {
        assert_eq!(sanitize_preset_name("  the   long answers  "), "the long answers");
        assert_eq!(sanitize_preset_name("\tnew   chat   card\t"), "new chat card");
        assert_eq!(sanitize_preset_name("   "), "");
        assert_eq!(sanitize_preset_name(""), "");
        // A name longer than the menu holds is cut to it, and stays one name.
        let long = format!("{} and more words beyond the name", "a".repeat(80));
        let cut = sanitize_preset_name(&long);
        assert_eq!(cut.chars().count(), GREATEST_PRESET_NAME);
        // A new set of settings holds no preset at all.
        assert!(Config::default().model_presets.is_empty());
    }

    // The switches of the Chatting section are on for a new set of settings, and the two
    // spaces for steps remain unlimited.
    #[test]
    fn the_chatting_switches_stand_on() {
        let cfg = Config::default();
        assert!(cfg.chat_collapse_thinking);
        assert!(cfg.chat_grow_thinking);
        assert!(cfg.chat_tools_in_thinking);
        assert!(cfg.chat_collapse_tools);
        assert!(cfg.chat_reason_summary);
        assert!(cfg.browser_adblock);
        assert!(cfg.chat_date_new_chat);
        assert!(cfg.chat_highlight);
        assert!(cfg.chat_colour_text);
        assert!(cfg.chat_file_links);
        // The weights of a loaded model can be reached only when the user asks for it.
        assert!(!cfg.live_weights);
        assert!(cfg.chat_userline);
        assert!(cfg.chat_grid);
        assert_eq!(cfg.chat_background, BACKGROUND_NONE);
        assert!(cfg.chat_rain_splash);
        assert!(!cfg.chat_cursor_digits);
        assert!(cfg.chat_send_anim);
        assert!(!cfg.chat_simple_reading);
        assert!(cfg.chat_context_files);
        // The compressed form is requested, not given: a config that shows nothing keeps the
        // files as they have always been written.
        assert!(!cfg.chat_context_compression);
        assert_eq!(cfg.chat_max_tool_steps, -1);
        assert_eq!(cfg.chat_max_answer_steps, -1);
    }

    // The two folders a user may point elsewhere. The settings answer with the place the
    // program chose when they say nothing, and with the folder that was written when they name
    // one; text of spaces is nothing to reports.
    #[test]
    fn the_two_folders_of_the_settings_are_read_or_made() {
        let plain = Config::default();
        assert!(plain.data_dir.is_empty(), "a new set of settings names no folder");
        assert!(plain.contexts_dir.is_empty());
        assert_eq!(contexts_place(&plain), paths().contexts);
        // The folder named is the folder used, and it is created when it is requested, so a
        // folder written in the settings panel is a folder the program can write into.
        let _ = fs::remove_dir_all("uidata/folder-tests");
        let named = PathBuf::from("uidata/folder-tests/contexts");
        let moved = Config {
            contexts_dir: named.display().to_string(),
            ..Config::default()
        };
        assert_eq!(contexts_place(&moved), named);
        assert_eq!(contexts_dir(&moved), named);
        assert!(named.is_dir(), "the folder was created with the request");
        let spaces = Config {
            contexts_dir: "   ".to_string(),
            ..Config::default()
        };
        assert_eq!(contexts_place(&spaces), paths().contexts);
        let _ = fs::remove_dir_all("uidata/folder-tests");
    }

    // The marker file that names another folder for the files of the program: it is kept a
    // folder that remains and not for text that name nothing, the current settings are copied
    // to a folder that holds none, and empty text takes the marker away again - which is the
    // way back to the usual place.
    #[test]
    fn a_mark_names_another_folder_for_the_files_of_the_program() {
        let root = PathBuf::from("uidata/mark-tests");
        let usual = root.join("usual");
        let other = root.join("other");
        let mark = usual.join(MARK_FILE_NAME);
        let settings = usual.join(SETTINGS_FILE_NAME);
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&usual).expect("the usual place is created");
        fs::write(&settings, "{}").expect("the settings are written");
        // Text that name no folder is no place. The marker is not was, nothing is made of the
        // text, and the program keeps reading from where it read.
        let nonsense = Config {
            data_dir: other.display().to_string(),
            ..Config::default()
        };
        assert!(point_data_dir_at(&mark, &settings, &nonsense).is_err());
        assert!(!mark.exists(), "no marker means a folder that is not there");
        assert!(!other.exists(), "the program makes no folder out of the settings");
        // A folder that remains is a place: the marker names it, and the current settings are
        // copied there, so that a program starting again at the new place starts with the
        // settings it had rather than with a new set of them.
        fs::create_dir_all(&other).expect("the other folder is created");
        point_data_dir_at(&mark, &settings, &nonsense).expect("the mark is stood");
        assert_eq!(read_mark(&mark).as_deref(), Some(other.as_path()));
        assert!(other.join(SETTINGS_FILE_NAME).is_file(), "the settings came along");
        // Empty text takes the marker away, and taking a marker away that is not there is
        // nothing to do rather than an error.
        let back = Config {
            data_dir: "  ".to_string(),
            ..Config::default()
        };
        point_data_dir_at(&mark, &settings, &back).expect("the marker is removed");
        assert!(!mark.exists());
        assert!(point_data_dir_at(&mark, &settings, &back).is_ok());
        let _ = fs::remove_dir_all(&root);
    }

    // A marker file that names nothing the program can read is answered by the usual place: a
    // folder on a disk that is not there today, and a file of another program's own, leave the
    // program working rather than lost.
    #[test]
    fn a_mark_that_names_no_folder_is_no_place() {
        let root = PathBuf::from("uidata/mark-read-tests");
        let mark = root.join(MARK_FILE_NAME);
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("the folder is made");
        assert_eq!(read_mark(&mark), None, "no mark stands at all");
        fs::write(&mark, "  \n").expect("an empty marker is written");
        assert_eq!(read_mark(&mark), None);
        fs::write(&mark, "a folder that is not here\n").expect("a mark of words");
        assert_eq!(read_mark(&mark), None);
        fs::write(&mark, format!("{}\n", root.display())).expect("a marker of this folder");
        assert_eq!(read_mark(&mark).as_deref(), Some(root.as_path()));
        let _ = fs::remove_dir_all(&root);
    }

    // A settings file written before the two folders could be chosen still reads, with both of
    // them empty: the usual places answer, as they did before.
    #[test]
    fn an_old_settings_file_names_neither_folder() {
        let old = "{\"llama_dir\":\"\",\"models_dir\":\"\",\"repositories_dir\":\"\",\
                   \"dark_mode\":false,\"remote_port\":8723,\"upnp_enabled\":false,\
                   \"model_id\":\"\",\"model_settings\":{}}";
        let read: Config = serde_json::from_str(old).expect("an old settings file reads");
        assert!(read.data_dir.is_empty());
        assert!(read.contexts_dir.is_empty());
        assert_eq!(contexts_place(&read), paths().contexts);
    }

    // A number of steps is kept and read back, and a number below -1 is read as no limit rather
    // than as a nonsense ceiling.
    #[test]
    fn the_rooms_for_steps_are_kept() {
        let cfg = Config {
            chat_max_tool_steps: 3,
            chat_max_answer_steps: 40,
            ..Config::default()
        };
        let text = serde_json::to_string(&cfg).expect("the settings are written");
        let back: Config = serde_json::from_str(&text).expect("the settings are read");
        assert_eq!(back.chat_max_tool_steps, 3);
        assert_eq!(back.chat_max_answer_steps, 40);
        // The engine reads a number as a ceiling, and -1 as no ceiling at all.
        assert_eq!(engine_steps(back.chat_max_tool_steps), Some(3));
        assert_eq!(engine_steps(-1), None);
        assert_eq!(engine_steps(-9), None);
        assert_eq!(engine_steps(0), Some(0));
    }

    // The defaults of the Sampling section remain as the program wants them.
    #[test]
    fn the_sampling_defaults_are_kept() {
        let s = ModelSettings::default();
        assert!((s.temperature - 0.7).abs() < f64::EPSILON);
        assert!((s.top_p - 0.95).abs() < f64::EPSILON);
        assert_eq!(s.top_k, 20);
        assert!((s.min_p - 0.0).abs() < f64::EPSILON);
        assert!((s.repeat_penalty - 1.0).abs() < f64::EPSILON);
        assert!((s.presence_penalty - 0.0).abs() < f64::EPSILON);
        assert_eq!(s.max_tokens, -1);
        assert_eq!(s.seed, -1);
        // The values are written in the short form, so the window shows 0.7 and not the full
        // form of a small number.
        let text = serde_json::to_string(&s).expect("the settings are written");
        assert!(text.contains("\"temperature\":0.7"));
        assert!(text.contains("\"top_p\":0.95"));
        assert!(text.contains("\"split_mode\":\"layer\""));
        // A file written before the section existed still reads, with the defaults of the
        // section in place.
        let old = "{\"ctx_size\":8192,\"kv_index\":1,\"spec_index\":0,\"draft_model\":\"\",\
                    \"draft_tokens\":4,\"parallel\":1,\"batch_size\":512,\"ubatch_size\":128,\
                    \"tensor_parallel\":false,\"vision\":false,\"reasoning_budget\":-1,\
                    \"reasoning_message\":\"\",\"chat_template\":\"\",\"load_index\":1,\
                    \"extra_args\":\"\",\"vram_budget\":0,\"gpu_enabled\":[]}";
        let read: ModelSettings =
            serde_json::from_str(old).expect("an old model settings entry reads");
        assert!((read.temperature - 0.7).abs() < f64::EPSILON);
        assert_eq!(read.top_k, 20);
        assert_eq!(read.max_tokens, -1);
        assert_eq!(read.seed, -1);
        assert_eq!(read.split_mode, GpuSplitMode::Layer);
        let old_tensor = old.replace("\"tensor_parallel\":false", "\"tensor_parallel\":true");
        let read_tensor: ModelSettings =
            serde_json::from_str(&old_tensor).expect("the old tensor switch reads");
        assert_eq!(read_tensor.split_mode, GpuSplitMode::Tensor);
        assert_eq!(ModelSettings::default().split_mode, GpuSplitMode::Layer);
        let row: ModelSettings =
            serde_json::from_str(r#"{"split_mode":"row"}"#).expect("the row mode reads");
        let tensor: ModelSettings =
            serde_json::from_str(r#"{"split_mode":"tensor"}"#).expect("the tensor mode reads");
        assert_eq!(row.split_mode, GpuSplitMode::Row);
        assert_eq!(tensor.split_mode, GpuSplitMode::Tensor);
    }

    // A settings file written before the Chatting section existed still reads, and its switches
    // are on rather than off.
    #[test]
    fn an_old_settings_file_keeps_the_switches_on() {
        let old = "{\"llama_dir\":\"\",\"models_dir\":\"\",\"repositories_dir\":\"\",\
                   \"dark_mode\":false,\"remote_port\":8723,\"upnp_enabled\":false,\
                   \"model_id\":\"\",\"model_settings\":{}}";
        let read: Config = serde_json::from_str(old).expect("an old settings file reads");
        assert!(read.chat_collapse_thinking);
        assert!(read.chat_grow_thinking);
        assert!(read.chat_tools_in_thinking);
        assert!(read.chat_collapse_tools);
        assert!(read.chat_reason_summary);
        assert!(read.chat_date_new_chat);
        assert!(read.chat_highlight);
        // The keeping of the conversations was not in the file either, and it reads on rather
        // than off: a user who never heard of it is not left with the chats read through again
        // on every coming back.
        assert!(read.chat_context_files);
        // The compressed form was not in the file either, and it reads off: a user who never
        // heard of it is not moved to the other form.
        assert!(!read.chat_context_compression);
        // The two spaces for steps were not in the file either, so they read as unlimited
        // rather than as a ceiling of nothing.
        assert_eq!(read.chat_max_tool_steps, -1);
        assert_eq!(read.chat_max_answer_steps, -1);
    }

    // A paste of text into the chat composer becomes a file at six thousand characters, and a
    // settings file written before this setting was reads with the same number. The number
    // keeps inside its two bounds.
    #[test]
    fn a_paste_of_words_becomes_a_file_after_six_thousand() {
        assert_eq!(Config::default().pasted_text_char_limit, 6000);
        let old = "{\"llama_dir\":\"\",\"models_dir\":\"\",\"repositories_dir\":\"\",\
                   \"dark_mode\":false,\"remote_port\":8723,\"upnp_enabled\":false,\
                   \"model_id\":\"\",\"model_settings\":{}}";
        let read: Config = serde_json::from_str(old).expect("an old settings file reads");
        assert_eq!(read.pasted_text_char_limit, 6000);
        assert_eq!(sanitize_pasted_text_limit(9), 100);
        assert_eq!(sanitize_pasted_text_limit(5000), 5000);
        assert_eq!(sanitize_pasted_text_limit(2_000_000), 1_000_000);
    }

    // The width of the chat. The width the chat always had is the default and the least, so a
    // settings file written before this setting was keeps the chat as wide as it always was.
    // The field cannot go below that width, and cannot request a chat wider than a wall.
    #[test]
    fn the_width_of_the_chat_keeps_inside_its_bounds() {
        assert_eq!(Config::default().chat_width, LEAST_CHAT_WIDTH);
        let old = "{\"llama_dir\":\"\",\"models_dir\":\"\",\"repositories_dir\":\"\",\
                   \"dark_mode\":false,\"remote_port\":8723,\"upnp_enabled\":false,\
                   \"model_id\":\"\",\"model_settings\":{}}";
        let read: Config = serde_json::from_str(old).expect("an old settings file reads");
        assert_eq!(read.chat_width, LEAST_CHAT_WIDTH);
        assert_eq!(sanitize_chat_width(400), LEAST_CHAT_WIDTH);
        assert_eq!(sanitize_chat_width(1100), 1100);
        assert_eq!(sanitize_chat_width(9000), GREATEST_CHAT_WIDTH);
    }

    fn names_a_length(words: &str) -> bool {
        let low = words.to_lowercase();
        low.chars().any(|one| one.is_ascii_digit())
            || ["hundred", "thousand", "fifty", "words", "tokens"]
                .iter()
                .any(|one| low.contains(one))
    }

    // The Compaction section of the settings. A new set of settings requests the handoff
    // summary, by the share of the space, at 85 per cent, with the prompt of the program in
    // the text box, and with the summaries in the heading over the chat.
    #[test]
    fn the_handoff_summary_is_the_default_compaction() {
        let cfg = Config::default();
        assert_eq!(cfg.chat_compaction, COMPACTION_HANDOFF);
        assert_eq!(cfg.chat_compact_by, COMPACT_BY_PERCENT);
        assert_eq!(cfg.chat_compact_percent, 85);
        assert_eq!(cfg.chat_compact_reserve, 10240);
        assert!(cfg.chat_timeline);
        assert_eq!(cfg.chat_compact_prompt, DEFAULT_HANDOFF_PROMPT);
        // The prompt of the program is a text a model can be sent, and it is short enough to
        // fit the ceiling of the field.
        assert!(cfg.chat_compact_prompt.starts_with("Write a handoff summary"));
        // The prompts of the program ask for brevity and name no figure: a model given one
        // counts the words of its draft while it thinks, which costs the space being freed.
        assert!(cfg.chat_compact_prompt.contains("Be brief"));
        for words in [DEFAULT_HANDOFF_PROMPT, DEFAULT_HANDOFF_PROMPT_SHORT] {
            assert!(!names_a_length(words), "{words}");
        }
        assert!(cfg.chat_compact_prompt.chars().count() <= GREATEST_HANDOFF_PROMPT);
        // The second ask has a prompt of its own, and it leans towards a short summary rather
        // than a long one.
        assert_eq!(cfg.chat_compact_prompt_short, DEFAULT_HANDOFF_PROMPT_SHORT);
        assert!(cfg.chat_compact_prompt_short.starts_with("Write a very short"));
        assert!(cfg
            .chat_compact_prompt_short
            .chars()
            .count()
            <= GREATEST_HANDOFF_PROMPT);
    }

    // A settings file that holds a prompt the program gave before takes the prompt of now, and
    // one the user wrote is left as it is.
    #[test]
    fn an_untouched_handoff_prompt_follows_the_program() {
        let mut cfg = Config {
            chat_compact_prompt: String::from(EARLIER_HANDOFF_PROMPTS[1]),
            chat_compact_prompt_short: String::from("my own short words"),
            ..Config::default()
        };
        adopt_new_prompts(&mut cfg);
        assert_eq!(cfg.chat_compact_prompt, DEFAULT_HANDOFF_PROMPT);
        assert_eq!(cfg.chat_compact_prompt_short, "my own short words");
    }

    // A settings file written before the Compaction section existed still reads, and it reads
    // with the handoff summary requested rather than with nothing.
    #[test]
    fn an_old_settings_file_asks_for_the_handoff_summary() {
        let old = "{\"llama_dir\":\"\",\"models_dir\":\"\",\"repositories_dir\":\"\",\
                   \"dark_mode\":false,\"remote_port\":8723,\"upnp_enabled\":false,\
                   \"model_id\":\"\",\"model_settings\":{}}";
        let read: Config = serde_json::from_str(old).expect("an old settings file reads");
        assert_eq!(read.chat_compaction, COMPACTION_HANDOFF);
        assert_eq!(read.chat_compact_by, COMPACT_BY_PERCENT);
        assert_eq!(read.chat_compact_percent, 85);
        assert_eq!(read.chat_compact_reserve, 10240);
        assert_eq!(read.chat_compact_prompt, DEFAULT_HANDOFF_PROMPT);
        assert_eq!(
            read.chat_compact_prompt_short,
            DEFAULT_HANDOFF_PROMPT_SHORT
        );
        assert!(read.chat_timeline);
        assert!(read.chat_colour_text);
        assert!(read.chat_file_links);
    }

    // The fields of the Compaction section are kept inside their bounds. A word that is neither
    // of the two compactions gives the handoff summary, and a prompt left empty gives the
    // prompt of the program again.
    #[test]
    fn the_compaction_fields_are_kept_inside_their_bounds() {
        assert_eq!(sanitize_compaction("off"), COMPACTION_OFF);
        assert_eq!(sanitize_compaction("handoff"), COMPACTION_HANDOFF);
        assert_eq!(sanitize_compaction("a word of the user"), COMPACTION_HANDOFF);
        assert_eq!(sanitize_compact_by("tokens"), COMPACT_BY_TOKENS);
        assert_eq!(sanitize_compact_by("percent"), COMPACT_BY_PERCENT);
        assert_eq!(sanitize_compact_by(""), COMPACT_BY_PERCENT);
        assert_eq!(sanitize_carry_percent(0), 1);
        assert_eq!(sanitize_carry_percent(90), 50);
        assert_eq!(sanitize_carry_tokens(5), 256);
        let mut carry = Config::default();
        assert_eq!(carry_budget(&carry, 100_000), 0, "off in a new set of settings");
        assert!(carry.chat_compact_carry_skip_results);
        carry.chat_compact_carry = true;
        assert_eq!(carry_budget(&carry, 100_000), 5_000, "5 per cent of the window at a share");
        carry.chat_compact_by = COMPACT_BY_TOKENS.to_string();
        assert_eq!(carry_budget(&carry, 100_000), 4096, "tokens at a number of tokens");
        carry.chat_compaction = COMPACTION_OFF.to_string();
        assert_eq!(carry_budget(&carry, 100_000), 0, "nothing without the summarisation");
        assert_eq!(sanitize_compact_percent(0), 1);
        assert_eq!(sanitize_compact_percent(72), 72);
        assert_eq!(sanitize_compact_percent(400), 100);
        assert_eq!(sanitize_compact_reserve(0), 1);
        assert_eq!(sanitize_compact_reserve(10240), 10240);
        assert_eq!(sanitize_compact_reserve(9_000_000), 1_000_000);
        // The prompt of the user is kept, and a long one is cut at the ceiling rather than
        // refused.
        assert_eq!(sanitize_handoff_prompt("say something short"), "say something short");
        let long = "x".repeat(GREATEST_HANDOFF_PROMPT + 500);
        assert_eq!(
            sanitize_handoff_prompt(&long).chars().count(),
            GREATEST_HANDOFF_PROMPT
        );
        assert_eq!(sanitize_handoff_prompt("   "), DEFAULT_HANDOFF_PROMPT);
        // The prompt of the second ask is kept by the same rule, and a field left empty gives
        // the short prompt of the program again.
        assert_eq!(
            sanitize_handoff_prompt_short("say very little"),
            "say very little"
        );
        assert_eq!(
            sanitize_handoff_prompt_short(&long).chars().count(),
            GREATEST_HANDOFF_PROMPT
        );
        assert_eq!(
            sanitize_handoff_prompt_short("  "),
            DEFAULT_HANDOFF_PROMPT_SHORT
        );
    }

    // The text before the conversation. The prompt of the user is kept with its own text and
    // cut at its own ceiling, and the space about it is taken off, so a box of nothing but
    // spaces is no prompt.
    #[test]
    fn the_system_prompt_of_the_user_is_kept_and_cut_at_its_ceiling() {
        assert_eq!(sanitize_system_prompt("Answer in short sentences."), "Answer in short sentences.");
        assert_eq!(sanitize_system_prompt("  \n  Praise nothing.  \n "), "Praise nothing.");
        assert_eq!(sanitize_system_prompt("   "), "");
        let long = "x".repeat(GREATEST_SYSTEM_PROMPT + 400);
        assert_eq!(
            sanitize_system_prompt(&long).chars().count(),
            GREATEST_SYSTEM_PROMPT
        );
        // A new set of settings is with no prompt of the user and no marker on a pre-written
        // prompt, so a chat reads as it read before these were.
        let fresh = Config::default();
        assert_eq!(fresh.chat_system_prompt, "");
        assert!(fresh.chat_system_prompts_on.is_empty());
    }

    // The markers on the pre-written prompts. A word the program does not know is dropped, a
    // marker given twice is kept once, and the order kept is the order of the table and not the
    // order the window sent.
    #[test]
    fn the_marks_on_the_pre_written_prompts_are_kept_in_the_order_of_the_table() {
        let known: Vec<String> = crate::prompts::lines()
            .iter()
            .map(|one| String::from(one["id"].as_str().unwrap_or("")))
            .collect();
        assert!(!known.is_empty(), "the table of prompts is not empty");
        let last = known.last().expect("the last id of the table");
        let first = known.first().expect("the first id of the table");
        // Both markers, sent in the wrong order, return in the order of the table, and a marker
        // sent twice remains once.
        let sent = vec![
            String::from(last),
            String::from("no-such-prompt"),
            String::from(first),
            String::from(first),
        ];
        let kept = sanitize_prompt_ids(&sent);
        assert_eq!(kept, vec![String::from(first), String::from(last)]);
        assert!(sanitize_prompt_ids(&[]).is_empty());
        assert_eq!(sanitize_prompt_ids(&sent).len(), kept.len());
    }

    // The rule that sets the summarisation going. The share of the space works from the
    // current conversation, the space left works from what is over, and a conversation past the
    // space is past either threshold.
    #[test]
    fn the_summarisation_starts_at_the_share_asked_for_or_at_the_room_left() {
        let by_percent = Config {
            chat_compact_by: String::from(COMPACT_BY_PERCENT),
            chat_compact_percent: 85,
            ..Config::default()
        };
        assert!(!compaction_wanted(&by_percent, 4096, 8192));
        assert!(!compaction_wanted(&by_percent, 6962, 8192));
        assert!(compaction_wanted(&by_percent, 6964, 8192));
        assert!(compaction_wanted(&by_percent, 8192, 8192));
        assert!(compaction_wanted(&by_percent, 9000, 8192));
        // Where the limit remains is the least space that is answered as past it, so an item
        // paid for out of the space can be measured against it.
        assert_eq!(compaction_room(&by_percent, 8192), 6964);
        // Nothing is known of the space, so nothing is reported about running out.
        assert!(!compaction_wanted(&by_percent, 4000, 0));
        assert_eq!(compaction_room(&by_percent, 0), u64::MAX);

        let by_tokens = Config {
            chat_compact_by: String::from(COMPACT_BY_TOKENS),
            chat_compact_reserve: 10240,
            ..Config::default()
        };
        // A space of 32 768 with 10 000 left over is past the least left over.
        assert!(compaction_wanted(&by_tokens, 22768, 32768));
        // With 12 000 left over there is still space for the next answer.
        assert!(!compaction_wanted(&by_tokens, 20768, 32768));
        // The number of the share does not matter on this path.
        assert!(compaction_wanted(&by_tokens, 7000, 8192));
        // The space left over is the limit on this path: 32 768 with 10 240 kept.
        assert_eq!(compaction_room(&by_tokens, 32768), 22528);

        // The reported test configuration is calculated correctly: a 24,000-token context
        // reserving 16,384 tokens starts handoff compaction at 7,616 tokens.
        let reported_case = Config {
            chat_compact_by: String::from(COMPACT_BY_TOKENS),
            chat_compact_reserve: 16_384,
            ..Config::default()
        };
        assert_eq!(compaction_room(&reported_case, 24_000), 7_616);
        assert!(!compaction_wanted(&reported_case, 7_615, 24_000));
        assert!(compaction_wanted(&reported_case, 7_616, 24_000));

        // No compaction at all, whatever the conversation.
        let off = Config {
            chat_compaction: String::from(COMPACTION_OFF),
            ..Config::default()
        };
        assert!(!compaction_wanted(&off, 9000, 8192));
        assert!(!compaction_wanted(&off, 8192, 8192));
        // With the summarisation switched off no limit is set, so all of the space is free.
        assert_eq!(compaction_room(&off, 8192), u64::MAX);
        // The players of an orchestration have a limit of their own: a share of their context, or the
        // space that must be left over in it. With the summaries off there is none.
        let mut players = Config { chat_players_compact_percent: 60, ..Config::default() };
        assert_eq!(compaction_room_of(&players, 10_000, true), 6_000);
        assert_eq!(compaction_room_of(&players, 10_000, false), 8_500);
        players.chat_players_compact_by = COMPACT_BY_TOKENS.to_string();
        players.chat_players_compact_reserve = 4_000;
        assert_eq!(compaction_room_of(&players, 10_000, true), 6_000);
        assert_eq!(compaction_room_of(&players, 32_768, true), 28_768, "the space left counts, not the space in use");
        assert_eq!(compaction_room_of(&players, 32_768, false), 27_853, "the other chats keep their own");
        assert_eq!(compaction_room_of(&off, 8192, true), u64::MAX);
        // The same number means the same for a player as for any other chat.
        let same = Config {
            chat_compact_by: String::from(COMPACT_BY_TOKENS),
            chat_players_compact_by: String::from(COMPACT_BY_TOKENS),
            chat_compact_reserve: 9_000,
            chat_players_compact_reserve: 9_000,
            ..Config::default()
        };
        for total in [1, 8_192, 9_000, 9_001, 32_768, 262_144] {
            assert_eq!(compaction_room_of(&same, total, true), compaction_room_of(&same, total, false), "{total}");
        }
        // Settings of before hold the tokens a player came to. That number is not taken for space to
        // keep free, and the way of setting it going stays.
        let mut file = serde_json::to_value(Config::default()).unwrap();
        file.as_object_mut().unwrap().remove("chat_players_compact_reserve").expect("it is written under this name");
        file["chat_players_compact_by"] = serde_json::json!(COMPACT_BY_TOKENS);
        file["chat_players_compact_tokens"] = serde_json::json!(24_576);
        let before: Config = serde_json::from_value(file).unwrap();
        assert_eq!(before.chat_players_compact_by, COMPACT_BY_TOKENS);
        assert_eq!(before.chat_players_compact_reserve, 4_096);
        assert_eq!(compaction_room_of(&before, 32_768, true), 28_672);

        // The line of the summarisation, for the context meter, is at the same place as the
        // limit. It remains nowhere at all when there is no summarisation, or nothing known of
        // the space, or a place beyond all of the space, or no space left to speak of.
        assert_eq!(compaction_mark(&by_percent, 8192, false), Some(6964));
        assert_eq!(compaction_mark(&by_tokens, 32768, false), Some(22528));
        assert_eq!(compaction_mark(&by_percent, 0, false), None);
        assert_eq!(compaction_mark(&off, 8192, false), None);
        let the_whole = Config {
            chat_compact_by: String::from(COMPACT_BY_PERCENT),
            chat_compact_percent: 100,
            ..Config::default()
        };
        assert_eq!(compaction_mark(&the_whole, 8192, false), None);
        let none_left = Config {
            chat_compact_by: String::from(COMPACT_BY_TOKENS),
            chat_compact_reserve: 9000,
            ..Config::default()
        };
        assert_eq!(compaction_mark(&none_left, 8192, false), None);
    }

    // The background of a chat is one of the names the page can draw. A word written another
    // way is accepted, and a word the page cannot draw - from an older or a newer window, or
    // from a pointer in the settings file - leaves the chat on the background it always had.
    #[test]
    fn a_background_the_page_cannot_draw_is_no_background() {
        assert_eq!(sanitize_background(BACKGROUND_LEAVES), BACKGROUND_LEAVES);
        assert_eq!(sanitize_background("  Leaves  "), BACKGROUND_LEAVES);
        assert_eq!(sanitize_background(BACKGROUND_RAIN), BACKGROUND_RAIN);
        assert_eq!(sanitize_background(" RAIN "), BACKGROUND_RAIN);
        assert_eq!(sanitize_background("SNOW"), BACKGROUND_NONE);
        assert_eq!(sanitize_background(""), BACKGROUND_NONE);
        assert_eq!(Config::default().chat_background, BACKGROUND_NONE);
        assert!(Config::default().chat_rain_splash);
        assert!(!Config::default().chat_cursor_digits);
        assert!(Config::default().chat_grid);
    }

    // A model that was never set up gets the context size chosen at the first start; a model that
    // has settings keeps them whatever that choice was.
    #[test]
    fn a_new_model_gets_the_context_size_chosen_at_the_first_start() {
        let mut cfg = Config::default();
        assert_eq!(cfg.model("a").ctx_size, ModelSettings::default().ctx_size);
        cfg.default_ctx_size = 32768;
        assert_eq!(cfg.model("a").ctx_size, 32768);
        let mut own = ModelSettings::default();
        own.ctx_size = 4096;
        cfg.model_settings.insert(String::from("b"), own);
        assert_eq!(cfg.model("b").ctx_size, 4096, "settings of its own win");
        cfg.default_ctx_size = 100;
        assert_eq!(cfg.model("a").ctx_size, ModelSettings::default().ctx_size, "too little is ignored");
    }
}

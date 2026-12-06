// An evaluation chat: a chat whose answers can be repeated. `/evaluation 42` makes the chat one, with
// the seed 42, and `/evaluation off` makes it an ordinary chat again.
//
// What makes a run repeatable is set when the model is loaded, so an evaluation chat has a run of its
// own: the model is started for it with no randomness in the sampling (temperature 0, one candidate,
// no penalties), with the seed, with one answer at a time, with no guessing ahead of the model and
// with no reuse of work done on an earlier request, since reading a text in other pieces can change
// the last digits of the numbers the model works with. Chats that are not evaluation chats never
// share that run, so the model is loaded again when the user goes from one kind to the other.

use crate::config::ModelSettings;

pub const COMMAND_WORD: &str = "/evaluation";
pub const COMMAND_WORDS: &str = "Make this chat a deterministic evaluation chat. Write /evaluation and a seed, such as /evaluation 42. The model is loaded for this chat alone with temperature 0 and that seed, one answer at a time and no reuse of earlier work, so the same messages are answered the same way. /evaluation off turns it off.";

// The seed when the command gives none.
pub const DEFAULT_SEED: i64 = 0;

// What the command asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    On(i64),
    Off,
}

// Read what follows the command: `42`, `off`, or nothing, and then the message, if any, that goes on
// with it. A word that is neither a number nor `off` is the start of the message, so the chat is an
// evaluation chat with the default seed.
pub fn parse(rest: &str) -> Result<(Request, String), String> {
    let rest = rest.trim_start();
    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    let word = &rest[..end];
    let after = || rest[end..].trim_start().to_string();
    if word.eq_ignore_ascii_case("off") {
        return Ok((Request::Off, after()));
    }
    let numeric = word.strip_prefix('-').unwrap_or(word);
    if !word.is_empty() && numeric.chars().all(|one| one.is_ascii_digit()) {
        return match word.parse::<i64>() {
            Ok(seed) if (0..=i64::from(u32::MAX)).contains(&seed) => Ok((Request::On(seed), after())),
            _ => Err(format!("The seed must be a whole number from 0 to {}", u32::MAX)),
        };
    }
    Ok((Request::On(DEFAULT_SEED), rest.to_string()))
}

// The settings an evaluation chat loads its model with, over the settings of the model.
pub fn apply(settings: &mut ModelSettings, seed: i64) {
    settings.temperature = 0.0;
    settings.top_k = 1;
    settings.top_p = 1.0;
    settings.min_p = 0.0;
    settings.repeat_penalty = 1.0;
    settings.presence_penalty = 0.0;
    settings.seed = seed;
    // One answer at a time and nothing guessed ahead: batches of other shapes change the numbers.
    settings.parallel = 1;
    settings.spec_index = 0;
    // Work done for an earlier request is not reused, and no context is saved beside the run.
    settings.cache_prompt = false;
    settings.ctx_checkpoints = 0;
    settings.cache_ram = 0;
    settings.evaluation = Some(seed);
}

// What the banner over the chat says.
pub fn banner_words(seed: i64) -> String {
    format!("Evaluation chat. Seed {seed}, temperature 0. The same messages are answered the same way.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seed_and_the_message_are_read_from_what_follows_the_command() {
        assert_eq!(parse("42").unwrap(), (Request::On(42), String::new()));
        assert_eq!(parse("  7  run the suite").unwrap(), (Request::On(7), String::from("run the suite")));
        assert_eq!(parse("").unwrap(), (Request::On(DEFAULT_SEED), String::new()));
        assert_eq!(parse("run the suite").unwrap(), (Request::On(DEFAULT_SEED), String::from("run the suite")));
        assert_eq!(parse("off").unwrap(), (Request::Off, String::new()));
        assert_eq!(parse("OFF hello").unwrap(), (Request::Off, String::from("hello")));
        assert!(parse("-1").is_err());
        assert!(parse("99999999999").is_err());
        assert_eq!(parse("4294967295").unwrap().0, Request::On(4_294_967_295));
    }

    #[test]
    fn a_run_for_an_evaluation_chat_has_no_randomness_and_its_own_mark() {
        let mut settings = ModelSettings::default();
        settings.temperature = 0.7;
        settings.parallel = 4;
        settings.cache_prompt = true;
        settings.spec_index = 3;
        apply(&mut settings, 42);
        assert_eq!((settings.temperature, settings.top_k, settings.top_p, settings.min_p), (0.0, 1, 1.0, 0.0));
        assert_eq!((settings.repeat_penalty, settings.presence_penalty, settings.seed), (1.0, 0.0, 42));
        assert_eq!((settings.parallel, settings.spec_index, settings.cache_prompt), (1, 0, false));
        assert_eq!(settings.evaluation, Some(42));
        // The mark is never written with the settings of a model.
        let saved = serde_json::to_string(&settings).unwrap();
        assert!(!saved.contains("evaluation"), "{saved}");
    }

    // Strata is not started with the sampling: it is sent with every request, and the seed with it.
    #[test]
    fn strata_is_given_the_seed_and_the_same_sampling_with_every_request() {
        let mut settings = ModelSettings::default();
        settings.send_default_args = true;
        settings.spec_index = 2;
        apply(&mut settings, 42);
        let made = crate::strata_args::translate(&settings, "qwen35", &[], false, &|| None);
        assert_eq!(made.request["seed"], serde_json::json!(42));
        assert_eq!(made.request["temperature"], serde_json::json!(0.0));
        assert_eq!(made.request["top_k"], serde_json::json!(1));
        assert!(made.options.iter().any(|o| o == "prompt-cache=0"), "{:?}", made.options);
        assert!(made.options.iter().any(|o| o == "conversation-cache-mib=0"), "{:?}", made.options);
        assert!(made.drafting.is_none(), "nothing is guessed ahead");
    }
}

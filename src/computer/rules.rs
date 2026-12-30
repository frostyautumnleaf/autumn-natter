//! What the model may not touch: the system's own password windows, Autumn Natter itself, and
//! shortcuts that take the screen away from the user. A port of parts of Unsloth Studio's
//! `computer_use/policy.py`.
//!
//! SPDX-License-Identifier: AGPL-3.0-only
//! Copyright 2026-present the Unsloth AI Inc. team, for the parts that come from Unsloth Studio. Ported to
//! Rust and changed for this program since November 2026.

use super::about::{called, logo_key};
use super::element::Window;
use super::keys::{chord_text, Chord};

const PROTECTED: [&str; 12] = [
    "securityagent",
    "coreservicesuiagent",
    "usernotificationcenter",
    "loginwindow",
    "authorizationhost",
    "polkit",
    "pinentry",
    "askpass",
    "gcr-prompter",
    "kdesu",
    "consent",
    "credentialuibroker",
];

pub const SECURITY: &str = "a window of the system that asks for a password or an approval is there. Only the user can answer it: ask them to, and wait.";

/// A window of the system that asks for a password or an approval.
pub fn is_security_prompt(window: &Window) -> bool {
    [&window.app, &window.app_id].iter().map(|n| n.to_lowercase()).any(|name| PROTECTED.iter().any(|word| name.contains(word)))
}

/// Autumn Natter's own window, or its remote page in a browser.
pub fn is_own(window: &Window) -> bool {
    if window.pid != 0 && window.pid == std::process::id() {
        return true;
    }
    let names = [window.app.to_lowercase(), window.app_id.to_lowercase()];
    if names.iter().map(|n| n.strip_suffix(".exe").unwrap_or(n)).any(|n| matches!(n, "autumn-natter" | "autumn natter" | "autumn_natter" | "app.autumn.natter")) {
        return true;
    }
    // The page is called so, alone or beside the name of the browser.
    window.title.split([' ', '\u{a0}']).collect::<Vec<_>>().join(" ").split(['-', '–', '—', '|']).any(|part| part.trim() == "Autumn Natter")
}

/// Shortcuts no task needs, each of which takes the screen away from the user.
pub fn blocked(chord: &Chord) -> bool {
    let text = chord_text(chord);
    let never: &[&str] = if cfg!(target_os = "macos") {
        &["ctrl+cmd+q", "shift+cmd+q", "alt+shift+cmd+q", "alt+cmd+escape", "alt+shift+cmd+escape"]
    } else if cfg!(target_os = "windows") {
        &["cmd+l", "ctrl+alt+delete"]
    } else {
        &["cmd+l", "ctrl+alt+delete", "ctrl+alt+l", "ctrl+alt+end", "ctrl+alt+escape", "ctrl+alt+shift+delete", "ctrl+alt+shift+pagedown", "ctrl+alt+shift+pageup"]
    };
    if never.contains(&text.as_str()) {
        return true;
    }
    // The console switch and the kill key of the X server work with Super held as well.
    let bare = chord_text(&Chord { mods: chord.mods.iter().copied().filter(|m| *m != "cmd").collect(), key: chord.key.clone() });
    cfg!(target_os = "linux") && (bare == "ctrl+alt+backspace" || (1..=12).any(|n| bare == format!("ctrl+alt+f{n}")))
}

/// Shortcuts that close programs or delete for good: only when the user allowed them.
pub fn risky(chord: &Chord) -> bool {
    let text = chord_text(chord);
    let list: &[&str] = if cfg!(target_os = "macos") {
        &["cmd+q", "cmd+backspace", "shift+cmd+backspace", "alt+shift+cmd+backspace", "alt+cmd+backspace"]
    } else if cfg!(target_os = "windows") {
        &["alt+f4", "shift+delete", "ctrl+shift+delete", "ctrl+shift+escape", "cmd+r", "cmd+x"]
    } else {
        &["alt+f4", "shift+delete", "ctrl+shift+delete", "ctrl+alt+t", "alt+f2"]
    };
    list.contains(&text.as_str())
}

/// May these keys be pressed?
pub fn keys_allowed(chords: &[Chord], dangerous: bool) -> Result<(), String> {
    for chord in chords {
        if blocked(chord) {
            return Err(format!("{} is never pressed: it takes the desktop away from the user.", called(&chord_text(chord), logo_key())));
        }
        if !dangerous && risky(chord) {
            return Err(format!("{} can close programs or delete for good. The user has not allowed such shortcuts; use the pointer, or ask them to allow them in the Computer use window.", called(&chord_text(chord), logo_key())));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "linux")]
    use super::super::keys::parse_keys;
    use super::*;

    fn window(app: &str, title: &str) -> Window {
        Window { app: app.into(), title: title.into(), ..Window::default() }
    }

    #[test]
    fn natter_and_password_windows_are_known() {
        for (app, title) in [("Autumn Natter", "x"), ("Firefox", "Autumn Natter"), ("Firefox", "Autumn Natter — Mozilla Firefox"), ("autumn-natter.exe", "")] {
            assert!(is_own(&window(app, title)), "{app} {title}");
        }
        assert!(!is_own(&window("Firefox", "Autumn Natter on GitHub — Mozilla Firefox")) && !is_own(&window("KWrite", "notes")));
        assert!(is_security_prompt(&window("org.kde.polkit-kde-authentication-agent-1", "Authentication")) && !is_security_prompt(&window("KWrite", "polkit")));
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn some_shortcuts_are_never_pressed_and_some_only_when_allowed() {
        let may = |keys: &str, dangerous| keys_allowed(&parse_keys(&serde_json::json!(keys)).unwrap(), dangerous).is_ok();
        assert!(may("ctrl+s", false) && !may("ctrl+alt+f2", true) && !may("super+ctrl+alt+f2", true) && !may("super+l", true));
        assert!(!may("alt+f4", false) && may("alt+f4", true) && !may("ctrl+c alt+f4", false));
    }
}

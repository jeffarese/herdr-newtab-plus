//! Ported from the Python release's tests/test_agents.py.
#![allow(unused_imports)]

use crate::agents::{self, available, initial_index, Agent, KNOWN, PLUGIN_VARIABLES, PREFERRED};
use crate::config::Agents;
use crate::testutil::*;

fn kinds(chips: &[Agent]) -> Vec<String> {
    chips.iter().map(|chip| chip.kind.clone()).collect()
}

fn listed(kinds: &[&str]) -> Agents {
    Agents::Listed(kinds.iter().map(|k| k.to_string()).collect())
}

/// `available("auto")` on a PATH that holds only these executables. The
/// Python swapped `agents.installed` for a lambda; here the PATH is real.
fn detected(binaries: &[&str]) -> Vec<String> {
    use std::os::unix::fs::PermissionsExt;
    let _lock = env_lock();
    let bin = TempDir::new();
    for binary in binaries {
        bin.touch(binary, "#!/bin/sh\n");
        std::fs::set_permissions(bin.join(binary), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let home = TempDir::new();
    let mut env = EnvVars::new();
    env.set("PATH", bin.path()).set("HOME", home.path());
    kinds(&available(&Agents::Auto))
}

/// `available("auto")` with an empty PATH and these executables at these
/// paths under HOME, the way a Herdr server started over ssh sees a machine.
fn detected_in_home(binaries: &[&str]) -> Vec<String> {
    use std::os::unix::fs::PermissionsExt;
    let _lock = env_lock();
    let home = TempDir::new();
    let empty = TempDir::new();
    for binary in binaries {
        let path = home.join(binary);
        std::fs::create_dir_all(std::path::Path::new(&path).parent().unwrap()).unwrap();
        std::fs::write(&path, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut env = EnvVars::new();
    env.set("PATH", empty.path()).set("HOME", home.path());
    kinds(&available(&Agents::Auto))
}

// -- AvailableTest ------------------------------------------------------------

#[test]
fn a_plain_shell_always_leads() {
    let chips = available(&listed(&[]));
    assert_eq!(chips.len(), 1);
    assert!(chips[0].is_none());
}

#[test]
fn a_configured_list_is_taken_as_written() {
    assert_eq!(kinds(&available(&listed(&["codex", "claude"]))), vec!["", "codex", "claude"]);
}

#[test]
fn kinds_herdr_does_not_know_are_dropped() {
    assert_eq!(kinds(&available(&listed(&["nope", "claude"]))), vec!["", "claude"]);
}

#[test]
fn detection_only_offers_what_is_installed() {
    assert_eq!(detected(&["codex", "claude"]), vec!["", "claude", "codex"]);
}

#[test]
fn preferred_kinds_lead_and_the_rest_sort() {
    assert_eq!(detected(&["maki", "claude", "agy"]), vec!["", "claude", "agy", "maki"]);
}

#[test]
fn detection_looks_in_the_home_bin_folders_path_lacks() {
    assert_eq!(
        detected_in_home(&[".local/bin/claude", ".npm-global/bin/codex", ".bun/bin/gemini"]),
        vec!["", "claude", "codex", "gemini"]
    );
}

#[test]
fn detection_looks_in_every_nvm_node_version() {
    assert_eq!(
        detected_in_home(&[".nvm/versions/node/v20.1.0/bin/codex", ".nvm/versions/node/v22.3.0/bin/gemini"]),
        vec!["", "codex", "gemini"]
    );
}

#[test]
fn a_file_that_cannot_run_is_not_an_agent() {
    use std::os::unix::fs::PermissionsExt;
    let _lock = env_lock();
    let home = TempDir::new();
    let empty = TempDir::new();
    let path = home.join(".local/bin/claude");
    std::fs::create_dir_all(std::path::Path::new(&path).parent().unwrap()).unwrap();
    std::fs::write(&path, "").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    std::fs::create_dir_all(home.join(".local/bin/codex")).unwrap();
    let mut env = EnvVars::new();
    env.set("PATH", empty.path()).set("HOME", home.path());
    assert_eq!(kinds(&available(&Agents::Auto)), vec![""]);
}

#[test]
fn on_path_tells_path_from_the_home_folders() {
    use std::os::unix::fs::PermissionsExt;
    let _lock = env_lock();
    let home = TempDir::new();
    let bin = TempDir::new();
    bin.touch("codex", "#!/bin/sh\n");
    std::fs::set_permissions(bin.join("codex"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = home.join(".local/bin/claude");
    std::fs::create_dir_all(std::path::Path::new(&path).parent().unwrap()).unwrap();
    std::fs::write(&path, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut env = EnvVars::new();
    env.set("PATH", bin.path()).set("HOME", home.path());
    assert!(agents::on_path("codex"));
    assert!(!agents::on_path("claude"));
    assert!(agents::locate("claude", &agents::home_bin_dirs()).is_some());
}

#[test]
fn every_preferred_kind_is_one_herdr_knows() {
    for kind in PREFERRED {
        assert!(KNOWN.iter().any(|(known, _)| known == kind), "{}", kind);
    }
}

// -- InitialIndexTest ---------------------------------------------------------

fn index_chips() -> Vec<Agent> {
    vec![Agent::new("", "shell"), Agent::new("claude", "claude"), Agent::new("codex", "codex")]
}

#[test]
fn last_uses_what_the_folder_remembers() {
    assert_eq!(initial_index(&index_chips(), "last", Some("codex")), 2);
}

#[test]
fn last_with_nothing_remembered_falls_back_to_the_shell() {
    assert_eq!(initial_index(&index_chips(), "last", None), 0);
}

#[test]
fn a_remembered_agent_that_is_gone_falls_back() {
    assert_eq!(initial_index(&index_chips(), "last", Some("gemini")), 0);
}

#[test]
fn none_pins_the_shell() {
    assert_eq!(initial_index(&index_chips(), "none", Some("codex")), 0);
}

#[test]
fn a_named_default_wins() {
    assert_eq!(initial_index(&index_chips(), "claude", Some("codex")), 1);
}

// -- SkipPermissionFlagsTest --------------------------------------------------

fn overrides(kind: &str, argv: &[&str]) -> Vec<(String, Vec<String>)> {
    vec![(kind.to_string(), argv.iter().map(|a| a.to_string()).collect())]
}

#[test]
fn a_known_agent_reports_its_own_spelling() {
    assert_eq!(agents::skip_permission_flags("claude", &[]), vec!["--dangerously-skip-permissions"]);
    assert_eq!(agents::skip_permission_flags("codex", &[]), vec!["--dangerously-bypass-approvals-and-sandbox"]);
}

#[test]
fn an_agent_with_no_known_flag_reports_nothing() {
    assert!(agents::skip_permission_flags("opencode", &[]).is_empty());
    assert!(!agents::can_skip_permissions("opencode", &[]));
}

#[test]
fn a_plain_shell_is_never_skippable() {
    assert!(agents::skip_permission_flags("", &[]).is_empty());
    assert!(!agents::can_skip_permissions("", &[]));
}

#[test]
fn config_teaches_the_toggle_an_agent_it_did_not_know() {
    let taught = overrides("gemini", &["--yolo"]);
    assert!(agents::can_skip_permissions("gemini", &taught));
    assert_eq!(agents::skip_permission_flags("gemini", &taught), vec!["--yolo"]);
}

#[test]
fn config_overrides_a_built_in_spelling() {
    assert_eq!(
        agents::skip_permission_flags("claude", &overrides("claude", &["--permission-mode", "bypass"])),
        vec!["--permission-mode", "bypass"]
    );
}

#[test]
fn an_empty_override_turns_the_toggle_off_for_that_agent() {
    assert!(!agents::can_skip_permissions("claude", &overrides("claude", &[])));
}

// -- AgentEnvTest -------------------------------------------------------------

// Python's `agent_env()` built the child's environment without the plugin
// variables. Rust's `spawn_agent` removes `PLUGIN_VARIABLES` from the child's
// inherited environment instead, so the list is what is tested.
#[test]
fn plugin_variables_do_not_leak_into_the_child() {
    assert!(PLUGIN_VARIABLES.contains(&"HERDR_PLUGIN_ID"));
    assert!(PLUGIN_VARIABLES.contains(&"HERDR_PANE_ID"));
    // The socket is how the child reaches Herdr, so it has to survive.
    assert!(!PLUGIN_VARIABLES.contains(&"HERDR_SOCKET_PATH"));
}

// -- agents you add -----------------------------------------------------------

#[test]
fn an_added_agent_is_drawn_as_the_agent_it_is_like() {
    assert_eq!(Agent::custom("agp", "agp", "claude").look(), "claude");
    assert_eq!(Agent::custom("agp", "agp", "").look(), "agp");
    assert_eq!(Agent::new("codex", "codex").look(), "codex");
}

#[test]
fn an_added_agent_takes_the_flags_of_the_agent_it_is_like() {
    let agp = Agent::custom("agp", "agp", "claude");
    assert_eq!(agents::skip_flags_for(&agp, &[]), vec!["--dangerously-skip-permissions"]);
    assert!(agents::skip_flags_for(&Agent::custom("agp", "agp", ""), &[]).is_empty());
    assert!(agents::skip_flags_for(&Agent::new("", "shell"), &[]).is_empty());
    assert_eq!(agents::skip_flags_for(&Agent::new("codex", "codex"), &[]).len(), 1);
}

#[test]
fn config_can_teach_an_added_agent_a_flag_of_its_own() {
    let agp = Agent::custom("agp", "agp", "claude");
    assert_eq!(agents::skip_flags_for(&agp, &overrides("agp", &["--yolo"])), vec!["--yolo"]);
    assert!(agents::skip_flags_for(&agp, &overrides("agp", &[])).is_empty());
    // and what it teaches the agent it is like reaches it too
    assert_eq!(agents::skip_flags_for(&agp, &overrides("claude", &["-y"])), vec!["-y"]);
}

#[test]
fn an_argument_is_quoted_only_when_a_shell_would_split_it() {
    assert_eq!(agents::shell_quote("--dangerously-skip-permissions"), "--dangerously-skip-permissions");
    assert_eq!(agents::shell_quote("--model=opus-4.1"), "--model=opus-4.1");
    assert_eq!(agents::shell_quote("two words"), "'two words'");
    assert_eq!(agents::shell_quote("it's"), r"'it'\''s'");
    assert_eq!(agents::shell_quote("$HOME"), "'$HOME'");
    assert_eq!(agents::shell_quote(""), "''");
}

#[test]
fn the_command_is_typed_as_written_and_the_extras_follow() {
    assert_eq!(agents::command_line(" agp codex ", &[]), "agp codex");
    let extra = vec!["--yolo".to_string(), "a b".to_string()];
    assert_eq!(agents::command_line("claude -p 'hi there'", &extra), "claude -p 'hi there' --yolo 'a b'");
}

#[test]
fn a_command_is_read_for_the_agent_it_starts() {
    assert_eq!(agents::kind_of_command("claude --model opus"), "claude");
    assert_eq!(agents::kind_of_command("agp codex --full-auto"), "codex");
    assert_eq!(agents::kind_of_command("/opt/homebrew/bin/cursor-agent"), "cursor");
    assert_eq!(agents::kind_of_command("agp"), "");
    assert_eq!(agents::kind_of_command(""), "");
}

#[test]
fn the_shell_is_found_wherever_the_row_has_it() {
    let mut chips = index_chips();
    let shell = chips.remove(0);
    chips.push(shell);
    let last = chips.len() - 1;
    assert_eq!(agents::shell_index(&chips), last);
    assert_eq!(initial_index(&chips, "last", None), last);
    assert_eq!(initial_index(&chips, "none", Some("claude")), last);
    assert_eq!(initial_index(&chips, "last", Some("gone")), last);
    assert_eq!(initial_index(&chips, "last", Some("claude")), agents::index_of(&chips, Some("claude")));
}

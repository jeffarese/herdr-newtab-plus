//! The agent row as it was arranged, and the file it is kept in.

use crate::agents::{self, Agent};
use crate::config::Agents;
use crate::roster::{clean_command, clean_name, custom_of, Custom, Roster};
use crate::testutil::*;

struct RowFile {
    _dir: TempDir,
    path: String,
}

impl RowFile {
    fn new() -> RowFile {
        let dir = TempDir::new();
        let path = dir.join("agents.json");
        RowFile { _dir: dir, path }
    }

    fn holding(text: &str) -> RowFile {
        let file = RowFile::new();
        std::fs::write(&file.path, text).unwrap();
        file
    }

    fn roster(&self) -> Roster {
        Roster::new(Some(self.path.clone()))
    }
}

fn kinds(chips: &[Agent]) -> Vec<&str> {
    chips.iter().map(|chip| chip.kind.as_str()).collect()
}

fn agp() -> Agent {
    Agent::custom("agp", "agp", "claude")
}

#[test]
fn a_row_nobody_arranged_is_the_one_offered() {
    let mut roster = Roster::new(None);
    assert_eq!(roster.arrange(chips()), chips());
}

#[test]
fn no_file_and_a_broken_file_are_both_an_unarranged_row() {
    assert_eq!(RowFile::new().roster().arrange(chips()), chips());
    for junk in ["", "{", "[]", "\"order\"", r#"{"order": 3, "hidden": {}, "custom": "agp"}"#] {
        assert_eq!(RowFile::holding(junk).roster().arrange(chips()), chips(), "{:?}", junk);
    }
}

#[test]
fn the_order_is_the_one_it_was_left_in() {
    let file = RowFile::holding(r#"{"order": ["codex", "", "claude", "pi"]}"#);
    assert_eq!(kinds(&file.roster().arrange(chips())), vec!["codex", "", "claude", "pi"]);
}

#[test]
fn an_agent_the_order_never_saw_goes_after_the_ones_it_did() {
    let file = RowFile::holding(r#"{"order": ["pi", ""]}"#);
    assert_eq!(kinds(&file.roster().arrange(chips())), vec!["pi", "", "claude", "codex"]);
}

#[test]
fn a_name_in_the_order_that_is_gone_is_passed_over() {
    let file = RowFile::holding(r#"{"order": ["gemini", "codex", ""]}"#);
    assert_eq!(kinds(&file.roster().arrange(chips())), vec!["codex", "", "claude", "pi"]);
}

#[test]
fn a_hidden_agent_is_off_the_row_and_the_shell_never_is() {
    let file = RowFile::holding(r#"{"hidden": ["claude", "", "never-installed"]}"#);
    let mut roster = file.roster();
    assert_eq!(kinds(&roster.arrange(chips())), vec!["", "codex", "pi"]);
    assert_eq!(roster.hidden_offered(), vec!["claude"]); // the only one there is to bring back
}

#[test]
fn an_added_agent_joins_the_row() {
    let file = RowFile::holding(r#"{"custom": [{"name": "agp", "command": "agp", "like": "claude"}]}"#);
    let chips = file.roster().arrange(chips());
    assert_eq!(chips.last(), Some(&agp()));
}

#[test]
fn an_added_agent_with_an_offered_name_stands_in_its_place() {
    let file =
        RowFile::holding(r#"{"custom": [{"name": "claude", "command": "claude --model opus", "like": "claude"}]}"#);
    let chips = file.roster().arrange(chips());
    assert_eq!(kinds(&chips), vec!["", "claude", "codex", "pi"]);
    assert_eq!(chips[1].command.as_deref(), Some("claude --model opus"));
}

#[test]
fn an_added_kind_with_no_command_is_herdrs_own() {
    let file = RowFile::holding(r#"{"custom": [{"name": "gemini"}]}"#);
    assert_eq!(file.roster().arrange(chips()).last(), Some(&Agent::new("gemini", "gemini")));
}

#[test]
fn an_entry_that_could_not_run_is_dropped() {
    for entry in [r#"{"name": ""}"#, r#"{"name": "nothing-herdr-knows"}"#, r#"{"command": "agp"}"#, r#""agp""#, "7"] {
        assert!(custom_of(&json(entry)).is_none(), "{}", entry);
    }
}

#[test]
fn a_like_herdr_does_not_know_is_like_nothing() {
    let custom = custom_of(&json(r#"{"name": "agp", "command": "agp", "like": "skynet"}"#)).unwrap();
    assert_eq!(custom.like, "");
}

#[test]
fn names_and_commands_are_one_clean_line() {
    assert_eq!(clean_name("  agp\n"), "agp");
    assert_eq!(clean_command(" agp\tcodex\n"), "agp codex");
}

#[test]
fn moving_the_chips_is_written_down() {
    let file = RowFile::new();
    let mut roster = file.roster();
    let mut chips = roster.arrange(chips());
    chips.swap(0, 1);
    roster.reorder(&chips);
    roster.save();
    assert_eq!(kinds(&file.roster().arrange(self::chips())), vec!["claude", "", "codex", "pi"]);
}

#[test]
fn a_row_that_was_not_touched_writes_nothing() {
    let file = RowFile::new();
    let mut roster = file.roster();
    roster.arrange(chips());
    roster.save();
    assert!(!std::path::Path::new(&file.path).exists());
}

#[test]
fn taking_an_offered_agent_off_hides_it_and_an_added_one_is_forgotten() {
    let file = RowFile::new();
    let mut roster = file.roster();
    let mut chips = roster.arrange(chips());
    chips.push(agp());
    roster.keep(&agp(), &chips);
    assert_eq!(roster.custom, vec![Custom { name: "agp".into(), command: "agp".into(), like: "claude".into() }]);

    chips.retain(|chip| chip.kind != "agp" && chip.kind != "claude");
    roster.remove("agp", &chips);
    roster.remove("claude", &chips);
    assert!(roster.custom.is_empty());
    assert_eq!(roster.hidden, vec!["claude"]);
    roster.save();
    assert_eq!(kinds(&file.roster().arrange(self::chips())), vec!["", "codex", "pi"]);
}

#[test]
fn keeping_an_agent_again_unhides_it() {
    let mut roster = Roster::new(None);
    let mut chips = roster.arrange(chips());
    let claude = chips.remove(1);
    roster.remove("claude", &chips);
    chips.insert(1, claude.clone());
    roster.keep(&claude, &chips);
    assert!(roster.hidden.is_empty());
    assert!(roster.custom.is_empty());
}

#[test]
fn the_file_is_private_and_reads_back_the_same() {
    use std::os::unix::fs::PermissionsExt;
    let file = RowFile::new();
    let mut roster = file.roster();
    let mut chips = roster.arrange(chips());
    chips.insert(2, agp());
    roster.keep(&agp(), &chips);
    roster.save();
    let mode = std::fs::metadata(&file.path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    let again = file.roster();
    assert_eq!(again.order, vec!["", "claude", "agp", "codex", "pi"]);
    assert_eq!(again.custom, roster.custom);
}

#[test]
fn the_config_can_add_agents_too() {
    let config = config(
        r#"{"agents": ["claude"], "custom_agents": [
            {"name": "agp", "command": "agp", "like": "claude"},
            {"name": "agp", "command": "twice"},
            {"name": "claude", "command": "claude --model opus"},
            {"name": "nope"}, "junk"]}"#,
    );
    assert_eq!(config.custom_agents.len(), 2);
    let offered = agents::offered(&Agents::Listed(vec!["claude".into()]), &config.custom_agents);
    assert_eq!(kinds(&offered), vec!["", "claude", "agp"]);
    assert_eq!(offered[1].command.as_deref(), Some("claude --model opus"));
    assert_eq!(offered[2], agp());
}

#[test]
fn an_agent_from_the_config_can_be_taken_off_like_any_other() {
    let config = config(r#"{"agents": [], "custom_agents": [{"name": "agp", "command": "agp"}]}"#);
    let mut roster = Roster::new(None);
    let mut chips = roster.arrange(agents::offered(&config.agents, &config.custom_agents));
    chips.retain(|chip| chip.kind != "agp");
    roster.remove("agp", &chips);
    assert_eq!(roster.hidden, vec!["agp"]);
}

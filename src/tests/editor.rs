//! The form an agent is added or changed in.

use crate::agents::Agent;
use crate::editor::{like_choices, Editor, LineEdit, Step, COMMAND, LIKE, NAME};

fn typed(editor: &mut Editor, text: &str) {
    editor.insert(text);
}

mod line {
    use super::*;

    #[test]
    fn text_goes_in_at_the_cursor() {
        let mut line = LineEdit::new("ac");
        line.key("left");
        line.insert("b");
        assert_eq!((line.text.as_str(), line.cursor), ("abc", 2));
    }

    #[test]
    fn the_cursor_stays_inside_the_text() {
        let mut line = LineEdit::new("é");
        line.key("right");
        assert_eq!(line.cursor, 1);
        line.key("left");
        line.key("left");
        assert_eq!(line.cursor, 0);
        line.key("end");
        assert_eq!(line.cursor, 1);
        line.key("home");
        assert_eq!(line.cursor, 0);
    }

    #[test]
    fn deleting_takes_whole_characters() {
        let mut line = LineEdit::new("añb");
        line.key("left");
        line.key("backspace");
        assert_eq!(line.text, "ab");
        line.key("delete");
        assert_eq!(line.text, "a");
        line.key("delete"); // nothing after the cursor
        line.key("home");
        line.key("backspace"); // nothing before it
        assert_eq!(line.text, "a");
    }

    #[test]
    fn ctrl_w_takes_a_word_and_ctrl_u_the_line() {
        let mut line = LineEdit::new("claude --model opus ");
        line.key("ctrl+w");
        assert_eq!(line.text, "claude --model ");
        line.key("ctrl+k");
        assert_eq!(line.text, "claude --model ");
        line.key("ctrl+u");
        assert_eq!((line.text.as_str(), line.cursor), ("", 0));
    }

    #[test]
    fn a_pasted_newline_is_a_space_and_control_bytes_are_dropped() {
        let mut line = LineEdit::default();
        line.insert("a\nb\x07c");
        assert_eq!(line.text, "a bc");
    }

    #[test]
    fn a_key_that_is_not_the_lines_is_left_alone() {
        assert!(!LineEdit::new("a").key("f5"));
    }
}

#[test]
fn a_name_by_itself_is_run_as_the_command() {
    let mut form = Editor::adding();
    typed(&mut form, " agp ");
    assert_eq!(form.agent(), Ok(Agent::custom("agp", "agp", "")));
}

#[test]
fn the_fields_go_round_in_both_directions() {
    let mut form = Editor::adding();
    assert_eq!(form.field, NAME);
    form.handle_key("tab");
    assert_eq!(form.field, COMMAND);
    form.handle_key("down");
    assert_eq!(form.field, LIKE);
    form.handle_key("tab");
    assert_eq!(form.field, NAME);
    form.handle_key("shift+tab");
    assert_eq!(form.field, LIKE);
    form.handle_key("up");
    assert_eq!(form.field, COMMAND);
}

#[test]
fn like_is_read_off_the_command_until_it_is_picked() {
    let mut form = Editor::adding();
    typed(&mut form, "review");
    form.handle_key("tab");
    typed(&mut form, "/opt/bin/codex --full-auto");
    assert_eq!(form.like(), "codex");
    form.handle_key("tab");
    form.handle_key("backspace");
    assert_eq!(form.like(), "");
    assert_eq!(form.agent(), Ok(Agent::custom("review", "/opt/bin/codex --full-auto", "")));
}

#[test]
fn the_arrows_step_through_every_kind_and_back_to_nothing() {
    let mut form = Editor::adding();
    typed(&mut form, "agp");
    form.field = LIKE;
    let choices = like_choices();
    assert_eq!(choices[0], "");
    for expected in choices.iter().skip(1).chain(std::iter::once(&"")) {
        form.handle_key("right");
        assert_eq!(form.like(), *expected);
    }
    form.handle_key("left");
    assert_eq!(form.like(), *choices.last().unwrap());
}

#[test]
fn a_letter_goes_to_the_next_kind_that_starts_with_it() {
    let mut form = Editor::adding();
    form.field = LIKE;
    typed(&mut form, "c");
    assert_eq!(form.like(), "claude");
    typed(&mut form, "C");
    assert_eq!(form.like(), "codex");
    typed(&mut form, "!");
    assert_eq!(form.like(), "codex");
    assert_eq!(form.name.text, ""); // and none of it was typed into the name
}

#[test]
fn enter_saves_and_escape_cancels_from_any_field() {
    for field in [NAME, COMMAND, LIKE] {
        let mut form = Editor::adding();
        form.field = field;
        assert_eq!(form.handle_key("enter"), Step::Save);
        assert_eq!(form.handle_key("esc"), Step::Cancel);
        assert_eq!(form.handle_key("left"), Step::Stay);
    }
}

#[test]
fn a_form_that_cannot_be_an_agent_says_why() {
    let mut form = Editor::adding();
    assert!(form.agent().is_err());
    typed(&mut form, "Shell");
    assert!(form.agent().unwrap_err().contains("shell"));
    form.name = LineEdit::new(&"x".repeat(25));
    assert!(form.agent().unwrap_err().contains("24"));
}

#[test]
fn typing_clears_what_was_wrong() {
    let mut form = Editor::adding();
    form.error = "give it a name first".to_string();
    typed(&mut form, "a");
    assert_eq!(form.error, "");
}

#[test]
fn a_kind_herdr_knows_with_no_command_of_its_own_is_herdrs() {
    let mut form = Editor::adding();
    typed(&mut form, "codex");
    assert!(form.is_builtin());
    assert_eq!(form.agent(), Ok(Agent::new("codex", "codex")));
    form.handle_key("tab");
    typed(&mut form, "codex");
    assert_eq!(form.agent(), Ok(Agent::new("codex", "codex")));
    typed(&mut form, " --full-auto");
    assert_eq!(form.agent(), Ok(Agent::custom("codex", "codex --full-auto", "codex")));
}

#[test]
fn an_added_agent_opens_as_it_was_saved() {
    let form = Editor::editing(&Agent::custom("agp", "agp codex", "claude"));
    assert_eq!(form.original.as_deref(), Some("agp"));
    assert_eq!((form.name.text.as_str(), form.command.text.as_str()), ("agp", "agp codex"));
    assert_eq!(form.like(), "claude"); // what was picked, not what the command would suggest
    assert_eq!(form.field, NAME);
    assert!(!form.is_new());
}

#[test]
fn one_of_herdrs_own_opens_on_its_command_ready_for_arguments() {
    let form = Editor::editing(&Agent::new("claude", "claude"));
    assert_eq!(form.command.text, "claude");
    assert_eq!(form.command.cursor, 6);
    assert_eq!(form.field, COMMAND);
    assert!(form.is_builtin());
}

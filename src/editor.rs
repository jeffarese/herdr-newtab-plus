//! The form an agent is added or changed in.
//!
//! Three fields, and the first is enough: a name by itself is run as the
//! command, so adding `agp` is typing `agp` and pressing Enter. The command
//! is for when the two differ -- `claude --model opus` under the name `opus`
//! -- and `like` says which agent that command ends up starting, so the chip
//! can wear its logo and ^Y knows which flag turns its prompts off.

use crate::agents::{is_known, kind_of_command, Agent, KNOWN, PREFERRED};
use crate::roster::{clean_command, clean_name};

/// One line of text and a cursor in it, counted in characters.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LineEdit {
    pub text: String,
    pub cursor: usize,
}

fn byte_at(text: &str, index: usize) -> usize {
    text.char_indices().nth(index).map(|(i, _)| i).unwrap_or(text.len())
}

impl LineEdit {
    pub fn new(text: &str) -> LineEdit {
        LineEdit { text: text.to_string(), cursor: text.chars().count() }
    }

    fn len(&self) -> usize {
        self.text.chars().count()
    }

    pub fn insert(&mut self, text: &str) {
        let cleaned: String = text.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).collect();
        let cleaned: String = cleaned.chars().filter(|&c| c >= ' ' && c != '\x7f').collect();
        let at = byte_at(&self.text, self.cursor);
        self.text.insert_str(at, &cleaned);
        self.cursor += cleaned.chars().count();
    }

    pub fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let (start, end) = (byte_at(&self.text, self.cursor - 1), byte_at(&self.text, self.cursor));
        self.text.replace_range(start..end, "");
        self.cursor -= 1;
    }

    pub fn delete(&mut self) {
        if self.cursor >= self.len() {
            return;
        }
        let (start, end) = (byte_at(&self.text, self.cursor), byte_at(&self.text, self.cursor + 1));
        self.text.replace_range(start..end, "");
    }

    /// Back to the start of the word the cursor is in or after.
    pub fn delete_word(&mut self) {
        let chars: Vec<char> = self.text.chars().take(self.cursor).collect();
        let mut cut = chars.len();
        while cut > 0 && chars[cut - 1] == ' ' {
            cut -= 1;
        }
        while cut > 0 && chars[cut - 1] != ' ' {
            cut -= 1;
        }
        let (start, end) = (byte_at(&self.text, cut), byte_at(&self.text, self.cursor));
        self.text.replace_range(start..end, "");
        self.cursor = cut;
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
    }

    /// Whether the key was one this line takes.
    pub fn key(&mut self, name: &str) -> bool {
        match name {
            "left" | "ctrl+b" => self.cursor = self.cursor.saturating_sub(1),
            "right" | "ctrl+f" => self.cursor = (self.cursor + 1).min(self.len()),
            "home" | "ctrl+a" => self.cursor = 0,
            "end" | "ctrl+e" => self.cursor = self.len(),
            "backspace" => self.backspace(),
            "delete" => self.delete(),
            "ctrl+w" | "alt+backspace" => self.delete_word(),
            "ctrl+u" => self.clear(),
            "ctrl+k" => {
                let at = byte_at(&self.text, self.cursor);
                self.text.truncate(at);
            }
            _ => return false,
        }
        true
    }
}

pub const NAME: usize = 0;
pub const COMMAND: usize = 1;
pub const LIKE: usize = 2;
pub const FIELDS: usize = 3;

/// The longest name a chip is given room for.
pub const MAX_NAME: usize = 24;

/// What a key did to the form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Stay,
    Cancel,
    Save,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Editor {
    /// The chip being changed, by `Agent::kind`; None when adding one.
    pub original: Option<String>,
    pub name: LineEdit,
    pub command: LineEdit,
    /// The kind picked in the third field. Until one is, it is read off the
    /// command, which is right often enough to never need the field.
    like: Option<String>,
    pub field: usize,
    pub error: String,
}

/// What the third field moves through: nothing, then every kind Herdr knows,
/// the ones reached for most first.
pub fn like_choices() -> Vec<&'static str> {
    let mut kinds: Vec<&'static str> = vec![""];
    kinds.extend(PREFERRED.iter().copied());
    let mut rest: Vec<&'static str> = KNOWN.iter().map(|(kind, _)| *kind).filter(|k| !PREFERRED.contains(k)).collect();
    rest.sort_unstable();
    kinds.extend(rest);
    kinds
}

impl Editor {
    pub fn adding() -> Editor {
        Editor {
            original: None,
            name: LineEdit::default(),
            command: LineEdit::default(),
            like: None,
            field: NAME,
            error: String::new(),
        }
    }

    /// The form filled in from a chip. One Herdr starts itself is shown as
    /// the command it would be, with the cursor where arguments go.
    pub fn editing(agent: &Agent) -> Editor {
        let (command, field, like) = match &agent.command {
            Some(command) => (command.clone(), NAME, Some(agent.like.clone())),
            None => (agent.kind.clone(), COMMAND, None),
        };
        Editor {
            original: Some(agent.kind.clone()),
            name: LineEdit::new(&agent.label),
            command: LineEdit::new(&command),
            like,
            field,
            error: String::new(),
        }
    }

    pub fn is_new(&self) -> bool {
        self.original.is_none()
    }

    pub fn name_text(&self) -> String {
        clean_name(&self.name.text)
    }

    /// What will be typed into the shell: the command, or the name when the
    /// command was left empty.
    pub fn command_text(&self) -> String {
        let command = clean_command(&self.command.text);
        if command.is_empty() {
            self.name_text()
        } else {
            command
        }
    }

    /// Whether this is an agent Herdr starts itself: a kind it knows, with
    /// no command but its own name.
    pub fn is_builtin(&self) -> bool {
        let name = self.name_text();
        is_known(&name) && self.command_text() == name
    }

    /// The kind it takes after: the one picked, else the one its command names.
    pub fn like(&self) -> String {
        match &self.like {
            Some(like) => like.clone(),
            None => kind_of_command(&self.command_text()).to_string(),
        }
    }

    fn step_like(&mut self, delta: isize) {
        let choices = like_choices();
        let current = self.like();
        let at = choices.iter().position(|kind| *kind == current).unwrap_or(0) as isize;
        let next = (at + delta).rem_euclid(choices.len() as isize) as usize;
        self.like = Some(choices[next].to_string());
    }

    /// A letter in the third field goes to the next kind that starts with it.
    fn seek_like(&mut self, text: &str) {
        let Some(letter) = text.chars().next().map(|c| c.to_ascii_lowercase()) else { return };
        let choices = like_choices();
        let current = self.like();
        let at = choices.iter().position(|kind| *kind == current).unwrap_or(0);
        for offset in 1..=choices.len() {
            let candidate = choices[(at + offset) % choices.len()];
            if candidate.starts_with(letter) {
                self.like = Some(candidate.to_string());
                return;
            }
        }
    }

    pub fn insert(&mut self, text: &str) {
        self.error.clear();
        match self.field {
            NAME => self.name.insert(text),
            COMMAND => self.command.insert(text),
            LIKE => self.seek_like(text),
            _ => {}
        }
    }

    pub fn handle_key(&mut self, name: &str) -> Step {
        match name {
            "esc" => return Step::Cancel,
            "enter" => return Step::Save,
            "tab" | "down" | "ctrl+n" => self.field = (self.field + 1) % FIELDS,
            "shift+tab" | "up" | "ctrl+p" => self.field = (self.field + FIELDS - 1) % FIELDS,
            _ => {
                self.error.clear();
                match self.field {
                    NAME => {
                        self.name.key(name);
                    }
                    COMMAND => {
                        self.command.key(name);
                    }
                    _ => match name {
                        "left" | "ctrl+b" => self.step_like(-1),
                        "right" | "ctrl+f" => self.step_like(1),
                        "backspace" | "delete" | "ctrl+u" => self.like = Some(String::new()),
                        _ => {}
                    },
                }
            }
        }
        Step::Stay
    }

    /// The chip the form describes, or what is wrong with it.
    pub fn agent(&self) -> Result<Agent, String> {
        let name = self.name_text();
        if name.is_empty() {
            return Err("give it a name first".to_string());
        }
        if name.chars().count() > MAX_NAME {
            return Err(format!("a name is at most {} characters", MAX_NAME));
        }
        if name.eq_ignore_ascii_case("shell") {
            return Err("shell is the plain shell's name".to_string());
        }
        if self.is_builtin() {
            return Ok(Agent::new(&name, &name));
        }
        Ok(Agent::custom(&name, &self.command_text(), &self.like()))
    }
}

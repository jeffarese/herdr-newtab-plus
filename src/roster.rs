//! The agent row as you arranged it.
//!
//! The row starts as what the machine offers: a plain shell, then every agent
//! Herdr can start that is installed here, or the list the config names. This
//! is what was done to it since, from inside the picker: the order the chips
//! were moved into, the ones taken off, and the ones added that Herdr does
//! not start itself -- a wrapper, an alias, an agent with arguments.
//!
//! Kept in the state directory beside the recent folders, for the reason the
//! create mode is: a row you arrange with the keys is a preference you set by
//! using it, not a file you go and edit.

use crate::agents::{is_known, Agent, NONE};
use crate::pyjson::{self, Map, Value};
use crate::state::write_atomically;

/// An agent added by hand.
///
/// An empty command on a kind Herdr knows is that kind, offered whether or not
/// its executable was found: the way back for an agent that is installed
/// somewhere the picker does not look.
#[derive(Clone, Debug, PartialEq)]
pub struct Custom {
    pub name: String,
    pub command: String,
    pub like: String,
}

impl Custom {
    pub fn agent(&self) -> Agent {
        if self.command.is_empty() {
            return Agent::new(&self.name, &self.name);
        }
        Agent::custom(&self.name, &self.command, &self.like)
    }

    /// The entry that brings this chip back, when it is one that was added.
    pub fn of(agent: &Agent) -> Option<Custom> {
        let command = agent.command.as_ref()?;
        Some(Custom { name: agent.kind.clone(), command: command.clone(), like: agent.like.clone() })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Roster {
    pub path: Option<String>,
    /// Chips by `Agent::kind`, in the order they were left in. One the row
    /// gains later -- an agent installed since -- goes after these.
    pub order: Vec<String>,
    /// Offered by the machine or the config, and taken off the row.
    pub hidden: Vec<String>,
    pub custom: Vec<Custom>,
    /// What the row held before any of the above, so taking a chip off knows
    /// whether there is something to hide or only something to forget.
    offered: Vec<String>,
    dirty: bool,
}

fn strings(value: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in value.list_or_empty() {
        if let Some(text) = item.as_str() {
            if !out.iter().any(|seen| seen == text) {
                out.push(text.to_string());
            }
        }
    }
    out
}

/// One `{"name", "command", "like"}` object, or None when it is not usable.
pub fn custom_of(value: &Value) -> Option<Custom> {
    value.as_dict()?;
    let name = value.get("name").as_str().map(clean_name).filter(|name| !name.is_empty())?;
    let command = value.get("command").as_str().map(clean_command).unwrap_or_default();
    let like = value.get("like").as_str().filter(|like| is_known(like)).unwrap_or("").to_string();
    if command.is_empty() && !is_known(&name) {
        return None;
    }
    Some(Custom { name, command, like })
}

/// A chip's name: one line, no control characters, no space at either end.
pub fn clean_name(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string()
}

/// A command is typed into a shell, so it has to be one line.
pub fn clean_command(command: &str) -> String {
    command.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string()
}

impl Roster {
    pub fn new(path: Option<String>) -> Roster {
        let mut roster = Roster { path, ..Default::default() };
        roster.load();
        roster
    }

    fn load(&mut self) {
        let Some(path) = self.path.as_deref() else { return };
        let Ok(data) = std::fs::read(path) else { return };
        let Ok(text) = String::from_utf8(data) else { return };
        let Ok(Value::Dict(data)) = pyjson::loads(&text) else { return };
        let field = |key: &str| data.get(key).cloned().unwrap_or(Value::Null);
        self.order = strings(&field("order"));
        self.hidden = strings(&field("hidden")).into_iter().filter(|kind| kind != NONE).collect();
        let custom = field("custom");
        for item in custom.list_or_empty() {
            if let Some(custom) = custom_of(item) {
                if !self.custom.iter().any(|seen| seen.name == custom.name) {
                    self.custom.push(custom);
                }
            }
        }
    }

    /// The row to show: `offered` with the added agents put in, the hidden
    /// ones taken out, and everything in the order it was left in.
    ///
    /// An added agent with the name of an offered one stands in its place:
    /// that is how `claude` becomes `claude --model opus`.
    pub fn arrange(&mut self, offered: Vec<Agent>) -> Vec<Agent> {
        self.offered = offered.iter().map(|chip| chip.kind.clone()).collect();
        let mut chips = offered;
        for custom in &self.custom {
            let agent = custom.agent();
            match chips.iter_mut().find(|chip| chip.kind == agent.kind) {
                Some(slot) => *slot = agent,
                None => chips.push(agent),
            }
        }
        chips.retain(|chip| chip.is_none() || !self.hidden.contains(&chip.kind));
        let rank = |chip: &Agent| self.order.iter().position(|kind| *kind == chip.kind).unwrap_or(usize::MAX);
        chips.sort_by_key(rank); // stable: what the order does not name keeps its place, after
        chips
    }

    /// Offered agents that were taken off the row, for the form to name.
    pub fn hidden_offered(&self) -> Vec<String> {
        self.hidden.iter().filter(|kind| self.offered.contains(kind)).cloned().collect()
    }

    pub fn is_hidden(&self, kind: &str) -> bool {
        self.hidden.iter().any(|hidden| hidden == kind)
    }

    /// The chips were moved: this is their order now.
    pub fn reorder(&mut self, chips: &[Agent]) {
        let order: Vec<String> = chips.iter().map(|chip| chip.kind.clone()).collect();
        if order != self.order {
            self.order = order;
            self.dirty = true;
        }
    }

    /// A chip was taken off the row. One the machine offers is hidden, so it
    /// stays off; one that was only ever added is forgotten.
    pub fn remove(&mut self, kind: &str, chips: &[Agent]) {
        self.custom.retain(|custom| custom.name != kind);
        if self.offered.iter().any(|offered| offered == kind) && !self.is_hidden(kind) {
            self.hidden.push(kind.to_string());
        }
        self.dirty = true;
        self.reorder(chips);
    }

    /// A chip was added, or changed: remember how to make it again.
    ///
    /// A chip Herdr starts itself needs remembering only when the machine
    /// would not have offered it.
    pub fn keep(&mut self, agent: &Agent, chips: &[Agent]) {
        self.hidden.retain(|hidden| *hidden != agent.kind);
        self.custom.retain(|custom| custom.name != agent.kind);
        match Custom::of(agent) {
            Some(custom) => self.custom.push(custom),
            None if !self.offered.contains(&agent.kind) => {
                self.custom.push(Custom { name: agent.kind.clone(), command: String::new(), like: String::new() })
            }
            None => {}
        }
        self.dirty = true;
        self.reorder(chips);
    }

    /// The file's contents.
    pub fn payload(&self) -> String {
        let list = |items: &[String]| Value::List(items.iter().map(|item| Value::str(item.clone())).collect());
        let mut payload = Map::new();
        payload.insert("version", Value::Int(1));
        payload.insert("order", list(&self.order));
        payload.insert("hidden", list(&self.hidden));
        let custom = self
            .custom
            .iter()
            .map(|custom| {
                let mut map = Map::new();
                map.insert("name", Value::str(custom.name.clone()));
                map.insert("command", Value::str(custom.command.clone()));
                map.insert("like", Value::str(custom.like.clone()));
                Value::Dict(map)
            })
            .collect();
        payload.insert("custom", Value::List(custom));
        pyjson::dumps(&Value::Dict(payload), false)
    }

    /// A no-op unless the row was changed, so a picker that only picked never
    /// writes the file.
    pub fn save(&mut self) {
        let Some(path) = self.path.clone() else { return };
        if !self.dirty {
            return;
        }
        if write_atomically(&path, self.payload().as_bytes()).is_ok() {
            self.dirty = false;
        }
    }
}

//! herdr-newtab-plus: a new tab that asks which folder, and which agent, first.

mod agents;
mod app;
mod cli;
mod client;
mod config;
mod editor;
mod fuzzy;
mod fxhash;
mod icons;
mod keys;
mod lookups;
mod paint;
mod par;
mod paths;
mod proc;
mod pyjson;
mod pyos;
mod pystr;
mod render;
mod roster;
mod sequences;
mod session;
mod state;
mod term;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod testutil;
mod textutil;
mod theme;
#[rustfmt::skip]
mod unicode_tables;

fn main() {
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let code = cli::main(args);
    std::process::exit(code);
}

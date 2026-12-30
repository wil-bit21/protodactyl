mod apply;
mod capture;
#[allow(clippy::module_inception)]
mod commands;
mod common;
mod compare;
mod compare_photo;
mod component;
mod compose;
mod config;
mod context;
mod device;
mod diff;
mod flow;
mod flutter;
mod gradle_wire;
mod guide;
mod history;
pub mod html;
mod html_motion;
mod icon;
mod import;
mod import_all;
mod init;
mod inspect;
mod kit;
mod mcp;
mod migrate;
mod node;
mod outline;
mod photo;
mod play;
mod render;
mod report;
mod rn;
mod scaffold;
mod schema;
mod screen;
mod serve;
mod shared;
pub(crate) mod sheet;
mod sketch;
mod snippet;
mod state;
mod terminal_text;
mod token;
mod validate;

use crate::cli::{Cli, Command};

pub use common::record_label;

pub fn run(cli: Cli) -> i32 {
    let json = cli.json;
    let project = cli.project;
    match cli.command {
        Command::Init(args) => init::run(json, project, args),
        Command::Schema(args) => schema::run(json, args),
        Command::Validate => validate::run(json, project),
        Command::Screen(command) => screen::run(json, project, command),
        Command::State(command) => state::run(json, project, command),
        Command::Node(command) => node::run(json, project, command),
        Command::Annotation(command) => node::run_annotation(json, project, command),
        Command::Token(command) => token::run(json, project, command),
        Command::Component(command) => component::run(json, project, command),
        Command::Icon(command) => icon::run(json, command),
        Command::Photo(command) => photo::run(json, command),
        Command::Snippet(command) => snippet::run(json, project, command),
        Command::Kit(command) => kit::run(json, command),
        Command::Config(command) => config::run(json, project, command),
        Command::Flow(command) => flow::run(json, project, command),
        Command::Device(command) => device::run(json, project, command),
        Command::Apply(args) => apply::run(json, project, args),
        Command::Sketch(args) => sketch::run(json, project, args),
        Command::Diff(args) => diff::run(json, project, args),
        Command::Mcp => mcp::run(json, project),
        Command::Undo(args) => history::run_undo(json, project, args),
        Command::Redo(args) => history::run_redo(json, project, args),
        Command::History(args) => history::run_history(json, project, args),
        Command::Play(args) => play::run(json, project, args),
        Command::Render(args) => render::run(json, project, args),
        Command::Inspect(args) => inspect::run(json, project, args),
        Command::Context(args) => context::run(json, project, args),
        Command::Guide(args) => guide::run(json, args),
        Command::Migrate(args) => migrate::run(json, project, args.dry_run),
        Command::Scaffold(command) => scaffold::run(json, project, command),
        Command::Capture(command) => capture::run(json, project, command),
        Command::Compare(args) => compare::run(json, project, args),
        Command::Import(command) => import::run(json, project, command),
        Command::Report(command) => report::run(json, project, command),
        Command::Serve(args) => serve::run(json, project, args),
        Command::Commands => commands::run(json),
    }
}

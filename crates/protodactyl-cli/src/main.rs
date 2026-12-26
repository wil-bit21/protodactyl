mod cli;
mod commands;
mod context;
mod output;
mod routes;
mod run;

use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::{CommandFactory, Parser};
use protodactyl_model::{ErrorCode, ProtodactylError};

fn main() {
    std::process::exit(run());
}

fn run() -> i32 {
    let json = std::env::args_os()
        .skip(1)
        .take_while(|arg| arg != "--")
        .any(|arg| arg == "--json");
    let argv: Vec<String> = std::env::args().collect();
    commands::record_label(&argv);
    match cli::Cli::try_parse() {
        Ok(parsed) => commands::run(parsed),
        Err(error) => {
            if !error.use_stderr() || matches!(error.kind(), ErrorKind::DisplayVersion) {
                let _ = error.print();
                return 0;
            }
            if json {
                return output::emit_err(true, &usage_error(&error));
            }
            let _ = error.print();
            if let Some(hint) = text_hint(&error) {
                eprintln!("hint: {hint}");
            }
            ErrorCode::Usage.exit_code()
        }
    }
}

fn usage_error(error: &clap::Error) -> ProtodactylError {
    let rendered = error.to_string();
    let mut lines = rendered.lines();
    let first = lines.next().unwrap_or_default();
    let first = first.strip_prefix("error: ").unwrap_or(first);
    let missing_subcommand = matches!(
        error.kind(),
        ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
    );
    let mut names: Vec<String> = Vec::new();
    let mut usage: Option<String> = None;
    let mut values: Vec<String> = Vec::new();
    let mut tips: Vec<String> = Vec::new();
    let body: Vec<&str> = if missing_subcommand {
        rendered.lines().collect()
    } else {
        lines.collect()
    };
    for line in body {
        let trimmed = line.trim();
        if trimmed.starts_with("Usage:") && usage.is_none() {
            usage = Some(trimmed.to_string());
        } else if trimmed.starts_with("[possible values") {
            values.push(trimmed.to_string());
        } else if trimmed.starts_with("tip:") {
            tips.push(trimmed.to_string());
        } else if matches!(error.kind(), ErrorKind::MissingRequiredArgument)
            && line.starts_with("  ")
            && !trimmed.is_empty()
        {
            names.push(trimmed.to_string());
        }
    }
    let usage = usage.map(|line| {
        let mut words = line.split_whitespace();
        let label = words.next().unwrap_or("Usage:");
        let _program = words.next();
        let rest: Vec<&str> = words.filter(|word| *word != "--json").collect();
        format!("{label} protodactyl {}", rest.join(" "))
            .trim_end()
            .to_string()
    });
    let path = command_path();
    let usage = usage.or_else(|| rendered_usage(&path));
    let command = if path.is_empty() {
        "protodactyl".to_string()
    } else {
        format!("protodactyl {}", path.join(" "))
    };
    let message = if missing_subcommand {
        format!("{command} requires a subcommand")
    } else if names.is_empty() {
        first.to_string()
    } else {
        format!("{first} {}", names.join(", "))
    };
    let mut hints: Vec<String> = Vec::new();
    hints.extend(json_node_hint(error, &path));
    hints.extend(usage);
    hints.extend(values);
    hints.extend(tips);
    if missing_subcommand || is_subcommand_problem(&message) {
        hints.extend(available_commands(&command));
    }
    hints.push(format!("run {command} --help"));
    ProtodactylError::new(ErrorCode::Usage, message).with_hint(hints.join("; "))
}

fn text_hint(error: &clap::Error) -> Option<String> {
    let error = usage_error(error);
    error
        .hint
        .as_deref()
        .and_then(|hint| {
            hint.split("; ")
                .find(|part| part.starts_with("available: ") || part.starts_with(NODE_ADD_HINT))
        })
        .map(str::to_string)
}

const NODE_ADD_HINT: &str = "node add takes --type, --id and --set";

fn json_node_hint(error: &clap::Error, path: &[String]) -> Option<String> {
    if error.kind() != ErrorKind::UnknownArgument || path != ["node", "add"] {
        return None;
    }
    let Some(ContextValue::String(argument)) = error.get(ContextKind::InvalidArg) else {
        return None;
    };
    let value: serde_json::Value = serde_json::from_str(argument.trim_matches('"')).ok()?;
    value.is_object().then(|| {
        format!(
            "{NODE_ADD_HINT}. To add a node written as JSON, use protodactyl apply with a node.add op (protodactyl schema op node.add shows one)"
        )
    })
}

fn rendered_usage(path: &[String]) -> Option<String> {
    let mut command = cli::Cli::command();
    command.build();
    for word in path {
        command = command.find_subcommand(word).cloned()?;
    }
    let text = command.render_usage().to_string();
    let line = text.lines().next()?.trim().to_string();
    line.starts_with("Usage:").then_some(line)
}

fn command_path() -> Vec<String> {
    let mut command = cli::Cli::command();
    let mut path: Vec<String> = Vec::new();
    for arg in std::env::args().skip(1).filter(|arg| !arg.starts_with('-')) {
        if let Some(next) = command.find_subcommand(&arg).cloned() {
            path.push(arg);
            command = next;
        }
    }
    path
}

fn is_subcommand_problem(message: &str) -> bool {
    message.starts_with("unrecognized subcommand") || message.contains("requires a subcommand")
}

fn available_commands(command: &str) -> Option<String> {
    let mut current = cli::Cli::command();
    for word in command.split_whitespace().skip(1) {
        current = current.find_subcommand(word).cloned()?;
    }
    let names: Vec<String> = current
        .get_subcommands()
        .filter(|sub| !sub.is_hide_set() && sub.get_name() != "help")
        .map(|sub| format!("{command} {}", sub.get_name()))
        .collect();
    if names.is_empty() {
        None
    } else {
        Some(format!("available: {}", names.join(", ")))
    }
}

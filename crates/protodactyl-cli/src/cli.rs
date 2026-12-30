use std::path::PathBuf;

use clap::builder::PossibleValuesParser;
use clap::{ArgGroup, Args, Parser, Subcommand, ValueEnum};
use protodactyl_model::Target;
use protodactyl_ops::store::ExpectRev;

const TRIGGER_VALUES: [&str; 5] = [
    "tap",
    "long-press",
    "swipe-left",
    "swipe-right",
    "after-delay",
];
const ACTION_VALUES: [&str; 6] = [
    "navigate",
    "back",
    "overlay",
    "close-overlay",
    "open-url",
    "set-state",
];
const POSITION_VALUES: [&str; 3] = ["center", "top", "bottom"];

#[derive(Debug, Parser)]
#[command(
    name = "protodactyl",
    version,
    about = "Local agent-first mockup tool: author screens as JSON, render them, and compare a built app against them",
    after_help = "Start with: protodactyl guide (the Start here page; protodactyl guide --topic all prints everything)    Then: protodactyl schema ops, protodactyl snippet list, protodactyl render --all"
)]
pub struct Cli {
    #[arg(
        long,
        global = true,
        help = "Print one JSON envelope on stdout ({ok, data, warnings} or {ok:false, error:{code, message, hint}}) instead of text"
    )]
    pub json: bool,
    #[arg(
        long,
        global = true,
        value_name = "DIR",
        help = "Folder that contains design/; default is the nearest parent of the working directory that has one"
    )]
    pub project: Option<PathBuf>,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    #[command(
        about = "Create design/ in the current folder (or --project DIR) with a starter token set; --kit adds components"
    )]
    Init(InitArgs),
    #[command(
        about = "Print the JSON Schema of a file kind (screen, tokens, ...) or of one node (schema node); schema ops lists every op with a one-line summary (--full for the whole JSON Schema) and schema op <name> shows one op in full"
    )]
    Schema(SchemaArgs),
    #[command(about = "Check every file in design/ and print errors and warnings with hints")]
    Validate,
    #[command(subcommand, about = "List, show, create, replace and edit screens")]
    Screen(ScreenCommand),
    #[command(
        subcommand,
        about = "Add, remove and edit the named states of a screen (loading, error, ...)"
    )]
    State(StateCommand),
    #[command(
        subcommand,
        about = "Add, edit, move, duplicate and remove nodes on a screen"
    )]
    Node(NodeCommand),
    #[command(subcommand, about = "Attach or remove a note on a node")]
    Annotation(AnnotationCommand),
    #[command(
        subcommand,
        about = "List, set, rename and remove design tokens, or export them as theme code"
    )]
    Token(TokenCommand),
    #[command(
        subcommand,
        about = "List, show, add, replace, edit and remove components"
    )]
    Component(ComponentCommand),
    #[command(
        subcommand,
        about = "List and edit the flow: which tap or gesture on which node goes to which screen"
    )]
    Flow(FlowCommand),
    #[command(subcommand, about = "List the device profiles or add a custom one")]
    Device(DeviceCommand),
    #[command(
        subcommand,
        about = "Find, print and export the bundled Lucide icons (use the name as an icon node's src)"
    )]
    Icon(IconCommand),
    #[command(
        subcommand,
        about = "Find, show and export the bundled public-domain photos (use photo:<id> or photo:<category>/<seed> as an image src)"
    )]
    Photo(PhotoCommand),
    #[command(
        subcommand,
        about = "List, preview and insert ready-made screen parts: app bar, tab bar, card, keyboard and more"
    )]
    Snippet(SnippetCommand),
    #[command(
        subcommand,
        about = "List the starter kits that protodactyl init --kit can start a project from"
    )]
    Kit(KitCommand),
    #[command(subcommand, about = "Change project settings in protodactyl.json")]
    Config(ConfigCommand),
    #[command(
        about = "Apply a JSON array of ops from a file (or - for stdin) as one all-or-nothing write"
    )]
    Apply(ApplyArgs),
    #[command(
        about = "Draw or change screens from a short indented sketch, then render what changed; the cheapest way to author. See protodactyl guide --topic sketch"
    )]
    Sketch(SketchArgs),
    #[command(
        about = "Show what changed in the design since a git version: a before and after picture and the changed lines of every screen"
    )]
    Diff(DiffArgs),
    #[command(
        about = "Serve the design tools over MCP on stdin and stdout, for agents that have no shell"
    )]
    Mcp,
    #[command(about = "Undo the most recent recorded write (CLI or editor)")]
    Undo(StepArgs),
    #[command(about = "Redo what undo took back")]
    Redo(StepArgs),
    #[command(about = "List what can be undone and redone, newest first")]
    History(HistoryArgs),
    #[command(about = "Draw a screen (or every screen) as a PNG or SVG image")]
    Render(RenderArgs),
    #[command(
        about = "Draw motion as a film strip: a screen as it opens, or what a tap on a linked node does"
    )]
    Play(PlayArgs),
    #[command(about = "Print a screen's resolved layout: the tree with the box of every node")]
    Inspect(InspectArgs),
    #[command(
        about = "Print what an engineer needs to build a screen: tree, boxes, tokens, assets and test ids"
    )]
    Context(ContextArgs),
    #[command(
        about = "Print the agent guide. With no flags it prints the Start here page, which lists every topic; --topic <name> prints one chapter and --topic all prints everything"
    )]
    Guide(GuideArgs),
    #[command(
        about = "Upgrade design/ files written by an older protodactyl to the current layout rules and report what moved"
    )]
    Migrate(MigrateArgs),
    #[command(
        subcommand,
        about = "Write a starter test or page that shows a screen in your app so it can be captured"
    )]
    Scaffold(ScaffoldCommand),
    #[command(
        subcommand,
        about = "Run your app for a screen and save a capture (screenshot plus element boxes)"
    )]
    Capture(CaptureCommand),
    #[command(
        about = "Compare a capture of your built app with the mockup and report the differences"
    )]
    Compare(CompareArgs),
    #[command(
        subcommand,
        about = "Turn a capture of a running app into a screen in design/"
    )]
    Import(ImportCommand),
    #[command(subcommand, about = "Open a saved compare report")]
    Report(ReportCommand),
    #[command(about = "Serve the visual editor for this project on localhost")]
    Serve(ServeArgs),
    #[command(
        hide = true,
        about = "Print every command with its arguments, for the editor's command palette"
    )]
    Commands,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum RenderFormat {
    Png,
    Svg,
}

#[derive(Debug, Clone, Args)]
pub struct RenderArgs {
    #[arg(
        value_name = "SCREEN",
        required_unless_present = "all",
        conflicts_with = "all",
        help = "screen id, optionally with a state as screen@state, e.g. home or home@loading"
    )]
    pub screen: Option<String>,
    #[arg(
        long,
        help = "render every screen and every state; files go to design/.protodactyl/renders or --out-dir"
    )]
    pub all: bool,
    #[arg(
        long,
        value_name = "FILE",
        conflicts_with = "all",
        help = "write the image here; default design/.protodactyl/renders/<screen>.png"
    )]
    pub out: Option<PathBuf>,
    #[arg(
        long,
        value_name = "DIR",
        requires = "all",
        help = "folder for the images of --all; default design/.protodactyl/renders"
    )]
    pub out_dir: Option<PathBuf>,
    #[arg(
        long,
        value_enum,
        help = "image format: png or svg; default png, or the extension of --out"
    )]
    pub format: Option<RenderFormat>,
    #[arg(
        long,
        help = "pixels per design unit, e.g. 2; default is the device density (2 or 3 on phones, so the PNG is large); --scale 1 gives a small PNG, enough for a quick look"
    )]
    pub scale: Option<f64>,
    #[arg(
        long,
        help = "draw the device frame and system UI (status bar, home indicator) around the screen; default is the screen content only"
    )]
    pub frame: bool,
    #[arg(
        long = "no-system-ui",
        action = clap::ArgAction::SetFalse,
        default_value_t = true,
        help = "with --frame, draw the frame without the status bar and navigation bar; has no effect without --frame"
    )]
    pub system_ui: bool,
    #[arg(
        long,
        help = "token mode to render, e.g. dark; default is the screen's mode or the first mode"
    )]
    pub mode: Option<String>,
    #[arg(
        long,
        help = "device id to render on, e.g. iphone-15; default is the screen's device"
    )]
    pub device: Option<String>,
    #[arg(
        long,
        help = "node id to outline in the image, e.g. card-burger; default none"
    )]
    pub highlight: Option<String>,
}

#[derive(Debug, Clone, Args)]
pub struct PlayArgs {
    #[arg(
        value_name = "TARGET",
        help = "a screen, e.g. home or home@loading, to see its entrances and loops; or a linked node, e.g. home/card, to see its press and the transition"
    )]
    pub target: String,
    #[arg(
        long,
        default_value_t = 6,
        value_parser = clap::value_parser!(u32).range(2..=24),
        help = "how many moments to draw, evenly spread"
    )]
    pub frames: u32,
    #[arg(
        long,
        value_parser = clap::value_parser!(u32).range(1..=10000),
        help = "how long to play, in milliseconds; default until everything is at rest, or one round of a loop"
    )]
    pub ms: Option<u32>,
    #[arg(
        long,
        help = "pixels per design unit; default fits the whole strip in one readable picture"
    )]
    pub scale: Option<f64>,
    #[arg(
        long,
        help = "token mode, e.g. dark; default is the screen's mode or the first mode"
    )]
    pub mode: Option<String>,
    #[arg(
        long,
        help = "device id, e.g. iphone-15; default is the screen's device"
    )]
    pub device: Option<String>,
    #[arg(
        long,
        value_name = "FILE",
        help = "write the PNG here; default design/.protodactyl/renders/_play-<target>.png"
    )]
    pub out: Option<PathBuf>,
}

#[derive(Debug, Subcommand)]
pub enum IconCommand {
    #[command(about = "Print every bundled icon name, one per line")]
    List,
    #[command(about = "Find icons by name, tag, alias or common word, best match first")]
    Search {
        #[arg(
            required = true,
            num_args = 1..,
            value_name = "WORD",
            help = "words to look for, for example: shopping cart"
        )]
        query: Vec<String>,
        #[arg(long, default_value_t = 20, help = "most results to print")]
        limit: usize,
    },
    #[command(
        about = "Print an icon as SVG, or write it with --out, to use the same icon in app code"
    )]
    Show {
        #[arg(help = "icon name, lucide:<name> or an alias")]
        name: String,
        #[arg(long, value_name = "FILE", help = "write the SVG to this file")]
        out: Option<PathBuf>,
    },
    #[command(about = "Print the licence texts that ship with the bundled icons")]
    License,
}

#[derive(Debug, Subcommand)]
pub enum PhotoCommand {
    #[command(
        about = "List the bundled photos with id, category, title and tags, and how many there are per category"
    )]
    List {
        #[arg(
            long,
            value_parser = PossibleValuesParser::new(protodactyl_photos::categories()),
            help = "list only this category"
        )]
        category: Option<String>,
    },
    #[command(
        about = "Find photos by subject, tag, category or title word, best match first; each result prints the src to use"
    )]
    Search {
        #[arg(
            required = true,
            num_args = 1..,
            value_name = "WORD",
            help = "words to look for, for example: ramen, or a request pasted as photo:food/ramen"
        )]
        query: Vec<String>,
        #[arg(
            long,
            value_parser = PossibleValuesParser::new(protodactyl_photos::categories()),
            help = "look only in this category"
        )]
        category: Option<String>,
        #[arg(
            long,
            default_value_t = 10,
            value_parser = parse_photo_limit,
            help = "most results to print, at least 1"
        )]
        limit: usize,
    },
    #[command(
        about = "Show one photo's title, tags, size, author, licence and source, or write its file with --out to use the same photo in app code"
    )]
    Show {
        #[arg(
            help = "a photo id such as food-03, or a src: photo:food-03, photo:food/ramen or photo:food"
        )]
        target: String,
        #[arg(
            long,
            value_name = "FILE",
            help = "write the photo's WebP file to this .webp path"
        )]
        out: Option<PathBuf>,
    },
    #[command(
        about = "Print the author, source and licence notice of every bundled photo, or of one photo when you give its id"
    )]
    License {
        #[arg(
            help = "a photo id such as food-03 (or a src such as photo:food-03); omit it to print every notice"
        )]
        id: Option<String>,
    },
}

fn parse_photo_limit(value: &str) -> std::result::Result<usize, String> {
    let limit: usize = value
        .parse()
        .map_err(|_| format!("{value:?} is not a whole number"))?;
    if limit == 0 {
        return Err("--limit must be at least 1".to_string());
    }
    Ok(limit)
}

#[derive(Debug, Subcommand)]
pub enum KitCommand {
    #[command(
        about = "List the kits with a one-line description each; use one with protodactyl init --kit <name>"
    )]
    List,
}

#[derive(Debug, Subcommand)]
pub enum SnippetCommand {
    #[command(about = "List every snippet with its description and param names")]
    List,
    #[command(
        about = "Show a snippet's params, the tokens it uses and the node tree it inserts with default params"
    )]
    Show {
        #[arg(help = "snippet name, for example tab-bar; run snippet list for all names")]
        name: String,
    },
    #[command(
        about = "Insert a snippet as one node tree under a parent, adding any design tokens it needs",
        after_help = "Example: protodactyl snippet insert home tab-bar --parent root --set selected=2"
    )]
    Insert {
        #[arg(help = "screen id to insert into")]
        screen: String,
        #[arg(help = "snippet name, for example tab-bar; run snippet list for all names")]
        name: String,
        #[arg(
            long,
            help = "id of the node to insert under, for example root; a container that is not a text, icon or image"
        )]
        parent: String,
        #[arg(
            long,
            help = "id for the snippet's root node, default the snippet name; every other id in it is prefixed with this id"
        )]
        id: Option<String>,
        #[arg(long, help = "position among the parent's children, default last")]
        index: Option<usize>,
        #[arg(
            long = "set",
            value_name = "K=V",
            help = "set a snippet param, for example title=Home or items='[{\"icon\":\"house\",\"label\":\"Home\"}]'; a value that is valid JSON is read as JSON"
        )]
        set: Vec<String>,
        #[command(flatten)]
        write: WriteFlags,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum InspectFormat {
    Tree,
    Json,
    Sketch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ContextFormat {
    Md,
    Json,
}

#[derive(Debug, Args)]
pub struct ContextArgs {
    #[arg(
        value_name = "SCREEN",
        required_unless_present_any = ["all", "component"],
        conflicts_with_all = ["all", "component"],
        help = "screen id, optionally with a state as screen@state, e.g. home or home@loading"
    )]
    pub screen: Option<String>,
    #[arg(
        long,
        conflicts_with = "component",
        help = "print the context of every screen"
    )]
    pub all: bool,
    #[arg(
        long,
        value_name = "ID",
        help = "print the context of one component instead of a screen, e.g. button"
    )]
    pub component: Option<String>,
    #[arg(
        long,
        help = "framework to write code names for: flutter, compose, rn or web; default is the project's first target"
    )]
    pub target: Option<String>,
    #[arg(
        long,
        value_enum,
        default_value = "md",
        help = "output format: md or json; default md"
    )]
    pub format: ContextFormat,
    #[arg(
        long,
        help = "token mode to resolve, e.g. dark; default is the screen's mode or the first mode"
    )]
    pub mode: Option<String>,
}

#[derive(Debug, Args)]
pub struct InspectArgs {
    #[arg(help = "screen id, optionally with a state as screen@state, e.g. home or home@loading")]
    pub screen: String,
    #[arg(
        long,
        help = "print only this node and its children, by node id, e.g. card-burger"
    )]
    pub node: Option<String>,
    #[arg(
        long,
        value_enum,
        help = "output format: tree, json, or sketch (the screen as short sketch lines with its ids, links and states; the cheapest to read); default tree"
    )]
    pub format: Option<InspectFormat>,
    #[arg(
        long,
        help = "token mode to resolve, e.g. dark; default is the screen's mode or the first mode"
    )]
    pub mode: Option<String>,
    #[arg(
        long,
        help = "device id to lay out on, e.g. iphone-15; default is the screen's device"
    )]
    pub device: Option<String>,
}

#[derive(Debug, Clone, Args)]
pub struct WriteFlags {
    #[arg(
        long,
        help = "print the diff this command would write and change nothing"
    )]
    pub dry_run: bool,
    #[arg(
        long,
        value_name = "REV",
        help = "refuse the write (exit 5) unless the file is still at this rev, as printed by screen show or a previous write"
    )]
    pub expect_rev: Option<String>,
}

impl WriteFlags {
    pub fn scoped(&self, screen: Option<&str>) -> Option<ExpectRev> {
        let rev = self.expect_rev.clone()?;
        Some(match screen {
            Some(id) => ExpectRev::File {
                path: format!("screens/{id}.json"),
                rev,
            },
            None => ExpectRev::Project(rev),
        })
    }

    pub fn expectation(&self) -> Option<ExpectRev> {
        self.scoped(None)
    }
}

#[derive(Debug, Args)]
pub struct InitArgs {
    #[arg(
        long,
        value_name = "ID",
        help = "default device id for new screens, e.g. pixel-8 or iphone-15; run protodactyl device list; default is iphone-15 with --kit ios, otherwise pixel-8"
    )]
    pub device: Option<String>,
    #[arg(
        long,
        value_delimiter = ',',
        value_parser = parse_target,
        value_name = "LIST",
        help = "comma-separated app frameworks to build for: flutter, compose, rn, web; e.g. flutter,web"
    )]
    pub target: Vec<Target>,
    #[arg(
        long,
        help = "project name written to protodactyl.json; default is the folder name"
    )]
    pub name: Option<String>,
    #[arg(
        long,
        value_name = "KIT",
        value_parser = PossibleValuesParser::new(["material3", "ios"]),
        help = "start from a kit: components plus tokens (ios: iOS look, material3: Material 3 look); run protodactyl kit list"
    )]
    pub kit: Option<String>,
    #[command(flatten)]
    pub write: WriteFlags,
}

#[derive(Debug, Args)]
pub struct SchemaArgs {
    #[arg(
        help = "what to print the schema of: manifest, tokens, screen, component, flows, capture, node, ops, or op <name>"
    )]
    pub kind: Option<String>,
    #[arg(help = "op name, used with `schema op`, e.g. node.add")]
    pub name: Option<String>,
    #[arg(
        long,
        help = "with `schema ops`: print the complete JSON Schema of every op (about 69 KB) instead of the one-line list"
    )]
    pub full: bool,
}

fn parse_target(value: &str) -> Result<Target, String> {
    serde_json::from_value(serde_json::Value::String(value.to_string()))
        .map_err(|_| format!("unknown target {value:?}; use flutter, compose, rn or web"))
}

#[derive(Debug, Subcommand)]
pub enum ScreenCommand {
    #[command(about = "List screens with their name, device and states")]
    List,
    #[command(about = "Print a screen's JSON file with its rev")]
    Show {
        #[arg(help = "screen id, e.g. home")]
        screen: String,
    },
    #[command(
        about = "Create an empty screen, or a copy of another with --from; use screen put to replace one"
    )]
    Add {
        #[arg(help = "new screen id, lowercase kebab-case, e.g. checkout")]
        id: String,
        #[arg(
            long,
            help = "device id for the screen, e.g. pixel-8; default is the project's default device"
        )]
        device: Option<String>,
        #[arg(long, help = "display name, e.g. \"Check out\"; default none")]
        name: Option<String>,
        #[arg(long, help = "copy this existing screen id instead of starting empty")]
        from: Option<String>,
        #[command(flatten)]
        write: WriteFlags,
    },
    #[command(
        about = "Remove a screen; --cascade also drops flow links and notes that point at it"
    )]
    Rm {
        #[arg(help = "screen id to remove, e.g. checkout")]
        id: String,
        #[arg(
            long,
            help = "also remove flow links and annotations that reference the screen"
        )]
        cascade: bool,
        #[command(flatten)]
        write: WriteFlags,
    },
    #[command(about = "Rename a screen id and rewrite every reference to it")]
    Rename {
        #[arg(help = "current screen id, e.g. checkout")]
        id: String,
        #[arg(help = "new screen id, lowercase kebab-case, e.g. payment")]
        to: String,
        #[command(flatten)]
        write: WriteFlags,
    },
    #[command(
        about = "Set screen fields: name, device, mode, notes, statusBar (auto, light-content or dark-content, or a map per mode)"
    )]
    Set {
        #[arg(help = "screen id, e.g. home")]
        id: String,
        #[arg(
            required = true,
            value_name = "K=V",
            help = "field=value pairs, e.g. name=Home statusBar=light-content mode=dark; a value that is valid JSON is read as JSON"
        )]
        pairs: Vec<String>,
        #[command(flatten)]
        write: WriteFlags,
    },
    #[command(about = "Create a screen from a whole screen JSON file, or replace it")]
    Put {
        #[arg(
            value_name = "FILE",
            help = "path of a screen JSON file, or - for stdin"
        )]
        source: String,
        #[command(flatten)]
        write: WriteFlags,
    },
}

#[derive(Debug, Subcommand)]
pub enum StateCommand {
    #[command(about = "Add an empty named state to a screen")]
    Add {
        #[arg(help = "screen id, e.g. home")]
        screen: String,
        #[arg(help = "new state name, lowercase kebab-case, e.g. loading")]
        state: String,
        #[command(flatten)]
        write: WriteFlags,
    },
    #[command(about = "Remove a state; --cascade also drops flow links that use it")]
    Rm {
        #[arg(help = "screen id, e.g. home")]
        screen: String,
        #[arg(help = "state name to remove, e.g. loading")]
        state: String,
        #[arg(long, help = "also remove flow links that point at the state")]
        cascade: bool,
        #[command(flatten)]
        write: WriteFlags,
    },
    #[command(
        about = "In a state, change fields of an existing node; creates the state when it is missing"
    )]
    Override {
        #[arg(help = "screen id, e.g. home")]
        screen: String,
        #[arg(help = "state name, e.g. error")]
        state: String,
        #[arg(help = "id of the node to change in this state, e.g. email")]
        node: String,
        #[arg(
            required = true,
            value_name = "K=V",
            help = "field=value pairs, e.g. text=Failed fill={color.error}; dotted paths reach inside objects"
        )]
        pairs: Vec<String>,
        #[command(flatten)]
        write: WriteFlags,
    },
    #[command(
        about = "Add a node that only this state shows; creates the state when it is missing"
    )]
    AddNode {
        #[arg(help = "screen id, e.g. home")]
        screen: String,
        #[arg(help = "state name, e.g. loading")]
        state: String,
        #[arg(
            long,
            help = "id of the node that will contain the new one, for example root"
        )]
        parent: String,
        #[arg(
            long,
            help = "position among the parent's children, 0 is first; without it the node is appended"
        )]
        index: Option<usize>,
        #[arg(
            value_name = "NODE_JSON",
            help = "the node as JSON, or @path to read it from a file; run `protodactyl schema node` for its fields"
        )]
        node: String,
        #[command(flatten)]
        write: WriteFlags,
    },
    #[command(
        about = "Remove a node and its children in this state only; creates the state when it is missing"
    )]
    RemoveNode {
        #[arg(help = "screen id, e.g. home")]
        screen: String,
        #[arg(help = "state name, e.g. loading")]
        state: String,
        #[arg(help = "id of the node to remove")]
        node: String,
        #[command(flatten)]
        write: WriteFlags,
    },
    #[command(
        about = "Replace a node with another in this state only, keeping its position; creates the state when it is missing"
    )]
    ReplaceNode {
        #[arg(help = "screen id, e.g. home")]
        screen: String,
        #[arg(help = "state name, e.g. loading")]
        state: String,
        #[arg(help = "id of the node to replace")]
        node: String,
        #[arg(
            value_name = "NODE_JSON",
            help = "the replacement node as JSON, or @path to read it from a file; it may have a new id"
        )]
        with: String,
        #[command(flatten)]
        write: WriteFlags,
    },
}

#[derive(Debug, Subcommand)]
pub enum NodeCommand {
    #[command(
        about = "Add one node under a parent; for a whole subtree use apply, screen put or snippet insert"
    )]
    Add {
        #[arg(help = "screen id, e.g. home")]
        screen: String,
        #[arg(
            long,
            help = "id of the node that will contain the new one, e.g. root; it must be a frame or group"
        )]
        parent: String,
        #[arg(
            long = "type",
            help = "node type: frame, text, rect, ellipse, line, vector, image, icon, instance or group"
        )]
        kind: String,
        #[arg(long, help = "new node id, unique on the screen, e.g. card-burger")]
        id: String,
        #[arg(
            long,
            help = "position among the parent's children, 0 is first; default last"
        )]
        index: Option<usize>,
        #[arg(
            long = "set",
            value_name = "K=V",
            help = "initial field, e.g. text=Hello or src=search; repeat for more; see protodactyl schema node"
        )]
        set: Vec<String>,
        #[command(flatten)]
        write: WriteFlags,
    },
    #[command(about = "Change fields of a node by dotted path")]
    Set {
        #[arg(help = "node as screen/node, e.g. home/card-burger")]
        node: String,
        #[arg(
            required = true,
            value_name = "K=V",
            help = "field=value pairs, e.g. text=Hello layout.gap=8 fill={color.primary}; a value that is valid JSON is read as JSON"
        )]
        pairs: Vec<String>,
        #[command(flatten)]
        write: WriteFlags,
    },
    #[command(about = "Remove fields from a node so they fall back to their defaults")]
    Unset {
        #[arg(help = "node as screen/node, e.g. home/card-burger")]
        node: String,
        #[arg(
            required = true,
            value_name = "KEY",
            help = "field paths to remove, e.g. fill radius layout.gap"
        )]
        keys: Vec<String>,
        #[command(flatten)]
        write: WriteFlags,
    },
    #[command(about = "Move a node under another parent on the same screen")]
    Mv {
        #[arg(help = "node as screen/node, e.g. home/card-burger")]
        node: String,
        #[arg(
            long,
            help = "new parent node id, e.g. root or home/root; it must be a frame or group"
        )]
        parent: String,
        #[arg(
            long,
            help = "position among the new parent's children, 0 is first; default last"
        )]
        index: Option<usize>,
        #[command(flatten)]
        write: WriteFlags,
    },
    #[command(about = "Remove a node; --cascade removes its children too")]
    Rm {
        #[arg(help = "node as screen/node, e.g. home/card-burger")]
        node: String,
        #[arg(
            long,
            help = "also remove the node's children; without it a node with children is refused"
        )]
        cascade: bool,
        #[command(flatten)]
        write: WriteFlags,
    },
    #[command(about = "Duplicate a node and its children under a new id, next to the original")]
    Dup {
        #[arg(help = "node as screen/node, e.g. home/card-burger")]
        node: String,
        #[arg(help = "id of the copy, e.g. card-burger-2")]
        new_id: String,
        #[command(flatten)]
        write: WriteFlags,
    },
}

#[derive(Debug, Subcommand)]
pub enum AnnotationCommand {
    #[command(about = "Attach a note to a node; it appears in context and render output")]
    Add {
        #[arg(help = "node as screen/node, e.g. home/card-burger")]
        node: String,
        #[arg(help = "the note, e.g. \"Disabled until the form is valid\"")]
        text: String,
        #[command(flatten)]
        write: WriteFlags,
    },
    #[command(about = "Remove the note from a node")]
    Rm {
        #[arg(help = "node as screen/node, e.g. home/card-burger")]
        node: String,
        #[command(flatten)]
        write: WriteFlags,
    },
}

#[derive(Debug, Subcommand)]
pub enum TokenCommand {
    #[command(about = "List tokens with their stored and resolved values")]
    List {
        #[arg(
            long,
            help = "resolve values in this mode, e.g. dark; default the first mode"
        )]
        mode: Option<String>,
    },
    #[command(
        about = "Create or change a token; a JSON object keyed by the project's modes sets every mode at once"
    )]
    Set {
        #[arg(help = "token path, e.g. color.primary or space.md")]
        path: String,
        #[arg(
            help = "the value, e.g. #2563EB or 16; for every mode at once give {\"light\":\"#fff\",\"dark\":\"#000\"} with exactly the project's modes"
        )]
        value: String,
        #[arg(
            long,
            help = "set the value for this mode only, e.g. dark; default is every mode (or the single value)"
        )]
        mode: Option<String>,
        #[arg(
            long = "type",
            help = "token type: color, dimension, number, typography, fontFamily, fontWeight, duration or shadow; needed for a new token whose type cannot be guessed"
        )]
        kind: Option<String>,
        #[command(flatten)]
        write: WriteFlags,
    },
    #[command(about = "Remove a token; refused while something still uses it")]
    Rm {
        #[arg(help = "token path, e.g. color.primary")]
        path: String,
        #[command(flatten)]
        write: WriteFlags,
    },
    #[command(about = "Rename a token and rewrite every reference to it")]
    Rename {
        #[arg(help = "current token path, e.g. color.primary")]
        from: String,
        #[arg(help = "new token path, e.g. color.brand")]
        to: String,
        #[command(flatten)]
        write: WriteFlags,
    },
    #[command(about = "Write the tokens as theme code for an app framework")]
    Export {
        #[arg(
            long,
            help = "framework: flutter, compose, rn or web; default is the project's first target"
        )]
        target: Option<String>,
        #[arg(
            long,
            value_name = "FILE",
            help = "file to write, in your app's source tree and not in design/, e.g. lib/theme.dart"
        )]
        out: PathBuf,
        #[arg(long, help = "print the file instead of writing it")]
        dry_run: bool,
        #[arg(
            long,
            help = "web only: do not write the mockup's font files to fonts/ beside the theme file or add @font-face rules for them"
        )]
        no_fonts: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum ComponentCommand {
    #[command(about = "List components with their props and variants")]
    List,
    #[command(about = "Print a component's JSON file with its rev")]
    Show {
        #[arg(help = "component id, e.g. button")]
        id: String,
    },
    #[command(about = "Add a new component from a JSON file; use component put to replace one")]
    Add {
        #[arg(
            value_name = "FILE",
            help = "path of a component JSON file, or - for stdin"
        )]
        source: String,
        #[command(flatten)]
        write: WriteFlags,
    },
    #[command(
        about = "Change fields of a component by dotted path, e.g. base.radius, or of one node inside it by node id with --node"
    )]
    Set {
        #[arg(help = "component id, e.g. button")]
        id: String,
        #[arg(
            long,
            value_name = "NODE_ID",
            help = "address a node inside the component by its node id, so the pairs are fields of that node: --node rc-heart fill=\"{color.primary}\" (the id is in `protodactyl component show <id>`; the root of base has the component's own id); without it the pairs are dotted paths from the component such as base.children.0.children.3.fill"
        )]
        node: Option<String>,
        #[arg(
            required = true,
            value_name = "K=V",
            help = "field=value pairs, e.g. base.radius=12 (or radius=12 with --node); a value that is valid JSON is read as JSON"
        )]
        pairs: Vec<String>,
        #[command(flatten)]
        write: WriteFlags,
    },
    #[command(about = "Remove a component; refused while an instance still uses it")]
    Rm {
        #[arg(help = "component id, e.g. button")]
        id: String,
        #[command(flatten)]
        write: WriteFlags,
    },
    #[command(
        about = "Copy components from another project, with the components, tokens and files they use; run it again to update them"
    )]
    Pull {
        #[arg(
            value_name = "DIR",
            help = "folder of the other project, which contains design/"
        )]
        from: PathBuf,
        #[arg(help = "component ids; all components without it")]
        ids: Vec<String>,
        #[arg(
            long,
            help = "also take over the other project's value of tokens that this project already has"
        )]
        tokens: bool,
        #[command(flatten)]
        write: WriteFlags,
    },
    #[command(about = "Create a component from a whole component JSON file, or replace it")]
    Put {
        #[arg(
            value_name = "FILE",
            help = "path of a component JSON file, or - for stdin"
        )]
        source: String,
        #[command(flatten)]
        write: WriteFlags,
    },
}

#[derive(Debug, Subcommand)]
pub enum FlowCommand {
    #[command(about = "Print the flow: the start screen and every link")]
    List,
    #[command(
        about = "Link a node to what happens when the user acts on it, e.g. a tap goes to another screen",
        after_help = "Example: protodactyl flow link home/card-burger --on tap --action navigate --to detail --transition push:250\nMore transitions: modal:350, zoom:300:emphasized, shared-axis:300:standard:left, smart:250 (for set-state), or a curve of your own as push:300:0.2,0,0,1\nThe first link in a project with no start screen also sets the start to its source screen; change it with protodactyl flow start <screen>"
    )]
    Link {
        #[arg(help = "the source node as screen/node, e.g. home/card-burger")]
        from: String,
        #[arg(
            long,
            value_parser = PossibleValuesParser::new(TRIGGER_VALUES),
            help = "what the user does: tap, long-press, swipe-left, swipe-right or after-delay"
        )]
        on: String,
        #[arg(
            long,
            value_parser = PossibleValuesParser::new(ACTION_VALUES),
            help = "what happens: navigate, back, overlay, close-overlay, open-url or set-state"
        )]
        action: String,
        #[arg(long, help = "target screen id for navigate and overlay, e.g. detail")]
        to: Option<String>,
        #[arg(long, help = "address to open for open-url, e.g. https://example.com")]
        url: Option<String>,
        #[arg(long, help = "state name to show for set-state, e.g. loading")]
        state: Option<String>,
        #[arg(
            long,
            value_name = "TYPE[:MS[:EASING[:DIRECTION]]]",
            help = "animation, e.g. push:300:spring; type is instant, push, slide, dissolve, modal, zoom, shared-axis, fade-through, expand or smart; easing is linear, ease-in, ease-out, ease-in-out, standard, emphasized, spring, bounce or x1,y1,x2,y2; direction is left, right, up or down"
        )]
        transition: Option<String>,
        #[arg(
            long,
            value_parser = PossibleValuesParser::new(POSITION_VALUES),
            help = "where an overlay sits: center, top or bottom; default center"
        )]
        position: Option<String>,
        #[arg(
            long,
            value_name = "MS",
            help = "milliseconds to wait before the action, for --on after-delay only, e.g. 1500; default 1000 in the prototype"
        )]
        delay: Option<u32>,
        #[command(flatten)]
        write: WriteFlags,
    },
    #[command(about = "Remove the link on a node for one trigger")]
    Unlink {
        #[arg(help = "the source node as screen/node, e.g. home/card-burger")]
        from: String,
        #[arg(
            long,
            value_parser = PossibleValuesParser::new(TRIGGER_VALUES),
            help = "trigger of the link to remove: tap, long-press, swipe-left, swipe-right or after-delay"
        )]
        on: String,
        #[command(flatten)]
        write: WriteFlags,
    },
    #[command(about = "Choose the screen the flow starts on")]
    Start {
        #[arg(help = "screen id the app opens on, e.g. home")]
        screen: String,
        #[command(flatten)]
        write: WriteFlags,
    },
}

#[derive(Debug, Subcommand)]
pub enum ConfigCommand {
    #[command(
        about = "Set fields of protodactyl.json by dotted path, e.g. name or tolerances.position"
    )]
    Set {
        #[arg(
            required = true,
            value_name = "K=V",
            help = "field=value pairs, e.g. name=Acme defaultDevice=iphone-15 targets=web (or web,rn) tolerances.position=2"
        )]
        pairs: Vec<String>,
        #[command(flatten)]
        write: WriteFlags,
    },
}

#[derive(Debug, Subcommand)]
pub enum DeviceCommand {
    #[command(about = "List the built-in and custom device profiles")]
    List,
    #[command(
        about = "Add a custom device profile from a JSON file, or from the Android phone or emulator connected through adb",
        group = ArgGroup::new("input").required(true).args(["source", "from_adb"])
    )]
    Add {
        #[arg(
            value_name = "FILE",
            help = "path of a device JSON file with id, width, height, density, platform and safeArea; give this or --from-adb"
        )]
        source: Option<String>,
        #[arg(
            long,
            help = "read the profile from the connected Android phone or emulator: size, density, bars and cutout; the id defaults to the model name, e.g. pixel-7a; use it later as --device <id> on capture and compare"
        )]
        from_adb: bool,
        #[arg(
            long,
            value_name = "ID",
            help = "id for the new profile when using --from-adb, e.g. my-pixel; default is the phone's model name; use it when that id already exists"
        )]
        id: Option<String>,
        #[arg(
            long,
            value_name = "SERIAL",
            help = "serial of the phone to read when several are connected, as listed by adb devices"
        )]
        serial: Option<String>,
        #[arg(long, hide = true, value_name = "DIR")]
        adb_fixture: Option<PathBuf>,
        #[command(flatten)]
        write: WriteFlags,
    },
}

#[derive(Debug, Args)]
pub struct StepArgs {
    #[arg(
        long,
        default_value_t = 1,
        value_name = "N",
        help = "How many history entries to step over"
    )]
    pub steps: usize,
    #[arg(long, help = "Print the diff without writing anything")]
    pub dry_run: bool,
}

#[derive(Debug, Args)]
pub struct HistoryArgs {
    #[arg(
        long,
        default_value_t = 20,
        value_name = "N",
        help = "Most entries to list per stack"
    )]
    pub limit: usize,
}

#[derive(Debug, Args)]
pub struct ApplyArgs {
    #[arg(
        value_name = "FILE",
        help = "path of a JSON file holding an array of ops, or - for stdin; see protodactyl schema ops"
    )]
    pub source: String,
    #[command(flatten)]
    pub write: WriteFlags,
}

#[derive(Debug, Args)]
pub struct DiffArgs {
    #[arg(
        value_name = "REV",
        default_value = "HEAD",
        help = "git commit, branch or tag to compare the design files with"
    )]
    pub rev: String,
    #[arg(
        long,
        value_name = "ID",
        help = "look at this screen only, optionally with a state as screen@state"
    )]
    pub screen: Option<String>,
}

#[derive(Debug, Args)]
pub struct SketchArgs {
    #[arg(
        value_name = "FILE",
        help = "path of a sketch file, or - for stdin; see protodactyl guide --topic sketch"
    )]
    pub source: Option<String>,
    #[arg(
        long,
        value_name = "SCREEN",
        num_args = 0..=1,
        default_missing_value = "",
        conflicts_with = "source",
        help = "print the element ids of a screen (or of every screen) and change nothing"
    )]
    pub ids: Option<String>,
    #[arg(long, help = "do not render the screens that changed")]
    pub no_render: bool,
    #[arg(
        long,
        value_name = "KIT",
        help = "create the project first when there is none, with this kit: ios or material3; an existing project is left as it is"
    )]
    pub kit: Option<String>,
    #[arg(
        long,
        value_delimiter = ',',
        value_parser = parse_target,
        value_name = "LIST",
        requires = "kit",
        help = "with --kit: comma-separated app frameworks of the new project: flutter, compose, rn, web"
    )]
    pub target: Vec<Target>,
    #[command(flatten)]
    pub write: WriteFlags,
}

#[derive(Debug, Args)]
pub struct GuideArgs {
    #[arg(
        long,
        value_parser = parse_target,
        value_name = "TARGET",
        help = "append that framework's tagging, theme export, capture and compare setup: flutter, compose, rn or web; works with or without --topic; default is target-agnostic"
    )]
    pub target: Option<Target>,
    #[arg(
        long,
        value_enum,
        value_name = "TOPIC",
        help = "print one chapter or section: sketch, authoring, layout, visuals, editing, import, compare, serve or errors; all prints everything (about 90 KB); default is the Start here page only"
    )]
    pub topic: Option<GuideTopic>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum GuideTopic {
    All,
    Authoring,
    Sketch,
    Layout,
    Visuals,
    Editing,
    Import,
    Compare,
    Serve,
    Errors,
}

#[derive(Debug, Args)]
pub struct MigrateArgs {
    #[arg(long, help = "report what would change and write nothing")]
    pub dry_run: bool,
}

#[derive(Debug, Subcommand)]
pub enum ScaffoldCommand {
    #[command(about = "Record the page address of a screen so capture and compare can open it")]
    Web {
        #[arg(help = "screen id, e.g. home")]
        screen: String,
        #[arg(long, help = "address of the page, e.g. http://localhost:3000/home")]
        url: String,
        #[command(flatten)]
        write: WriteFlags,
    },
    #[command(
        about = "Write an HTML page for every screen and state, built from the mockup, with a shared stylesheet"
    )]
    Html {
        #[arg(
            long,
            value_name = "DIR",
            help = "folder inside the app to write to; default is the app's root folder"
        )]
        out: Option<PathBuf>,
        #[arg(
            long,
            value_name = "FILE",
            default_value = "screens.css",
            help = "name of the stylesheet the pages share"
        )]
        stylesheet: String,
        #[arg(
            long,
            help = "put the tokens in that stylesheet too, instead of in a separate tokens.css"
        )]
        one_stylesheet: bool,
        #[arg(long, help = "overwrite pages that already exist and differ")]
        force: bool,
        #[arg(
            long,
            help = "compare every page with the mockup after writing it; exit 3 when one differs"
        )]
        check: bool,
    },
    #[command(about = "Write a React Native test harness file that renders a screen")]
    Rn {
        #[arg(help = "screen id, e.g. home")]
        screen: String,
        #[arg(
            long,
            value_name = "IMPORT",
            help = "import of the component that implements the screen, e.g. ../src/Home"
        )]
        component: Option<String>,
        #[arg(long, help = "overwrite a file that already exists")]
        force: bool,
    },
    #[command(about = "Write a Flutter golden test that renders a screen")]
    Flutter {
        #[arg(help = "screen id, e.g. home")]
        screen: String,
        #[arg(
            long,
            value_name = "DIR",
            help = "path to the protodactyl Flutter adapter package to depend on"
        )]
        adapter_path: Option<PathBuf>,
        #[arg(long, help = "overwrite a file that already exists")]
        force: bool,
    },
    #[command(about = "Write a Jetpack Compose test that renders a screen")]
    Compose {
        #[arg(help = "screen id, e.g. home")]
        screen: String,
        #[arg(
            long,
            value_name = "MODULE",
            help = "Gradle module of the app, e.g. app; default is detected"
        )]
        module: Option<String>,
        #[arg(
            long,
            value_name = "PACKAGE",
            help = "package of the generated test, e.g. com.acme.app; default is detected"
        )]
        package: Option<String>,
        #[arg(long, help = "overwrite a file that already exists")]
        force: bool,
        #[arg(
            long,
            help = "also edit the Gradle files so the adapter is a test dependency"
        )]
        wire: bool,
        #[arg(
            long,
            value_name = "DIR",
            conflicts_with = "maven_local",
            help = "path to the protodactyl Compose adapter project to depend on"
        )]
        adapter_path: Option<PathBuf>,
        #[arg(
            long,
            help = "depend on the adapter published to the local Maven repository"
        )]
        maven_local: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum DeviceSource {
    Device,
    Emulator,
}

#[derive(Debug, Clone, Args)]
pub struct DeviceFlags {
    #[arg(
        long,
        value_enum,
        value_name = "SOURCE",
        help = "take the capture from an Android phone (device) or emulator (emulator) through adb instead of running the app's test; needs a deep link in capture.device.links or --as-is"
    )]
    pub source: Option<DeviceSource>,
    #[arg(
        long,
        value_name = "SERIAL",
        help = "with --source: serial of the phone or emulator when several are connected, as listed by adb devices"
    )]
    pub serial: Option<String>,
    #[arg(
        long,
        help = "with --source: capture whatever is on the screen now and do not open the deep link; use it when you navigated to the screen yourself"
    )]
    pub as_is: bool,
    #[arg(long, hide = true, value_name = "DIR")]
    pub adb_fixture: Option<PathBuf>,
    #[arg(
        long,
        alias = "device-profile",
        value_name = "ID",
        help = "device profile id to capture and compare against, e.g. pixel-8; with --source use the profile made by device add --from-adb; default is the screen's device"
    )]
    pub device: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum CaptureCommand {
    #[command(about = "Open a web page in a browser and save a capture of a screen")]
    Web {
        #[arg(help = "screen id, e.g. home")]
        screen: String,
        #[arg(
            long,
            help = "page address; default is the one recorded by scaffold web"
        )]
        url: Option<String>,
        #[arg(
            long,
            help = "token mode to capture in, e.g. dark; default the first mode"
        )]
        mode: Option<String>,
    },
    #[command(
        about = "Capture a React Native screen from a harness, a route or the running app, or from an Android phone or emulator with --source"
    )]
    Rn {
        #[arg(help = "screen id, e.g. home")]
        screen: String,
        #[arg(
            long,
            conflicts_with = "harness",
            help = "Expo Router route of the screen, e.g. /home"
        )]
        route: Option<String>,
        #[arg(long, help = "use the generated harness file from scaffold rn")]
        harness: bool,
        #[arg(
            long,
            help = "address of the running web build, e.g. http://localhost:8081"
        )]
        url: Option<String>,
        #[arg(
            long,
            conflicts_with_all = ["route", "harness", "url"],
            help = "read the element tree only, without a screenshot; boxes are not available"
        )]
        structural: bool,
        #[arg(
            long,
            help = "token mode to capture in, e.g. dark; default the first mode"
        )]
        mode: Option<String>,
        #[command(flatten)]
        device: DeviceFlags,
    },
    #[command(
        about = "Run the Flutter golden test of a screen and save its capture, or take it from an Android phone or emulator with --source"
    )]
    Flutter {
        #[arg(help = "screen id, e.g. home")]
        screen: String,
        #[arg(
            long,
            help = "token mode to capture in, e.g. dark; default the first mode"
        )]
        mode: Option<String>,
        #[command(flatten)]
        device: DeviceFlags,
    },
    #[command(
        about = "Run the Compose test of a screen and save its capture, or take it from an Android phone or emulator with --source"
    )]
    Compose {
        #[arg(help = "screen id, e.g. home")]
        screen: String,
        #[arg(
            long,
            value_name = "MODULE",
            help = "Gradle module of the app, e.g. app; default is detected"
        )]
        module: Option<String>,
        #[arg(
            long,
            help = "token mode to capture in, e.g. dark; default the first mode"
        )]
        mode: Option<String>,
        #[command(flatten)]
        device: DeviceFlags,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CompareFormat {
    Md,
    Json,
    Html,
}

#[derive(Debug, Args)]
pub struct CompareArgs {
    #[arg(
        value_name = "SCREEN",
        required_unless_present = "all",
        conflicts_with = "all",
        help = "screen id, optionally with a state as screen@state, e.g. home or home@loading"
    )]
    pub screen: Option<String>,
    #[arg(long, help = "compare every screen")]
    pub all: bool,
    #[arg(
        long,
        help = "framework of the app: flutter, compose, rn or web; default is the project's first target"
    )]
    pub target: Option<String>,
    #[arg(
        long,
        value_name = "DIR",
        help = "folder of an existing capture to compare instead of capturing now"
    )]
    pub capture: Option<PathBuf>,
    #[arg(
        long,
        value_enum,
        default_value = "md",
        help = "report format: md, json or html; default md"
    )]
    pub format: CompareFormat,
    #[arg(
        long,
        help = "treat every difference as a failure, not only the serious ones"
    )]
    pub strict: bool,
    #[arg(
        long,
        help = "token mode to compare in, e.g. dark; default the first mode"
    )]
    pub mode: Option<String>,
    #[arg(
        long,
        help = "web or React Native page address to capture, e.g. http://localhost:3000/home"
    )]
    pub url: Option<String>,
    #[arg(
        long,
        conflicts_with = "harness",
        help = "React Native route to capture, e.g. /home"
    )]
    pub route: Option<String>,
    #[arg(long, help = "capture React Native through the generated harness")]
    pub harness: bool,
    #[arg(
        long,
        conflicts_with_all = ["route", "harness", "url", "capture"],
        help = "compare the React Native element tree only, without pixels"
    )]
    pub structural: bool,
    #[arg(
        long,
        value_name = "MODULE",
        help = "Gradle module of the Compose app, e.g. app; default is detected"
    )]
    pub module: Option<String>,
    #[command(flatten)]
    pub device: DeviceFlags,
}

#[derive(Debug, Args)]
pub struct ServeArgs {
    #[arg(
        long,
        help = "port to listen on, e.g. 4000; default is the first free port from 4600 to 4699"
    )]
    pub port: Option<u16>,
    #[arg(
        long,
        conflicts_with = "no_open",
        help = "open the editor in the default browser; this is the default"
    )]
    pub open: bool,
    #[arg(long, help = "print the address and do not open a browser")]
    pub no_open: bool,
}

#[derive(Debug, Subcommand)]
pub enum ReportCommand {
    #[command(about = "Open the HTML compare report of a folder in the browser")]
    Open {
        #[arg(
            value_name = "FOLDER",
            help = "report folder to open; default is the latest report of this project"
        )]
        folder: Option<PathBuf>,
        #[arg(long, help = "print the address and do not open a browser")]
        no_open: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ImportTokens {
    Infer,
    Match,
    None,
}

#[derive(Debug, Args)]
pub struct ImportArgs {
    #[arg(
        long,
        value_name = "DIR",
        help = "folder of an existing capture to import instead of capturing now"
    )]
    pub capture: Option<PathBuf>,
    #[arg(
        long,
        help = "app state the capture shows, e.g. loading; the capture must have been taken in it"
    )]
    pub state: Option<String>,
    #[arg(
        long,
        value_name = "ID",
        help = "device id to import for, e.g. pixel-8; default is the project's default device"
    )]
    pub device: Option<String>,
    #[arg(
        long,
        value_enum,
        help = "how to map colors and sizes: infer new tokens, match existing ones, or none"
    )]
    pub tokens: Option<ImportTokens>,
    #[arg(
        long,
        help = "token mode the capture was taken in, e.g. light; default the first mode"
    )]
    pub mode: Option<String>,
    #[arg(long, help = "replace the screen when it already exists")]
    pub replace: bool,
    #[arg(
        long,
        requires = "replace",
        help = "with --replace, also remove flow links and notes that point at the old screen"
    )]
    pub cascade: bool,
    #[command(flatten)]
    pub write: WriteFlags,
}

#[derive(Debug, Subcommand)]
pub enum ImportCommand {
    #[command(about = "Import a web page as a screen")]
    Web {
        #[arg(help = "new screen id, e.g. home")]
        screen: String,
        #[command(flatten)]
        args: ImportArgs,
        #[arg(
            long,
            conflicts_with = "capture",
            help = "page address to capture and import, e.g. http://localhost:3000/home"
        )]
        url: Option<String>,
    },
    #[command(about = "Import a React Native screen, or every route with --all")]
    Rn {
        #[arg(
            required_unless_present = "all",
            conflicts_with = "all",
            help = "new screen id, e.g. home"
        )]
        screen: Option<String>,
        #[arg(
            long,
            conflicts_with_all = ["capture", "route", "state"],
            help = "import every route of the app"
        )]
        all: bool,
        #[command(flatten)]
        args: ImportArgs,
        #[arg(
            long,
            conflicts_with = "capture",
            help = "Expo Router route to capture and import, e.g. /home"
        )]
        route: Option<String>,
        #[arg(
            long,
            conflicts_with = "capture",
            help = "address of the running web build, e.g. http://localhost:8081"
        )]
        url: Option<String>,
        #[arg(long, hide = true, value_name = "DIR")]
        capture_root: Option<PathBuf>,
    },
    #[command(about = "Import a Flutter screen from its golden test")]
    Flutter {
        #[arg(help = "new screen id, e.g. home")]
        screen: String,
        #[command(flatten)]
        args: ImportArgs,
    },
    #[command(about = "Import a Jetpack Compose screen from its test")]
    Compose {
        #[arg(help = "new screen id, e.g. home")]
        screen: String,
        #[command(flatten)]
        args: ImportArgs,
        #[arg(
            long,
            value_name = "MODULE",
            help = "Gradle module of the app, e.g. app; default is detected"
        )]
        module: Option<String>,
    },
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::Cli;

    fn walk(command: &clap::Command, path: &str, problems: &mut Vec<String>) {
        for arg in command.get_arguments() {
            let id = arg.get_id().as_str();
            if id == "help" || id == "version" || arg.is_hide_set() {
                continue;
            }
            match arg.get_help() {
                None => problems.push(format!("{path}: argument {id} has no help")),
                Some(help) if help.to_string().chars().count() < 12 => {
                    problems.push(format!("{path}: argument {id} has help shorter than 12"))
                }
                Some(_) => {}
            }
        }
        for sub in command.get_subcommands() {
            if sub.is_hide_set() || sub.get_name() == "help" {
                continue;
            }
            let name = format!("{path} {}", sub.get_name());
            if sub.get_about().is_none() {
                problems.push(format!("{name}: no about"));
            }
            walk(sub, &name, problems);
        }
    }

    #[test]
    fn every_command_and_arg_has_help() {
        let mut command = Cli::command();
        command.build();
        let mut problems = Vec::new();
        walk(&command, "protodactyl", &mut problems);
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }
}

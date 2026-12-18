//! The unified command-line entry point.
use std::ffi::OsString;
use std::io::{Write, stderr, stdout};

use sofel_cli::{hint, info, json, paint, render, shape, subset, validate};

#[derive(Clone, Copy)]
enum HelpFormat {
    Human,
    Ai,
}

struct HelpRequest<'a> {
    subcommands: Vec<&'a str>,
    format: HelpFormat,
}

#[derive(Clone, Copy)]
struct HelpAiArg {
    name: &'static str,
    value_name: Option<&'static str>,
    required: bool,
    multiple: bool,
    help: Option<&'static str>,
    possible_values: &'static [&'static str],
}

#[derive(Clone, Copy)]
struct HelpAiOption {
    long: Option<&'static str>,
    short: Option<&'static str>,
    value_name: Option<&'static str>,
    required: bool,
    takes_value: bool,
    help: Option<&'static str>,
    possible_values: &'static [&'static str],
    env: Option<&'static str>,
}

#[derive(Clone, Copy)]
struct HelpAiSubcommand {
    name: &'static str,
    about: Option<&'static str>,
}

struct HelpAiDocument {
    schema_version: &'static str,
    command: &'static str,
    path: Vec<&'static str>,
    about: Option<&'static str>,
    usage: &'static str,
    args: Vec<HelpAiArg>,
    options: Vec<HelpAiOption>,
    subcommands: Vec<HelpAiSubcommand>,
    examples: Vec<&'static str>,
}

struct Command {
    name: &'static str,
    purpose: &'static str,
    help: &'static str,
    usage: &'static str,
    args: &'static [HelpAiArg],
    options: &'static [HelpAiOption],
    examples: &'static [&'static str],
}

const fn arg(
    name: &'static str,
    value_name: Option<&'static str>,
    required: bool,
    multiple: bool,
    help: &'static str,
    possible_values: &'static [&'static str],
) -> HelpAiArg {
    HelpAiArg {
        name,
        value_name,
        required,
        multiple,
        help: Some(help),
        possible_values,
    }
}

const fn flag(long: &'static str, short: Option<&'static str>, help: &'static str) -> HelpAiOption {
    HelpAiOption {
        long: Some(long),
        short,
        value_name: None,
        required: false,
        takes_value: false,
        help: Some(help),
        possible_values: &[],
        env: None,
    }
}

const fn opt(
    long: &'static str,
    short: Option<&'static str>,
    value_name: &'static str,
    required: bool,
    help: &'static str,
    possible_values: &'static [&'static str],
) -> HelpAiOption {
    HelpAiOption {
        long: Some(long),
        short,
        value_name: Some(value_name),
        required,
        takes_value: true,
        help: Some(help),
        possible_values,
        env: None,
    }
}

const RENDER_EXAMPLE: &str =
    "sofel render --ppem 48 --text \"office & affix\" font.ttf > sample.pgm";

const HELP_TEXT: &str = "\
usage: sofel help [<SUBCOMMAND>...] [--human | --ai]

Show human-readable or AI-structured help for sofel or a subcommand.
  --human          Output human-readable help (default).
  --ai             Output structured JSON help for AI agents.
  -h, --help       Show this help.
";

const ALL_SUBCOMMAND_NAMES: &[&str] = &[
    "info", "hint", "render", "shape", "paint", "validate", "subset", "help",
];

const ROOT_ARGS: &[HelpAiArg] = &[arg(
    "COMMAND",
    Some("COMMAND"),
    false,
    false,
    "Subcommand to run",
    ALL_SUBCOMMAND_NAMES,
)];

const ROOT_OPTIONS: &[HelpAiOption] = &[flag("help", Some("h"), "Show help")];

const INFO_ARGS: &[HelpAiArg] = &[arg(
    "FONT_FILE",
    Some("FONT_FILE"),
    true,
    false,
    "Input font file",
    &[],
)];

const INFO_OPTIONS: &[HelpAiOption] = &[
    flag("json", None, "Write a JSON object instead of text"),
    opt(
        "face-index",
        None,
        "N",
        false,
        "Inspect only the zero-based face N (default: all faces)",
        &[],
    ),
    flag("help", Some("h"), "Show this help"),
];

const HINT_ARGS: &[HelpAiArg] = &[arg(
    "FILE",
    Some("FILE"),
    true,
    false,
    "Input font file",
    &[],
)];

const HINT_OPTIONS: &[HelpAiOption] = &[
    opt(
        "engine",
        None,
        "ENGINE",
        false,
        "Hinting engine",
        &["auto", "native", "none"],
    ),
    flag("gsub", None, "Also use GSUB and shaped blue zones"),
    opt(
        "hint-property",
        None,
        "MODULE:NAME=VALUE",
        false,
        "Set a hinting module property",
        &[],
    ),
    opt("face", None, "N", false, "The font in a collection", &[]),
    opt(
        "variations",
        None,
        "LIST",
        false,
        "Design coordinates, e.g. wght=500",
        &[],
    ),
    opt(
        "named-instance",
        None,
        "N",
        false,
        "Start at named instance N (zero-based)",
        &[],
    ),
    opt("ppem", None, "P", true, "Pixels per em", &[]),
    opt("glyph", None, "G", true, "Glyph ID", &[]),
    opt(
        "target",
        None,
        "TARGET",
        false,
        "Hinting target",
        &["normal", "light", "mono", "lcd", "lcd-v"],
    ),
];

const RENDER_ARGS: &[HelpAiArg] = &[arg(
    "FONT_FILE",
    Some("FONT_FILE"),
    true,
    false,
    "Input font file",
    &[],
)];

const RENDER_OPTIONS: &[HelpAiOption] = &[
    opt(
        "variations",
        None,
        "LIST",
        false,
        "Design coordinates, e.g. wght=500",
        &[],
    ),
    opt(
        "named-instance",
        None,
        "N",
        false,
        "Start at named instance N (zero-based)",
        &[],
    ),
    opt(
        "face",
        None,
        "N",
        false,
        "The font in a collection (default 0)",
        &[],
    ),
    opt("ppem", None, "N", true, "Pixels per em", &[]),
    opt(
        "hint",
        None,
        "MODE",
        false,
        "Use the selected hinter for an outline glyph",
        &["auto", "native"],
    ),
    opt(
        "hint-property",
        None,
        "MODULE:NAME=VALUE",
        false,
        "Set a hinting module property for this load",
        &[],
    ),
    flag(
        "no-bitmap",
        None,
        "Draw the outline even when there is a bitmap",
    ),
    flag("color", None, "Draw supported color glyphs in color"),
    opt(
        "palette",
        None,
        "N",
        false,
        "The CPAL palette for --color (default 0)",
        &[],
    ),
    opt("glyph", None, "G", false, "The glyph id", &[]),
    opt(
        "char",
        None,
        "U+XXXX",
        false,
        "The character, mapped through the font's cmap",
        &[],
    ),
    opt("text", None, "TEXT", false, "Render one line of text", &[]),
    opt(
        "text-file",
        None,
        "PATH",
        false,
        "Render one UTF-8 line from PATH",
        &[],
    ),
    opt(
        "features",
        None,
        "LIST",
        false,
        "Comma-separated OpenType features",
        &[],
    ),
];

const SHAPE_ARGS: &[HelpAiArg] = &[
    arg(
        "FONT-FILE",
        Some("FONT-FILE"),
        false,
        false,
        "Input font file",
        &[],
    ),
    arg(
        "TEXT",
        Some("TEXT"),
        false,
        false,
        "Text to shape",
        &[],
    ),
];

const SHAPE_OPTIONS: &[HelpAiOption] = &[
    flag("version", None, "The version"),
    flag("list-shapers", None, "The shapers (ot, fallback)"),
    flag("list-font-funcs", None, "The font functions (ot)"),
    flag("list-face-loaders", None, "The face loaders (ot)"),
    opt("text", None, "STRING", false, "The text", &[]),
    opt(
        "text-file",
        None,
        "FILE",
        false,
        "The text, from a file ('-' for stdin)",
        &[],
    ),
    opt(
        "unicodes",
        Some("u"),
        "HEX...",
        false,
        "The text as code points (U+0041,42)",
        &[],
    ),
    opt(
        "text-before",
        None,
        "STRING",
        false,
        "Context before each line",
        &[],
    ),
    opt(
        "text-after",
        None,
        "STRING",
        false,
        "Context after each line",
        &[],
    ),
    opt(
        "unicodes-before",
        None,
        "HEX...",
        false,
        "Context before each line, as code points",
        &[],
    ),
    opt(
        "unicodes-after",
        None,
        "HEX...",
        false,
        "Context after each line, as code points",
        &[],
    ),
    flag(
        "single-par",
        None,
        "The text is one paragraph, not lines",
    ),
    opt(
        "direction",
        None,
        "DIR",
        false,
        "The direction (default: guessed)",
        &["ltr", "rtl", "ttb", "btt"],
    ),
    opt(
        "script",
        None,
        "TAG",
        false,
        "The ISO 15924 script (default: guessed)",
        &[],
    ),
    opt(
        "language",
        None,
        "BCP47",
        false,
        "The language (default: --default-language)",
        &[],
    ),
    opt(
        "default-language",
        None,
        "BCP47",
        false,
        "The language when --language is absent",
        &[],
    ),
    opt(
        "features",
        None,
        "LIST",
        false,
        "Comma-separated features (kern,-liga)",
        &[],
    ),
    opt(
        "font-file",
        None,
        "FILE",
        false,
        "The font ('-' for stdin)",
        &[],
    ),
    opt(
        "face-index",
        Some("y"),
        "N",
        false,
        "The font in a collection (default 0)",
        &[],
    ),
    opt(
        "font-size",
        None,
        "N[,M]|upem",
        false,
        "The scale (default: upem, font units)",
        &[],
    ),
    opt(
        "font-ppem",
        None,
        "N[,M]",
        false,
        "The pixels per em (default 0, none)",
        &[],
    ),
    opt(
        "font-ptem",
        None,
        "PT",
        false,
        "Point size for AAT tracking",
        &[],
    ),
    opt(
        "variations",
        None,
        "LIST",
        false,
        "Comma-separated design coordinates",
        &[],
    ),
    opt(
        "named-instance",
        None,
        "N",
        false,
        "Zero-based named instance",
        &[],
    ),
    opt(
        "output-file",
        Some("o"),
        "FILE",
        false,
        "Write to FILE ('-' for stdout)",
        &[],
    ),
    opt(
        "output-format",
        Some("O"),
        "FORMAT",
        false,
        "Output format",
        &["text", "json"],
    ),
    opt(
        "shaper",
        None,
        "SHAPER",
        false,
        "The shaper (default: ot)",
        &["ot", "fallback"],
    ),
    opt(
        "num-iterations",
        Some("n"),
        "N",
        false,
        "Shape each line N times (default 1)",
        &[],
    ),
    flag(
        "batch",
        None,
        "Read semicolon-separated command lines from stdin",
    ),
];

const PAINT_ARGS: &[HelpAiArg] = &[arg(
    "FILE",
    Some("FILE"),
    true,
    false,
    "Input font file",
    &[],
)];

const PAINT_OPTIONS: &[HelpAiOption] = &[
    opt(
        "face",
        None,
        "N",
        false,
        "The font in a collection (default 0)",
        &[],
    ),
    opt(
        "palette",
        None,
        "P",
        false,
        "The CPAL palette (default 0)",
        &[],
    ),
    opt(
        "foreground",
        None,
        "RRGGBBAA",
        false,
        "The foreground color as hex RRGGBBAA (default 000000ff)",
        &[],
    ),
    opt(
        "ppem",
        None,
        "P",
        false,
        "The pixels per em for bitmap strikes (default 0: the largest)",
        &[],
    ),
    opt(
        "variations",
        None,
        "LIST",
        false,
        "Design coordinates, e.g. wght=500,wdth=90",
        &[],
    ),
    opt(
        "named-instance",
        None,
        "N",
        false,
        "Start at named instance N (zero-based)",
        &[],
    ),
    flag("exact", None, "Write numbers as f32 bits in hex"),
    opt("glyph", None, "G", false, "The glyph id", &[]),
    opt(
        "char",
        None,
        "U+XXXX",
        false,
        "The character, mapped through the font's cmap",
        &[],
    ),
];

const VALIDATE_ARGS: &[HelpAiArg] = &[arg(
    "FILE",
    Some("FILE"),
    true,
    true,
    "Font file(s) to validate",
    &[],
)];

const VALIDATE_OPTIONS: &[HelpAiOption] = &[
    flag("json", None, "Write one JSON object per line (JSON Lines)"),
    flag("help", Some("h"), "Show this help"),
];

const SUBSET_ARGS: &[HelpAiArg] = &[
    arg(
        "FONT-FILE",
        Some("FONT-FILE"),
        false,
        false,
        "Input font file",
        &[],
    ),
    arg(
        "TEXT",
        Some("TEXT"),
        false,
        false,
        "Text characters to retain",
        &[],
    ),
];

const SUBSET_OPTIONS: &[HelpAiOption] = &[
    opt("font-file", None, "filename", false, "Set font file-name", &[]),
    opt(
        "face-index",
        Some("y"),
        "index",
        false,
        "Set face index (default: 0)",
        &[],
    ),
    opt(
        "gids",
        Some("g"),
        "list",
        false,
        "Glyph ids or ranges (decimal)",
        &[],
    ),
    opt(
        "gids-file",
        None,
        "filename",
        false,
        "Read glyph ids or ranges from a file",
        &[],
    ),
    opt("glyphs", None, "list", false, "Glyph names", &[]),
    opt(
        "glyphs-file",
        None,
        "filename",
        false,
        "Read glyph names from a file",
        &[],
    ),
    opt("text", Some("t"), "string", false, "Text", &[]),
    opt(
        "text-file",
        None,
        "filename",
        false,
        "Read text from a file",
        &[],
    ),
    opt(
        "unicodes",
        Some("u"),
        "list",
        false,
        "Unicode code points or ranges (hex)",
        &[],
    ),
    opt(
        "unicodes-file",
        None,
        "filename",
        false,
        "Read code points or ranges from a file",
        &[],
    ),
    opt(
        "variations",
        None,
        "list",
        false,
        "Instantiate a variable font",
        &[],
    ),
    flag("keep-everything", None, "Keep everything"),
    flag("no-hinting", None, "Drop hinting instructions"),
    flag("retain-gids", None, "Retain glyph ids"),
    opt(
        "output-file",
        Some("o"),
        "filename",
        false,
        "Set output file-name (- for stdout)",
        &[],
    ),
    opt(
        "num-iterations",
        Some("n"),
        "N",
        false,
        "Run the subsetter N times (default: 1)",
        &[],
    ),
    flag(
        "batch",
        None,
        "Read argument lines separated by ; from stdin",
    ),
    flag("version", None, "Show the version"),
];

const HELP_ARGS: &[HelpAiArg] = &[arg(
    "SUBCOMMAND",
    Some("SUBCOMMAND"),
    false,
    true,
    "Subcommand to describe",
    ALL_SUBCOMMAND_NAMES,
)];

const HELP_OPTIONS: &[HelpAiOption] = &[
    flag("human", None, "Output human-readable help (default)"),
    flag("ai", None, "Output structured JSON help for AI agents"),
    flag("help", Some("h"), "Show this help"),
];

const HELP_COMMAND: Command = Command {
    name: "help",
    purpose: "Show human-readable or AI-structured help",
    help: HELP_TEXT,
    usage: "sofel help [<SUBCOMMAND>...] [--human | --ai]",
    args: HELP_ARGS,
    options: HELP_OPTIONS,
    examples: &[
        "sofel help",
        "sofel help --ai",
        "sofel help render --ai",
    ],
};

const COMMANDS: &[Command] = &[
    Command {
        name: "info",
        purpose: "Inspect font licenses and OpenType features",
        help: info::HELP,
        usage: "sofel info [--json] [--face-index N] FONT_FILE",
        args: INFO_ARGS,
        options: INFO_OPTIONS,
        examples: &["sofel info --json font.ttc"],
    },
    Command {
        name: "hint",
        purpose: "Inspect an auto-hinted glyph slot",
        help: hint::HELP,
        usage: "sofel hint [--engine auto|native|none] [--gsub] [--hint-property MODULE:NAME=VALUE] [--face N] [--variations LIST] [--named-instance N] --ppem P --glyph G [--target normal|light|mono|lcd|lcd-v] FILE",
        args: HINT_ARGS,
        options: HINT_OPTIONS,
        examples: &["sofel hint --gsub --ppem 16 --glyph 42 font.ttf"],
    },
    Command {
        name: "render",
        purpose: "Render a glyph or a line of text to an image",
        help: render::HELP,
        usage: "sofel render [OPTIONS] FONT_FILE",
        args: RENDER_ARGS,
        options: RENDER_OPTIONS,
        examples: &[
            RENDER_EXAMPLE,
            "sofel render --ppem 48 --text-file sample.txt font.ttf > sample.pgm",
            "sofel render --ppem 48 --color --text \"Hello\" font.ttf > hello.pam",
        ],
    },
    Command {
        name: "shape",
        purpose: "Inspect glyph IDs and positions",
        help: shape::HELP,
        usage: "sofel shape [OPTION...] FONT-FILE [TEXT]",
        args: SHAPE_ARGS,
        options: SHAPE_OPTIONS,
        examples: &["sofel shape -O json --no-glyph-names font.ttf office"],
    },
    Command {
        name: "paint",
        purpose: "Inspect a color glyph's paint commands",
        help: paint::HELP,
        usage: "sofel paint [--face N] [--palette P] [--foreground RRGGBBAA] [--ppem P] [--exact] (--glyph G | --char U+XXXX) FILE",
        args: PAINT_ARGS,
        options: PAINT_OPTIONS,
        examples: &["sofel paint --glyph 26 color.ttf"],
    },
    Command {
        name: "validate",
        purpose: "Check a font for errors",
        help: validate::HELP,
        usage: "sofel validate [--json] FILE...",
        args: VALIDATE_ARGS,
        options: VALIDATE_OPTIONS,
        examples: &["sofel validate --json font.ttf"],
    },
    Command {
        name: "subset",
        purpose: "Create a font containing selected characters",
        help: subset::HELP,
        usage: "sofel subset [OPTION...] [FONT-FILE] [TEXT]",
        args: SUBSET_ARGS,
        options: SUBSET_OPTIONS,
        examples: &["sofel subset --output-file=small.ttf font.ttf office"],
    },
];

fn opt_str_json(value: Option<&str>) -> String {
    value.map_or_else(|| String::from("null"), json::string)
}

fn bool_json(value: bool) -> String {
    String::from(if value { "true" } else { "false" })
}

impl HelpAiDocument {
    fn to_json(&self) -> String {
        let path = json::array(self.path.iter().map(|s| json::string(s)));
        let args = json::array(self.args.iter().map(|a| {
            json::object([
                ("name", json::string(a.name)),
                ("value_name", opt_str_json(a.value_name)),
                ("required", bool_json(a.required)),
                ("multiple", bool_json(a.multiple)),
                ("help", opt_str_json(a.help)),
                (
                    "possible_values",
                    json::array(a.possible_values.iter().map(|s| json::string(s))),
                ),
            ])
        }));
        let options = json::array(self.options.iter().map(|o| {
            json::object([
                ("long", opt_str_json(o.long)),
                ("short", opt_str_json(o.short)),
                ("value_name", opt_str_json(o.value_name)),
                ("required", bool_json(o.required)),
                ("takes_value", bool_json(o.takes_value)),
                ("help", opt_str_json(o.help)),
                (
                    "possible_values",
                    json::array(o.possible_values.iter().map(|s| json::string(s))),
                ),
                ("env", opt_str_json(o.env)),
            ])
        }));
        let subcommands = json::array(self.subcommands.iter().map(|s| {
            json::object([
                ("name", json::string(s.name)),
                ("about", opt_str_json(s.about)),
            ])
        }));
        let examples = json::array(self.examples.iter().map(|s| json::string(s)));

        json::object([
            ("schema_version", json::string(self.schema_version)),
            ("command", json::string(self.command)),
            ("path", path),
            ("about", opt_str_json(self.about)),
            ("usage", json::string(self.usage)),
            ("args", args),
            ("options", options),
            ("subcommands", subcommands),
            ("examples", examples),
        ])
    }
}

fn find_help_command(name: &str) -> Option<&'static Command> {
    if name == HELP_COMMAND.name {
        Some(&HELP_COMMAND)
    } else {
        COMMANDS.iter().find(|c| c.name == name)
    }
}

fn root_ai_document() -> HelpAiDocument {
    let subcommands = COMMANDS
        .iter()
        .chain(std::iter::once(&HELP_COMMAND))
        .map(|cmd| HelpAiSubcommand {
            name: cmd.name,
            about: Some(cmd.purpose),
        })
        .collect();
    HelpAiDocument {
        schema_version: "1",
        command: "sofel",
        path: vec!["sofel"],
        about: Some("Unified font inspection, shaping, rendering, validation and subsetting CLI"),
        usage: "sofel COMMAND [OPTIONS]",
        args: ROOT_ARGS.to_vec(),
        options: ROOT_OPTIONS.to_vec(),
        subcommands,
        examples: vec![RENDER_EXAMPLE],
    }
}

fn subcommand_ai_document(cmd: &Command) -> HelpAiDocument {
    HelpAiDocument {
        schema_version: "1",
        command: cmd.name,
        path: vec!["sofel", cmd.name],
        about: Some(cmd.purpose),
        usage: cmd.usage,
        args: cmd.args.to_vec(),
        options: cmd.options.to_vec(),
        subcommands: Vec::new(),
        examples: cmd.examples.to_vec(),
    }
}

fn list(out: &mut dyn Write) -> std::io::Result<()> {
    writeln!(out, "usage: sofel COMMAND [OPTIONS]\n")?;
    for cmd in COMMANDS.iter().chain(std::iter::once(&HELP_COMMAND)) {
        writeln!(out, "  {:10} {}", cmd.name, cmd.purpose)?;
    }
    writeln!(
        out,
        "\nExample: {}\nUse 'sofel help COMMAND' for options and examples.\n\nAI Help:\n  sofel help [<SUBCOMMAND>...] --ai    Output structured JSON help for AI agents",
        RENDER_EXAMPLE
    )
}

fn detail(cmd: &Command, out: &mut dyn Write) -> std::io::Result<()> {
    let usage = cmd.help.replace(
        &format!("sofel-{}", cmd.name),
        &format!("sofel {}", cmd.name),
    );
    let example = cmd.examples.first().copied().unwrap_or("");
    write!(out, "{usage}\nExample: {example}\n")?;
    if cmd.name == "render" {
        writeln!(
            out,
            "         sofel render --ppem 48 --text-file sample.txt font.ttf > sample.pgm\n         sofel render --ppem 48 --color --text \"Hello\" font.ttf > hello.pam\n\nText rendering: use --text TEXT or --text-file PATH instead of --glyph/--char.\nWrites an outline-only grayscale PGM, or a P7 RGB_ALPHA PAM with --color [--palette N].\nUse --features=LIST to select OpenType features.\nText files contain one UTF-8 line, optionally ending in LF or CRLF."
        )?;
    }
    Ok(())
}

fn invalid_message(arg: &str, err: &mut dyn Write) -> std::io::Result<i32> {
    writeln!(err, "sofel: unexpected argument '{arg}'. Try 'sofel help'.")?;
    Ok(2)
}

fn parse_help_args<'a>(args: &'a [OsString]) -> Result<HelpRequest<'a>, String> {
    let mut format: Option<HelpFormat> = None;
    let mut subcommands = Vec::new();
    for arg in args {
        let Some(s) = arg.to_str() else {
            return Err(format!(
                "sofel: unexpected argument '{}'. Try 'sofel help'.",
                arg.to_string_lossy()
            ));
        };
        match s {
            "--human" => {
                if matches!(format, Some(HelpFormat::Ai)) {
                    return Err(
                        "sofel: cannot specify both '--human' and '--ai'. Try 'sofel help'."
                            .to_owned(),
                    );
                }
                format = Some(HelpFormat::Human);
            }
            "--ai" => {
                if matches!(format, Some(HelpFormat::Human)) {
                    return Err(
                        "sofel: cannot specify both '--human' and '--ai'. Try 'sofel help'."
                            .to_owned(),
                    );
                }
                format = Some(HelpFormat::Ai);
            }
            "-h" | "--help" => {
                if matches!(format, Some(HelpFormat::Ai)) {
                    return Err(
                        "sofel: cannot specify both '--human' and '--ai'. Try 'sofel help'."
                            .to_owned(),
                    );
                }
                format = Some(HelpFormat::Human);
            }
            _ if s.starts_with('-') => {
                return Err(format!("sofel: unexpected argument '{s}'. Try 'sofel help'."));
            }
            _ => subcommands.push(s),
        }
    }
    Ok(HelpRequest {
        subcommands,
        format: format.unwrap_or(HelpFormat::Human),
    })
}

fn run_help(
    args: &[OsString],
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> std::io::Result<i32> {
    let req = match parse_help_args(args) {
        Ok(req) => req,
        Err(message) => {
            writeln!(err, "{message}")?;
            return Ok(2);
        }
    };
    match req.subcommands.as_slice() {
        [] => {
            match req.format {
                HelpFormat::Human => list(out)?,
                HelpFormat::Ai => writeln!(out, "{}", root_ai_document().to_json())?,
            }
            Ok(0)
        }
        [name] => {
            let Some(cmd) = find_help_command(name) else {
                return invalid_message(name, err);
            };
            match req.format {
                HelpFormat::Human => detail(cmd, out)?,
                HelpFormat::Ai => writeln!(out, "{}", subcommand_ai_document(cmd).to_json())?,
            }
            Ok(0)
        }
        [name, extra, ..] => {
            if find_help_command(name).is_none() {
                invalid_message(name, err)
            } else {
                invalid_message(extra, err)
            }
        }
    }
}

fn run(args: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> std::io::Result<i32> {
    let (name, rest) = match args {
        [] => {
            list(out)?;
            return Ok(0);
        }
        [flag] if flag == "-h" || flag == "--help" => {
            list(out)?;
            return Ok(0);
        }
        [cmd, rest @ ..] if cmd == "help" => return run_help(rest, out, err),
        [name, rest @ ..] => (name, rest),
    };
    let Some(cmd) = COMMANDS.iter().find(|c| name == c.name) else {
        return invalid_message(&name.to_string_lossy(), err);
    };
    if matches!(rest, [flag] if flag == "-h" || flag == "--help") {
        detail(cmd, out)?;
        return Ok(0);
    }
    Ok(match cmd.name {
        "hint" => hint::run(rest, out, err),
        "info" => info::run(rest, out, err),
        "render" => render::run_unified(rest, out, err),
        "shape" => shape::run(rest, out, err),
        "paint" => paint::run(rest, out, err),
        "validate" => validate::run(rest, out, err),
        "subset" => subset::run(rest, &mut std::io::stdin().lock(), out, err),
        _ => return invalid_message(&name.to_string_lossy(), err),
    })
}

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    std::process::exit(run(&args, &mut stdout().lock(), &mut stderr().lock()).unwrap_or(1));
}

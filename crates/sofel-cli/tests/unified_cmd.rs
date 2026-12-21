#![allow(clippy::unwrap_used)]

use std::process::{Command, Output};

fn run(bin: &str, args: &[&str]) -> Output {
    Command::new(bin).args(args).output().unwrap()
}

const BIN: &str = env!("CARGO_BIN_EXE_sofel");
const TOOLS: [(&str, &str); 5] = [
    ("shape", env!("CARGO_BIN_EXE_sofel-shape")),
    ("render", env!("CARGO_BIN_EXE_sofel-render")),
    ("paint", env!("CARGO_BIN_EXE_sofel-paint")),
    ("validate", env!("CARGO_BIN_EXE_sofel-validate")),
    ("subset", env!("CARGO_BIN_EXE_sofel-subset")),
];

#[test]
fn adr0071_i1_i2_help_forms_and_examples() {
    let list = run(BIN, &[]);
    assert!(list.status.success() && list.stderr.is_empty());
    for arg in ["--help", "-h", "help"] {
        assert_eq!(run(BIN, &[arg]), list);
    }
    for (name, _) in TOOLS {
        assert!(String::from_utf8_lossy(&list.stdout).contains(name));
        let detail = run(BIN, &["help", name]);
        assert!(detail.status.success() && detail.stderr.is_empty());
        for flag in ["--help", "-h"] {
            assert_eq!(run(BIN, &[name, flag]), detail);
        }
        let text = String::from_utf8_lossy(&detail.stdout);
        assert!(text.contains(&format!("usage: sofel {name} ")));
        assert!(text.contains("Example"));
    }
    assert!(
        String::from_utf8_lossy(&run(BIN, &["help", "render"]).stdout)
            .contains("--text-file sample.txt")
    );
}

#[test]
fn adr0071_i3_command_parity() {
    for (name, binary) in TOOLS {
        for args in [&[][..], &["missing-example-font.ttf"][..]] {
            let mut unified = vec![name];
            unified.extend_from_slice(args);
            assert_eq!(run(BIN, &unified), run(binary, args));
        }
    }
}

#[test]
fn adr0071_i4_unknown_command() {
    for (args, bad) in [
        (&["renderer"][..], "renderer"),
        (&["help", "renderer"], "renderer"),
        (&["help", "render", "extra"], "extra"),
    ] {
        let output = run(BIN, args);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(error.contains(bad) && error.contains("sofel help"));
    }
}

#[path = "../../sofel-read/tests/support/build.rs"]
#[allow(
    dead_code,
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::panic,
    clippy::expect_used
)]
mod build;

#[test]
fn adr0071_i3_generated_files_and_output() {
    use build::*;
    let dir = std::env::temp_dir().join(format!("sofel-parity-{}", std::process::id()));
    let unified = dir.join("unified");
    let legacy = dir.join("legacy");
    let square = simple_glyph(
        &[&[
            Pt::On(0, 0),
            Pt::On(0, 1000),
            Pt::On(1000, 1000),
            Pt::On(1000, 0),
        ]],
        false,
        &[],
    );
    let font = glyph_font_with(
        &[Vec::new(), square.clone(), square],
        true,
        false,
        vec![
            (b"COLR", colr_v0(&[(1, 0, 1)], &[(2, 0)])),
            (b"CPAL", cpal(1, &[0], &[[0, 0, 255, 255]], None)),
        ],
    );
    for d in [&unified, &legacy] {
        std::fs::create_dir_all(d).unwrap();
        std::fs::write(d.join("font.ttf"), &font).unwrap();
    }
    for (name, bin) in TOOLS {
        let args: &[&str] = match name {
            "shape" => &["font.ttf", "A"],
            "render" => &["--ppem", "12", "--glyph", "1", "font.ttf"],
            "validate" => &["--json", "font.ttf"],
            "paint" => &["--glyph", "1", "font.ttf"],
            _ => &["--output-file=out.ttf", "font.ttf", "A"],
        };
        let old = Command::new(bin)
            .args(args)
            .current_dir(&legacy)
            .output()
            .unwrap();
        let new = Command::new(BIN)
            .arg(name)
            .args(args)
            .current_dir(&unified)
            .output()
            .unwrap();
        assert_eq!(new, old, "{name}");
        if name == "render" {
            assert_eq!(
                new.stdout,
                [&b"P5\n# left 0 top 12\n12 12\n255\n"[..], &[0; 144]].concat()
            );
        }
    }
    assert_eq!(
        std::fs::read(legacy.join("out.ttf")).unwrap(),
        std::fs::read(unified.join("out.ttf")).unwrap()
    );
    std::fs::remove_dir_all(dir).unwrap();
}

mod json_reader {
    #[derive(Debug, PartialEq)]
    pub enum Value {
        Null,
        Bool(bool),
        String(String),
        Array(Vec<Value>),
        Object(Vec<(String, Value)>),
        Number,
    }

    impl Value {
        pub fn field(&self, key: &str) -> Option<&Value> {
            let Value::Object(fields) = self else {
                return None;
            };
            fields.iter().find(|(k, _)| k == key).map(|(_, v)| v)
        }

        pub fn as_str(&self) -> Option<&str> {
            let Value::String(s) = self else {
                return None;
            };
            Some(s)
        }

        pub fn as_array(&self) -> Option<&[Value]> {
            let Value::Array(items) = self else {
                return None;
            };
            Some(items)
        }
    }

    fn ws(s: &[u8]) -> &[u8] {
        let n = s
            .iter()
            .take_while(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r'))
            .count();
        s.get(n..).unwrap_or(&[])
    }

    fn string(s: &[u8]) -> Option<(String, &[u8])> {
        let mut s = s.strip_prefix(b"\"")?;
        let mut out = Vec::new();
        loop {
            let (&b, rest) = s.split_first()?;
            s = rest;
            match b {
                b'"' => return Some((String::from_utf8(out).ok()?, s)),
                b'\\' => {
                    let (&e, rest) = s.split_first()?;
                    s = rest;
                    let c = match e {
                        b'"' | b'\\' | b'/' => char::from(e),
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let hex = std::str::from_utf8(s.get(..4)?).ok()?;
                            s = s.get(4..)?;
                            char::from_u32(u32::from_str_radix(hex, 16).ok()?)?
                        }
                        _ => return None,
                    };
                    out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                }
                0x00..=0x1f => return None,
                _ => out.push(b),
            }
        }
    }

    fn sequence<T>(
        s: &[u8],
        open: u8,
        close: u8,
        item: impl Fn(&[u8]) -> Option<(T, &[u8])>,
    ) -> Option<(Vec<T>, &[u8])> {
        let mut s = ws(s.strip_prefix(&[open])?);
        let mut out = Vec::new();
        if let Some(rest) = s.strip_prefix(&[close]) {
            return Some((out, rest));
        }
        loop {
            let (v, rest) = item(s)?;
            out.push(v);
            s = ws(rest);
            if let Some(rest) = s.strip_prefix(&[close]) {
                return Some((out, rest));
            }
            s = ws(s.strip_prefix(b",")?);
        }
    }

    pub fn parse(s: &[u8]) -> Option<Value> {
        let (v, rest) = value(s)?;
        rest.is_empty().then_some(v)
    }

    fn value(s: &[u8]) -> Option<(Value, &[u8])> {
        let s = ws(s);
        let (v, rest) = if let Some(rest) = s.strip_prefix(b"null") {
            (Value::Null, rest)
        } else if let Some(rest) = s.strip_prefix(b"true") {
            (Value::Bool(true), rest)
        } else if let Some(rest) = s.strip_prefix(b"false") {
            (Value::Bool(false), rest)
        } else {
            match s.first()? {
                b'"' => string(s).map(|(v, r)| (Value::String(v), r))?,
                b'[' => sequence(s, b'[', b']', value).map(|(v, r)| (Value::Array(v), r))?,
                b'{' => sequence(s, b'{', b'}', |s| {
                    let (k, r) = string(ws(s))?;
                    let (v, r) = value(ws(ws(r).strip_prefix(b":")?))?;
                    Some(((k, v), r))
                })
                .map(|(v, r)| (Value::Object(v), r))?,
                b'-' | b'0'..=b'9' => {
                    let n = s
                        .iter()
                        .take_while(|b| matches!(b, b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9'))
                        .count();
                    std::str::from_utf8(s.get(..n)?).ok()?.parse::<f64>().ok()?;
                    (Value::Number, s.get(n..)?)
                }
                _ => return None,
            }
        };
        Some((v, ws(rest)))
    }
}

#[test]
fn adr0260_i1_help_defaults_to_human_and_rejects_conflicting_flags() {
    let default_root = run(BIN, &["help"]);
    assert!(default_root.status.success() && default_root.stderr.is_empty());
    assert_eq!(run(BIN, &["help", "--human"]), default_root);

    let default_render = run(BIN, &["help", "render"]);
    assert!(default_render.status.success() && default_render.stderr.is_empty());
    assert_eq!(run(BIN, &["help", "render", "--human"]), default_render);
    assert_eq!(run(BIN, &["help", "--human", "render"]), default_render);

    for args in [
        &["help", "--human", "--ai"][..],
        &["help", "render", "--ai", "--human"][..],
    ] {
        let output = run(BIN, args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert!(!output.stderr.is_empty(), "{args:?}");
    }
}

#[test]
fn adr0260_i2_help_ai_outputs_valid_json_for_root_and_subcommands() {
    let all_subcommands = [
        "info", "hint", "render", "shape", "paint", "validate", "subset", "help",
    ];
    let required_keys = [
        "schema_version",
        "command",
        "path",
        "about",
        "usage",
        "args",
        "options",
        "subcommands",
        "examples",
    ];

    let root = run(BIN, &["help", "--ai"]);
    assert!(root.status.success() && root.stderr.is_empty());
    let root_doc = json_reader::parse(&root.stdout).unwrap();
    for key in required_keys {
        assert!(root_doc.field(key).is_some(), "missing root key {key}");
    }
    assert_eq!(
        root_doc.field("schema_version").and_then(|v| v.as_str()),
        Some("1")
    );
    assert_eq!(
        root_doc.field("command").and_then(|v| v.as_str()),
        Some("sofel")
    );
    let root_path: Vec<&str> = root_doc
        .field("path")
        .and_then(|v| v.as_array())
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(root_path, vec!["sofel"]);
    let listed_subcommands: Vec<&str> = root_doc
        .field("subcommands")
        .and_then(|v| v.as_array())
        .unwrap()
        .iter()
        .map(|item| {
            assert!(item.field("about").and_then(|v| v.as_str()).is_some());
            item.field("name").and_then(|v| v.as_str()).unwrap()
        })
        .collect();
    for cmd in all_subcommands {
        assert!(
            listed_subcommands.contains(&cmd),
            "root subcommands missing {cmd}: {listed_subcommands:?}"
        );
    }

    for cmd in all_subcommands {
        let out = run(BIN, &["help", cmd, "--ai"]);
        assert!(out.status.success() && out.stderr.is_empty(), "{cmd}");
        let doc = json_reader::parse(&out.stdout).unwrap();
        for key in required_keys {
            assert!(doc.field(key).is_some(), "{cmd}: missing key {key}");
        }
        assert_eq!(
            doc.field("schema_version").and_then(|v| v.as_str()),
            Some("1")
        );
        assert_eq!(doc.field("command").and_then(|v| v.as_str()), Some(cmd));
        let path: Vec<&str> = doc
            .field("path")
            .and_then(|v| v.as_array())
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(path, vec!["sofel", cmd]);
    }

    assert_eq!(
        run(BIN, &["help", "--ai", "render"]).stdout,
        run(BIN, &["help", "render", "--ai"]).stdout
    );
}

#[test]
fn adr0260_i3_help_unknown_or_extra_subcommand_fails_with_nonzero_exit() {
    for args in [
        &["help", "unknown", "--ai"][..],
        &["help", "unknown", "--human"][..],
        &["help", "render", "extra", "--ai"][..],
        &["help", "render", "extra", "--human"][..],
    ] {
        let output = run(BIN, args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert!(!output.stderr.is_empty(), "{args:?}");
    }
}

#[test]
fn adr0260_i4_no_args_prints_human_help_with_ai_guidance() {
    let output = run(BIN, &[]);
    assert!(output.status.success() && output.stderr.is_empty());
    let text = String::from_utf8_lossy(&output.stdout);
    for cmd in [
        "info", "hint", "render", "shape", "paint", "validate", "subset", "help",
    ] {
        assert!(text.contains(cmd), "missing subcommand {cmd} in:\n{text}");
    }
    assert!(
        text.contains("AI Help:"),
        "missing AI Help section in:\n{text}"
    );
    assert!(
        text.contains("sofel help [<SUBCOMMAND>...] --ai"),
        "missing --ai guidance in:\n{text}"
    );
}

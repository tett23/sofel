//! `sofel-validate`: validate sfnt, CEF, bare CFF, and legacy fonts (ADR 0008, 0065, 0157).

use std::ffi::OsString;
use std::io::Write;
use std::path::Path;

use sofel_read::{DetailValue, Diagnostic, Kind, Severity};
use sofel_validate::{
    CollectionLayoutDamage, FaceLayoutDamage, FileValidation, LayoutDamageSummary,
};

use crate::json;

/// The usage text, printed for `--help` and after a usage error.
pub const HELP: &str = "\
usage: sofel-validate [--json] FILE...

Validates sfnt fonts, TTC/OTC collections, CEF, bare CFF 1, CID Type 1, PFA, PFB, Type 42, BDF, PCF, PFR, FNT, and FON fonts.
Tables without a validator are skipped.

Each problem is one line on standard output:

  <path>[#<font>]: <table>+0x<offset>: <error|warning>: <message>

<font> is the index in a collection and is omitted for single fonts.
<table> is the table tag; `sfnt` is the table directory and `ttcf` the
collection header. <offset> is from the start of the table (or of the
directory or file).

--json writes one JSON object per line (JSON Lines) instead, with keys:

  path      the file path (string)
  font      the index in a collection (number), or null
  table     the table tag (string of 4 characters)
  offset    the offset from the start of the table (number)
  severity  \"error\" or \"warning\"
  kind      the identifier of the problem, e.g. \"segments_not_sorted\"
  message   a description for people (string)
  details   an object with the values of the problem, e.g. expected and
            found values

For GDEF, GSUB and GPOS, validation ends with a layout damage summary
for each font containing those tables. It counts distinct table offsets
with structural errors or warnings. If a reference cannot be followed or the walk limit is
reached, the count is a lower bound (at least N). JSON summaries have
kind layout_damage_summary, damage_count, complete, locations,
unchecked and work_limit_tables. Each location retains all its reasons.
Collections also end with a layout_damage_total summary across faces.

Nothing is written for a file without problems or layout tables.

Exit status:
  0  no errors (warnings may have been written)
  1  at least one error
  2  wrong usage, or a file could not be read; the other files are still
     validated
";

/// Runs the command with `args` (without the program name). Returns the
/// exit status.
pub fn run(args: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let mut as_json = false;
    let mut files = Vec::new();
    for a in args {
        match a.to_str() {
            Some("--help" | "-h") => {
                let _ = out.write_all(HELP.as_bytes());
                return 0;
            }
            Some("--json") => as_json = true,
            Some(s) if s.starts_with('-') && s.len() > 1 => {
                let _ = writeln!(err, "sofel-validate: unknown option {s}\n\n{HELP}");
                return 2;
            }
            _ => files.push(a),
        }
    }
    if files.is_empty() {
        let _ = writeln!(err, "sofel-validate: no files given\n\n{HELP}");
        return 2;
    }

    let mut errors = false;
    let mut unreadable = false;
    for path in files {
        let path = Path::new(path);
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                let _ = writeln!(err, "sofel-validate: {}: {e}", path.display());
                unreadable = true;
                continue;
            }
        };
        let name = path.display().to_string();
        let result = sofel_validate::validate(&bytes);
        errors |= result.has_errors();
        emit_validation(&name, &result, as_json, out);
    }
    if unreadable {
        2
    } else if errors {
        1
    } else {
        0
    }
}

fn emit_validation(path: &str, result: &FileValidation, as_json: bool, out: &mut dyn Write) {
    let Some(total) = &result.total_layout_damage else {
        for d in &result.diagnostics {
            emit_diagnostic(path, d.font, &d.diagnostic, as_json, out);
        }
        for s in &result.layout_damage {
            emit_summary(path, s.font, &s.summary, as_json, out);
        }
        return;
    };

    let mut diags = result.diagnostics.iter().peekable();
    let mut summaries = result.layout_damage.iter().peekable();
    while let Some(d) = diags.peek()
        && d.font.is_none()
    {
        if let Some(d) = diags.next() {
            emit_diagnostic(path, d.font, &d.diagnostic, as_json, out);
        }
    }
    loop {
        match (
            diags.peek().and_then(|d| d.font),
            summaries.peek().and_then(|s| s.font),
        ) {
            (Some(df), Some(sf)) if df <= sf => {
                if let Some(d) = diags.next() {
                    emit_diagnostic(path, d.font, &d.diagnostic, as_json, out);
                }
            }
            (Some(_), Some(_)) | (None, Some(_)) => {
                if let Some(s) = summaries.next() {
                    emit_summary(path, s.font, &s.summary, as_json, out);
                }
            }
            (Some(_), None) => {
                if let Some(d) = diags.next() {
                    emit_diagnostic(path, d.font, &d.diagnostic, as_json, out);
                }
            }
            (None, None) => break,
        }
    }
    for s in summaries {
        emit_summary(path, s.font, &s.summary, as_json, out);
    }
    let line = if as_json {
        total_json(path, total, &result.layout_damage)
    } else {
        total_text(path, total, &result.layout_damage)
    };
    let _ = writeln!(out, "{line}");
}

fn emit_diagnostic(
    path: &str,
    font: Option<u32>,
    diagnostic: &Diagnostic,
    as_json: bool,
    out: &mut dyn Write,
) {
    let line = if as_json {
        json_line(path, font, diagnostic)
    } else {
        text_line(path, font, diagnostic)
    };
    let _ = writeln!(out, "{line}");
}

fn emit_summary(
    path: &str,
    font: Option<u32>,
    summary: &LayoutDamageSummary,
    as_json: bool,
    out: &mut dyn Write,
) {
    let line = if as_json {
        summary_json(summary, path, font)
    } else {
        summary_text(summary, path, font)
    };
    let _ = writeln!(out, "{line}");
}

fn reasons_json(items: &[Kind]) -> String {
    format!(
        "[{}]",
        items
            .iter()
            .map(|reason| json::object([
                ("kind", json::string(reason.id())),
                ("message", json::string(&reason.to_string())),
            ]))
            .collect::<Vec<_>>()
            .join(",")
    )
}

fn summary_text(summary: &LayoutDamageSummary, path: &str, font: Option<u32>) -> String {
    let face = font.map(|n| format!("#{n}")).unwrap_or_default();
    let count = summary.damage_count();
    let complete = summary.complete();
    let status = if complete {
        format!("{count}")
    } else {
        format!("at least {count}")
    };
    let mut line = format!(
        "{path}{face}: layout damage: {status} location(s); {}",
        if complete { "complete" } else { "incomplete" }
    );
    for ((tag, source), reasons) in &summary.unchecked {
        for reason in reasons {
            line.push_str(&format!("; unchecked {tag}+{source:#x}: {reason}"));
        }
    }
    for tag in &summary.limits {
        line.push_str(&format!("; unchecked {tag}: work limit exceeded"));
    }
    line
}

fn summary_json(summary: &LayoutDamageSummary, path: &str, font: Option<u32>) -> String {
    let locations = summary
        .locations
        .iter()
        .map(|(&(tag, offset), kinds)| {
            json::object([
                ("table", json::string(&tag.to_string())),
                ("offset", offset.to_string()),
                ("reasons", reasons_json(kinds)),
            ])
        })
        .collect::<Vec<_>>()
        .join(",");
    let unchecked = summary
        .unchecked
        .iter()
        .map(|(&(tag, offset), kinds)| {
            json::object([
                ("table", json::string(&tag.to_string())),
                ("offset", offset.to_string()),
                ("reasons", reasons_json(kinds)),
            ])
        })
        .collect::<Vec<_>>()
        .join(",");
    let limits = summary
        .limits
        .iter()
        .map(|tag| json::string(&tag.to_string()))
        .collect::<Vec<_>>()
        .join(",");
    json::object([
        ("path", json::string(path)),
        (
            "font",
            font.map_or_else(|| "null".to_string(), |n| n.to_string()),
        ),
        ("kind", json::string("layout_damage_summary")),
        ("damage_count", summary.damage_count().to_string()),
        ("complete", summary.complete().to_string()),
        ("locations", format!("[{locations}]")),
        ("unchecked", format!("[{unchecked}]")),
        ("work_limit_tables", format!("[{limits}]")),
    ])
}

fn total_text(path: &str, total: &CollectionLayoutDamage, faces: &[FaceLayoutDamage]) -> String {
    let amount = if total.complete {
        total.damage_count.to_string()
    } else {
        format!("at least {}", total.damage_count)
    };
    let mut line = format!(
        "{path}: layout damage total: {amount} location(s) across {} face(s); {}",
        total.face_count,
        if total.complete {
            "complete"
        } else {
            "incomplete"
        }
    );
    for entry in faces {
        let face = entry.font.unwrap_or(0);
        for ((tag, source), reasons) in &entry.summary.unchecked {
            for reason in reasons {
                line.push_str(&format!("; unchecked #{face} {tag}+{source:#x}: {reason}"));
            }
        }
        for tag in &entry.summary.limits {
            line.push_str(&format!("; unchecked #{face} {tag}: work limit exceeded"));
        }
    }
    line
}

fn total_json(path: &str, total: &CollectionLayoutDamage, faces: &[FaceLayoutDamage]) -> String {
    let mut locations = Vec::new();
    let mut unchecked = Vec::new();
    let mut limits = Vec::new();
    for entry in faces {
        let face = entry.font.unwrap_or(0);
        for (&(tag, offset), kinds) in &entry.summary.locations {
            locations.push(json::object([
                ("font", face.to_string()),
                ("table", json::string(&tag.to_string())),
                ("offset", offset.to_string()),
                ("reasons", reasons_json(kinds)),
            ]));
        }
        for (&(tag, offset), kinds) in &entry.summary.unchecked {
            unchecked.push(json::object([
                ("font", face.to_string()),
                ("table", json::string(&tag.to_string())),
                ("offset", offset.to_string()),
                ("reasons", reasons_json(kinds)),
            ]));
        }
        for tag in &entry.summary.limits {
            limits.push(json::object([
                ("font", face.to_string()),
                ("table", json::string(&tag.to_string())),
            ]));
        }
    }
    json::object([
        ("path", json::string(path)),
        ("font", "null".to_string()),
        ("kind", json::string("layout_damage_total")),
        ("damage_count", total.damage_count.to_string()),
        ("complete", total.complete.to_string()),
        ("faces", total.face_count.to_string()),
        ("locations", format!("[{}]", locations.join(","))),
        ("unchecked", format!("[{}]", unchecked.join(","))),
        ("work_limit_faces", format!("[{}]", limits.join(","))),
    ])
}

fn severity(s: Severity) -> &'static str {
    match s {
        Severity::Error => "error",
        Severity::Warning => "warning",
    }
}

fn text_line(path: &str, font: Option<u32>, d: &Diagnostic) -> String {
    let font = font.map(|i| format!("#{i}")).unwrap_or_default();
    format!(
        "{path}{font}: {}+{:#x}: {}: {}",
        d.table,
        d.offset,
        severity(d.severity),
        d.kind
    )
}

fn json_line(path: &str, font: Option<u32>, d: &Diagnostic) -> String {
    let mut details = Vec::new();
    d.kind.details(&mut |k, v| {
        let v = match v {
            DetailValue::Uint(n) => n.to_string(),
            DetailValue::Int(n) => n.to_string(),
            DetailValue::Tag(t) => json::string(&t.to_string()),
        };
        details.push((k, v));
    });
    json::object([
        ("path", json::string(path)),
        (
            "font",
            font.map_or_else(|| "null".to_string(), |i| i.to_string()),
        ),
        ("table", json::string(&d.table.to_string())),
        ("offset", d.offset.to_string()),
        ("severity", json::string(severity(d.severity))),
        ("kind", json::string(d.kind.id())),
        ("message", json::string(&d.kind.to_string())),
        ("details", json::object(details)),
    ])
}

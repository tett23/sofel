//! Inspect the names, license records and OpenType features of a font file.

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::Path;

use sofel_font::inspect::{
    Admission, FaceError, FaceInfo, FeatureRef, FontInspection, FsType, Language, LayoutInfo,
    NameEntry, NameTable, NameText, TableStatus,
};
use sofel_read::{Severity, Tag, layout::damage::DamageEvent};

mod machine;

use machine::face_json;

/// Usage shown by the unified command.
pub const HELP: &str = "\
usage: sofel info [--json] [--face-index N] FONT_FILE

Inspect face names, license records, embedding flags and OpenType features.
  --json           Write a JSON object instead of text.
  --face-index N   Inspect only the zero-based face N (default: all faces).
  -h, --help       Show this help.
";

struct Options<'a> {
    path: &'a Path,
    json: bool,
    index: Option<u32>,
}

fn options(args: &[OsString]) -> Result<Options<'_>, &'static str> {
    let mut path = None;
    let mut json = false;
    let mut index = None;
    let mut flags = true;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--") if flags => flags = false,
            Some("--json") if flags => json = true,
            Some("--face-index") if flags && index.is_none() => {
                index = Some(
                    args.next()
                        .and_then(|n| n.to_str())
                        .and_then(|n| n.parse::<u32>().ok())
                        .ok_or("--face-index requires a nonnegative integer")?,
                );
            }
            _ if flags && arg.as_encoded_bytes().starts_with(b"-") => {
                return Err("unexpected option");
            }
            _ if path.is_none() => path = Some(Path::new(arg)),
            _ => return Err("expected exactly one font file"),
        }
    }
    Ok(Options {
        path: path.ok_or("expected a font file")?,
        json,
        index,
    })
}

/// Runs the `sofel info` command and returns its exit code.
pub fn run(args: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let result = (|| {
        let options = options(args).map_err(|error| (2, error.to_owned()))?;
        let data = std::fs::read(options.path)
            .map_err(|error| (2, format!("{:?}: {error}", options.path)))?;
        let data = crate::font_input::unpack(data)
            .map_err(|diagnostic| (2, format!("{:?}: {}", options.path, diagnostic.kind)))?;
        let font = FontInspection::new(&data)
            .map_err(|error| (2, format!("{:?}: {error}", options.path)))?;
        let range = match options.index {
            Some(index) if index >= font.face_count() => {
                return Err((2, format!("face index {index} is out of range")));
            }
            Some(index) => index..index.saturating_add(1),
            None => 0..font.face_count(),
        };
        write_faces(out, &font, range, options.json)
            .and_then(|()| out.flush())
            .map_err(|error| (1, format!("cannot write report: {error}")))
    })();
    match result {
        Ok(()) => 0,
        Err((code, error)) => {
            let _ = writeln!(err, "sofel info: {error}");
            code
        }
    }
}

fn write_faces(
    out: &mut dyn Write,
    font: &FontInspection<'_>,
    indices: core::ops::Range<u32>,
    json: bool,
) -> io::Result<()> {
    if json {
        write!(out, "{{\"faces\":[")?;
    }
    for (position, index) in indices.enumerate() {
        if json && position != 0 {
            write!(out, ",")?;
        }
        match (font.inspect_face(index), json) {
            (Ok(face), true) => write!(out, "{}", face_json(&face))?,
            (Ok(face), false) => write_face(out, &face)?,
            (Err(error), true) => write!(out, "{}", machine::face_error_json(index, error))?,
            (Err(error), false) => writeln!(out, "Face {index}: {error}")?,
        }
    }
    if json {
        writeln!(out, "]}}")?;
    }
    Ok(())
}

fn write_face(out: &mut dyn Write, face: &FaceInfo) -> io::Result<()> {
    let license = &face.license;
    writeln!(out, "Face {}", face.face_index)?;
    writeln!(
        out,
        "  name table: {}",
        name_table_status(license.name_table)
    )?;
    for (label, entries) in [
        ("Full name", &face.full_name),
        ("Version", &face.version),
        ("Copyright", &license.copyright),
        ("License description", &license.description),
        ("License URL", &license.url),
    ] {
        write_names(out, label, entries, license.name_table)?;
    }
    match license.fs_type {
        FsType::Value(value) => writeln!(out, "  OS/2.fsType: {value:#06x}")?,
        other => writeln!(out, "  OS/2.fsType: {}", fs_type_status(other))?,
    }
    write_layout(out, "GSUB", &face.gsub)?;
    write_layout(out, "GPOS", &face.gpos)
}

fn write_names(
    out: &mut dyn Write,
    label: &str,
    entries: &[NameEntry],
    table: NameTable,
) -> io::Result<()> {
    if entries.is_empty() {
        let state = if table == NameTable::Unreadable {
            "unknown"
        } else {
            "missing"
        };
        return writeln!(out, "  {label}: {state}");
    }
    for entry in entries {
        write!(
            out,
            "  {label} [record {}, platform {}, encoding {}, language {:#06x}",
            entry.record_index, entry.platform_id, entry.encoding_id, entry.language_id
        )?;
        if let Some(tag) = &entry.language_tag {
            write!(out, ", language tag {}", quoted_text(tag))?;
        }
        writeln!(out, "]: {}", quoted_text(&entry.text))?;
    }
    Ok(())
}

fn quoted_text(result: &NameText) -> String {
    match result {
        NameText::Decoded(text) => format!("\"{}\"", text.escape_debug()),
        other => text_status(other).to_owned(),
    }
}

fn write_layout(out: &mut dyn Write, label: &str, layout: &LayoutInfo) -> io::Result<()> {
    write!(out, "  {label}: {}", table_status(layout.table_status))?;
    if let Some(admission) = layout.admission {
        write!(out, ", shaping {}", admission_status(admission))?;
    }
    if !layout.enumeration_complete {
        write!(out, ", feature enumeration incomplete")?;
    }
    writeln!(out)?;
    if layout.table_status != TableStatus::Present {
        return Ok(());
    }
    write!(out, "    Recorded features:")?;
    for feature in &layout.features {
        write!(
            out,
            " {}='{}'",
            feature.index,
            tag_string(feature.tag).escape_debug()
        )?;
    }
    if layout.features.is_empty() {
        write!(out, " none")?;
    }
    writeln!(out)?;
    for script in &layout.scripts {
        writeln!(
            out,
            "    Script '{}':",
            tag_string(script.tag).escape_debug()
        )?;
        for language in &script.languages {
            match language.language {
                Language::Default => write!(out, "      default")?,
                Language::Tagged(tag) => write!(out, "      '{}'", tag_string(tag).escape_debug())?,
            }
            write!(out, ": required")?;
            if let Some(feature) = language.required {
                write_feature_ref(out, feature)?;
            } else {
                write!(out, " none")?;
            }
            write!(out, "; optional")?;
            for feature in &language.optional {
                write_feature_ref(out, *feature)?;
            }
            if language.optional.is_empty() {
                write!(out, " none")?;
            }
            writeln!(out)?;
        }
    }
    for event in &layout.damage {
        match event {
            DamageEvent::Diagnostic(diagnostic) => writeln!(
                out,
                "    {:#x}: {} {}: {}",
                diagnostic.offset,
                severity(diagnostic.severity),
                diagnostic.kind.id(),
                diagnostic.kind.to_string().escape_debug(),
            )?,
            DamageEvent::Unchecked { source, reason, .. } => writeln!(
                out,
                "    {source:#x}: unchecked {}: {}",
                reason.id(),
                reason.to_string().escape_debug(),
            )?,
            DamageEvent::WorkLimit { .. } => writeln!(out, "    work_limit: table walk stopped")?,
        }
    }
    Ok(())
}

fn write_feature_ref(out: &mut dyn Write, reference: FeatureRef) -> io::Result<()> {
    match reference.tag {
        Some(tag) => write!(
            out,
            " {}='{}'",
            reference.index,
            tag_string(tag).escape_debug()
        ),
        None => write!(out, " {} (unresolved)", reference.index),
    }
}

fn face_error_status(error: FaceError) -> &'static str {
    match error {
        FaceError::IndexOutOfRange => "index_out_of_range",
        FaceError::Unreadable(_) => "unreadable_face",
    }
}

fn name_table_status(status: NameTable) -> &'static str {
    match status {
        NameTable::Missing => "missing",
        NameTable::Unreadable => "unreadable",
        NameTable::Readable => "readable",
    }
}

fn text_status(text: &NameText) -> &'static str {
    match text {
        NameText::Decoded(_) => "decoded",
        NameText::UnsupportedEncoding => "unsupported_encoding",
        NameText::InvalidString => "invalid_string",
        NameText::UnreadableString => "unreadable_string",
    }
}

fn fs_type_status(fs_type: FsType) -> &'static str {
    match fs_type {
        FsType::Missing => "missing",
        FsType::Unreadable => "unreadable",
        FsType::Value(_) => "value",
    }
}

fn table_status(status: TableStatus) -> &'static str {
    match status {
        TableStatus::Missing => "missing",
        TableStatus::Unreadable => "unreadable",
        TableStatus::Present => "present",
    }
}

fn admission_status(status: Admission) -> &'static str {
    match status {
        Admission::Accepted => "accepted",
        Admission::Discarded => "discarded",
    }
}

fn tag_string(tag: Tag) -> String {
    tag.0.into_iter().map(char::from).collect()
}

fn severity(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
    }
}

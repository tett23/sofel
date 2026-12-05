use sofel_read::{DetailValue, Diagnostic};

use super::{
    DamageEvent, FaceError, FaceInfo, FeatureRef, FsType, Language, LayoutInfo, NameEntry,
    NameText, Tag, admission_status, face_error_status, fs_type_status, name_table_status,
    severity, table_status, tag_string, text_status,
};
use crate::json::{object, string};

pub(super) fn face_json(face: &FaceInfo) -> String {
    let license = &face.license;
    object([
        ("face_index", face.face_index.to_string()),
        ("full_name", array(face.full_name.iter().map(name))),
        ("version", array(face.version.iter().map(name))),
        (
            "license",
            object([
                ("name_table", string(name_table_status(license.name_table))),
                ("copyright", array(license.copyright.iter().map(name))),
                ("description", array(license.description.iter().map(name))),
                ("url", array(license.url.iter().map(name))),
                (
                    "fs_type",
                    match license.fs_type {
                        FsType::Value(value) => {
                            object([("status", string("value")), ("value", value.to_string())])
                        }
                        other => object([("status", string(fs_type_status(other)))]),
                    },
                ),
            ]),
        ),
        ("gsub", layout(&face.gsub)),
        ("gpos", layout(&face.gpos)),
    ])
}

pub(super) fn face_error_json(index: u32, error: FaceError) -> String {
    object([
        ("face_index", index.to_string()),
        ("error", string(face_error_status(error))),
        ("message", string(&error.to_string())),
    ])
}

fn array(elements: impl Iterator<Item = String>) -> String {
    let mut array = String::from("[");
    for (index, item) in elements.enumerate() {
        if index != 0 {
            array.push(',');
        }
        array.push_str(&item);
    }
    array.push(']');
    array
}

fn nullable<T>(value: Option<T>, encode: impl FnOnce(T) -> String) -> String {
    value.map_or_else(|| String::from("null"), encode)
}

fn text(record: &NameText) -> String {
    let status = ("status", string(text_status(record)));
    match record {
        NameText::Decoded(value) => object([status, ("value", string(value))]),
        _ => object([status]),
    }
}

fn name(record: &NameEntry) -> String {
    object([
        ("record_index", record.record_index.to_string()),
        ("platform_id", record.platform_id.to_string()),
        ("encoding_id", record.encoding_id.to_string()),
        ("language_id", record.language_id.to_string()),
        ("text", text(&record.text)),
        ("language_tag", nullable(record.language_tag.as_ref(), text)),
    ])
}

fn tag(tag: Tag) -> String {
    string(&tag_string(tag))
}

fn feature_ref(reference: FeatureRef) -> String {
    object([
        ("index", reference.index.to_string()),
        ("tag", nullable(reference.tag, tag)),
    ])
}

fn layout(layout: &LayoutInfo) -> String {
    let features = array(layout.features.iter().map(|feature| {
        object([
            ("index", feature.index.to_string()),
            ("tag", tag(feature.tag)),
        ])
    }));
    let scripts = array(layout.scripts.iter().map(|script| {
        object([
            ("tag", tag(script.tag)),
            (
                "languages",
                array(script.languages.iter().map(|lang| {
                    object([
                        (
                            "language",
                            match lang.language {
                                Language::Default => "null".into(),
                                Language::Tagged(t) => tag(t),
                            },
                        ),
                        ("required", nullable(lang.required, feature_ref)),
                        (
                            "optional",
                            array(lang.optional.iter().copied().map(feature_ref)),
                        ),
                    ])
                })),
            ),
        ])
    }));
    object([
        ("table_status", string(table_status(layout.table_status))),
        (
            "admission",
            nullable(layout.admission, |admission| {
                string(admission_status(admission))
            }),
        ),
        ("features", features),
        ("scripts", scripts),
        ("damage", array(layout.damage.iter().map(damage))),
        (
            "enumeration_complete",
            layout.enumeration_complete.to_string(),
        ),
    ])
}

fn damage(event: &DamageEvent) -> String {
    match *event {
        DamageEvent::Diagnostic(d) => diagnostic(d, "diagnostic"),
        DamageEvent::Unchecked {
            table,
            source,
            reason,
        } => diagnostic(
            Diagnostic {
                table,
                offset: source,
                severity: reason.severity(),
                kind: reason,
            },
            "unchecked",
        ),
        DamageEvent::WorkLimit { table } => {
            object([("type", string("work_limit")), ("table", tag(table))])
        }
    }
}

fn diagnostic(diagnostic: Diagnostic, event_type: &str) -> String {
    let mut details = Vec::new();
    diagnostic.kind.details(&mut |key, value| {
        details.push((
            key,
            match value {
                DetailValue::Uint(value) => value.to_string(),
                DetailValue::Int(value) => value.to_string(),
                DetailValue::Tag(value) => tag(value),
            },
        ));
    });
    object([
        ("type", string(event_type)),
        ("table", tag(diagnostic.table)),
        ("offset", diagnostic.offset.to_string()),
        ("severity", string(severity(diagnostic.severity))),
        ("kind", string(diagnostic.kind.id())),
        ("message", string(&diagnostic.kind.to_string())),
        ("details", object(details)),
    ])
}

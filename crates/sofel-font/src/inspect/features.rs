use alloc::vec::Vec;
use sofel_read::{
    Tag,
    layout::{LangSys, LayoutTable, damage::DamageEvent, inspection_work_limit, sanitize},
    sfnt::Sfnt,
    validate,
};

use super::{TableBytes, TableStatus, table_bytes};

/// Whether the shaper admits the table at load time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Admission {
    /// The table passed the shaping-time load checks.
    Accepted,
    /// The shaper discards the table because a load-time check failed.
    Discarded,
}

/// Inspection of one GSUB or GPOS table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutInfo {
    /// Whether the table bytes could be located in the directory.
    pub table_status: TableStatus,
    /// The load-time decision, or None if the table bytes are unavailable.
    pub admission: Option<Admission>,
    /// FeatureList records in on-disk order, including duplicate tags.
    pub features: Vec<Feature>,
    /// ScriptList records in on-disk order.
    pub scripts: Vec<ScriptInfo>,
    /// Structural diagnostics and skipped ranges, independent of admission.
    pub damage: Vec<DamageEvent>,
    /// Whether the available FeatureList and ScriptList could be enumerated
    /// in full. Structural damage in a lookup may still be present.
    pub enumeration_complete: bool,
}

impl LayoutInfo {
    /// Features from a table admitted for shaping. Admission is table-wide
    /// and does not guarantee that a lookup can apply to a given input.
    pub fn accepted_features(&self) -> &[Feature] {
        if self.admission == Some(Admission::Accepted) {
            &self.features
        } else {
            &[]
        }
    }
}

/// One FeatureList record. Indices are local to one table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Feature {
    /// Zero-based FeatureList index.
    pub index: usize,
    /// Original four-byte tag.
    pub tag: Tag,
}

/// Reference from a LangSys table into the associated FeatureList.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FeatureRef {
    /// Original index, including when out of range.
    pub index: u16,
    /// The referenced tag if the index was resolvable.
    pub tag: Option<Tag>,
}

/// A script and its language systems.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptInfo {
    /// Original four-byte script tag.
    pub tag: Tag,
    /// The default language system first, then tagged systems in record order.
    pub languages: Vec<LanguageInfo>,
}

/// Identity of a language system within a script.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    /// The script's separate default LangSys record.
    Default,
    /// An explicitly tagged LangSys record.
    Tagged(Tag),
}

/// Feature references of one language system.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageInfo {
    /// The identity of the language system.
    pub language: Language,
    /// The required feature if the field is not the no-feature sentinel.
    pub required: Option<FeatureRef>,
    /// Ordinary feature references in the order stored in LangSys.
    pub optional: Vec<FeatureRef>,
}

pub(super) fn inspect(sfnt: &Sfnt<'_>, tag: Tag) -> LayoutInfo {
    let table = table_bytes(sfnt, tag);
    let mut report = LayoutInfo {
        table_status: match table {
            TableBytes::Missing => TableStatus::Missing,
            TableBytes::Unreadable => TableStatus::Unreadable,
            TableBytes::Present(_) => TableStatus::Present,
        },
        admission: None,
        features: Vec::new(),
        scripts: Vec::new(),
        damage: Vec::new(),
        enumeration_complete: !matches!(table, TableBytes::Unreadable),
    };
    let TableBytes::Present(data) = table else {
        return report;
    };
    report.admission = match sanitize::assess(tag, Some(data)) {
        sanitize::Admission::Accepted => Some(Admission::Accepted),
        sanitize::Admission::Discarded => Some(Admission::Discarded),
        sanitize::Admission::Absent => None,
    };
    validate::sfnt_layout_damage(sfnt, tag, &mut |event| report.damage.push(event));
    if let Ok(layout) = LayoutTable::new(data) {
        let mut limit = inspection_work_limit(data.len());
        if enumerate(layout, &mut report, &mut limit).is_none() {
            report.enumeration_complete = false;
            let event = DamageEvent::WorkLimit { table: tag };
            if !report.damage.contains(&event) {
                report.damage.push(event);
            }
        }
    } else {
        report.enumeration_complete = false;
    }
    report
}

fn spend(limit: &mut usize, amount: usize) -> Option<()> {
    *limit = limit.checked_sub(amount.max(1))?;
    Some(())
}

// A single limit covers all followed references, including shared Script and
// LangSys tables. Earlier records stay in the report if the limit is reached.
fn enumerate(layout: LayoutTable<'_>, report: &mut LayoutInfo, limit: &mut usize) -> Option<()> {
    match layout.feature_list_prefix() {
        Ok(Some((features, complete))) => {
            report.enumeration_complete &= complete;
            spend(limit, features.len())?;
            report.features.extend(
                (0..features.len())
                    .filter_map(|index| features.tag(index).map(|tag| Feature { index, tag })),
            );
        }
        Ok(None) => (),
        Err(_) => report.enumeration_complete = false,
    }

    let scripts = match layout.script_list_prefix() {
        Ok(Some((scripts, complete))) => {
            report.enumeration_complete &= complete;
            scripts
        }
        Ok(None) => return Some(()),
        Err(_) => {
            report.enumeration_complete = false;
            return Some(());
        }
    };
    for i in 0..scripts.len() {
        spend(limit, 1)?;
        let Some(tag) = scripts.tag(i) else {
            continue;
        };
        report.scripts.push(ScriptInfo {
            tag,
            languages: Vec::new(),
        });
        let current = report.scripts.last_mut()?;
        let script = match scripts.script(i) {
            Ok(Some(script)) => script,
            Ok(None) => continue,
            Err(_) => {
                report.enumeration_complete = false;
                continue;
            }
        };
        if script.default_lang_sys_offset() != 0 {
            spend(limit, 1)?;
            match script.default_lang_sys() {
                Ok(Some(lang)) => current.languages.push(read_language(
                    Language::Default,
                    lang,
                    &report.features,
                    limit,
                )?),
                Ok(None) => (),
                Err(_) => report.enumeration_complete = false,
            }
        }
        for j in 0..script.num_lang_sys() {
            spend(limit, 1)?;
            if let Some(tag) = script.lang_sys_tag(j) {
                match script.lang_sys(j) {
                    Ok(Some(lang)) => current.languages.push(read_language(
                        Language::Tagged(tag),
                        lang,
                        &report.features,
                        limit,
                    )?),
                    Ok(None) => (),
                    Err(_) => report.enumeration_complete = false,
                }
            }
        }
    }
    Some(())
}

fn read_language(
    language: Language,
    entry: LangSys<'_>,
    features: &[Feature],
    limit: &mut usize,
) -> Option<LanguageInfo> {
    spend(limit, entry.num_features())?;
    let resolve = |index| FeatureRef {
        index,
        tag: features.get(usize::from(index)).map(|f| f.tag),
    };
    let required = entry.required_feature_index();
    Some(LanguageInfo {
        language,
        required: (required != u16::MAX).then(|| resolve(required)),
        optional: (0..entry.num_features())
            .filter_map(|i| entry.feature_index(i).map(resolve))
            .collect(),
    })
}

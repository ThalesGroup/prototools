// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! `--assume-feature` (spec 0523): source-only features a descriptor lacks,
//! assumed as the caller declares.
//!
//! A compiler strips the features of `retention = RETENTION_SOURCE` from the
//! descriptors it embeds; a file that set them to compile renders to a file
//! the same compiler refuses. The caller states, per feature and edition, the
//! value to assume; the renderer writes it, marked, and infers nothing.

use std::collections::BTreeMap;

use prototext_upb::descriptor_access::{DescriptorProto, FileDescriptorProto};

use crate::phase2::EditionNames;

/// descriptor.proto's `FieldOptions.OptionRetention.RETENTION_SOURCE`.
const RETENTION_SOURCE: i32 = 2;

/// A field of the variant's `FeatureSet`, as S2 and S3 read it.
#[derive(Debug, Clone)]
pub struct Feature {
    pub name: String,
    pub number: u32,
    pub source_only: bool,
    /// Its enum's values, by name.
    pub values: BTreeMap<String, i32>,
    /// `feature_support`'s editions, when the variant gives them.
    pub introduced: Option<i32>,
    pub removed: Option<i32>,
}

impl Feature {
    /// Whether the feature exists in `edition` (S3): from its introduction
    /// to its removal; every edition when the variant gives neither.
    fn exists_in(&self, edition: i32) -> bool {
        self.introduced.is_none_or(|i| i <= edition) && self.removed.is_none_or(|r| edition < r)
    }
}

/// The fields of the variant's `FeatureSet`, extensions aside.
pub type Features = Vec<Feature>;

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// The `FeatureSet` fields of the variant's descriptor.proto.
pub fn features(descriptor: &FileDescriptorProto<'_>) -> Features {
    let Some(set) = descriptor
        .message_type()
        .into_iter()
        .find(|m| m.name() == b"FeatureSet")
    else {
        return Vec::new();
    };
    set.field()
        .into_iter()
        .map(|f| {
            let options = f.options();
            let support = options.as_ref().and_then(|o| o.feature_support());
            Feature {
                name: text(f.name()),
                number: f.number() as u32,
                source_only: options
                    .as_ref()
                    .is_some_and(|o| o.retention() == RETENTION_SOURCE),
                values: enum_values(&set, &text(f.type_name())),
                introduced: support
                    .as_ref()
                    .filter(|s| s.has_edition_introduced())
                    .map(|s| s.edition_introduced()),
                removed: support
                    .as_ref()
                    .filter(|s| s.has_edition_removed())
                    .map(|s| s.edition_removed()),
            }
        })
        .collect()
}

/// The values of the enum `type_name` names, nested in `FeatureSet`
/// (`.google.protobuf.FeatureSet.VisibilityFeature.DefaultSymbolVisibility`).
fn enum_values(set: &DescriptorProto<'_>, type_name: &str) -> BTreeMap<String, i32> {
    let Some((_, path)) = type_name.split_once(".FeatureSet.") else {
        return BTreeMap::new();
    };
    let mut parts: Vec<&str> = path.split('.').collect();
    let Some(last) = parts.pop() else {
        return BTreeMap::new();
    };
    let mut message = set.clone();
    for part in parts {
        match message
            .nested_type()
            .into_iter()
            .find(|m| m.name() == part.as_bytes())
        {
            Some(m) => message = m,
            None => return BTreeMap::new(),
        }
    }
    message
        .enum_type()
        .into_iter()
        .find(|e| e.name() == last.as_bytes())
        .map(|e| {
            e.value()
                .into_iter()
                .map(|v| (text(v.name()), v.number()))
                .collect()
        })
        .unwrap_or_default()
}

/// One declaration, checked (S2).
#[derive(Debug, Clone)]
pub struct Assumption {
    pub feature: Feature,
    /// `None`: every edition where the feature exists.
    pub edition: Option<i32>,
    pub value: String,
    /// Made by `--target portable` (S7): reported as W30, not W38.
    pub by_target: bool,
}

/// The run's declarations, checked against the variant.
#[derive(Debug, Clone, Default)]
pub struct Assumptions(pub Vec<Assumption>);

/// `[EDITION:]FEATURE=VALUE`, its parts (S1).
fn split(declaration: &str) -> Option<(Option<&str>, &str, &str)> {
    let (head, value) = declaration.split_once('=')?;
    let (edition, feature) = match head.split_once(':') {
        Some((e, f)) => (Some(e), f),
        None => (None, head),
    };
    (!feature.is_empty() && !value.is_empty()).then_some((edition, feature, value))
}

/// The form of each declaration, before any input is read.
pub fn check_form(declarations: &[String]) -> Result<(), String> {
    match declarations.iter().find(|d| split(d).is_none()) {
        Some(d) => Err(format!(
            "Invalid value for '--assume-feature': '{d}' is not [EDITION:]FEATURE=VALUE"
        )),
        None => Ok(()),
    }
}

/// The declarations checked against the variant's `FeatureSet` and
/// `Edition` (S2); `portable`'s own declaration added unless the caller
/// declares that feature (S7).
pub fn check(
    declarations: &[String],
    features: &Features,
    editions: &EditionNames,
    portable: bool,
) -> Result<Assumptions, String> {
    let bad = |d: &str, why: String| format!("Invalid value for '--assume-feature': '{d}': {why}");
    let mut out: Vec<Assumption> = Vec::new();
    for d in declarations {
        let (edition, name, value) =
            split(d).ok_or_else(|| bad(d, "not [EDITION:]FEATURE=VALUE".into()))?;
        let feature = features.iter().find(|f| f.name == name).ok_or_else(|| {
            bad(
                d,
                format!("no feature '{name}' in the descriptor's FeatureSet"),
            )
        })?;
        if !feature.source_only {
            return Err(bad(d, format!("'{name}' is not a source-only feature")));
        }
        if !feature.values.contains_key(value) {
            return Err(bad(d, format!("'{value}' is not a value of '{name}'")));
        }
        let edition = match edition {
            None => None,
            Some(e) => Some(
                editions
                    .iter()
                    .find(|(_, n)| n.as_str() == format!("EDITION_{e}"))
                    .map(|(&number, _)| number)
                    .ok_or_else(|| bad(d, format!("no edition '{e}' in the descriptor")))?,
            ),
        };
        if out
            .iter()
            .any(|a| a.feature.name == name && a.edition == edition)
        {
            return Err(bad(d, format!("'{name}' declared twice for one edition")));
        }
        out.push(Assumption {
            feature: feature.clone(),
            edition,
            value: value.to_string(),
            by_target: false,
        });
    }
    // S7: --target portable's naming rule, the caller's own declaration for
    // the feature replacing it.
    const NAMING: &str = "enforce_naming_style";
    if portable && !out.iter().any(|a| a.feature.name == NAMING) {
        if let Some(feature) = features.iter().find(|f| f.name == NAMING && f.source_only) {
            out.push(Assumption {
                feature: feature.clone(),
                edition: None,
                value: "STYLE_LEGACY".into(),
                by_target: true,
            });
        }
    }
    Ok(Assumptions(out))
}

impl Assumptions {
    /// What a file of `edition` assumes, by feature, in field-number order:
    /// the declaration for its edition, else the one for every edition;
    /// none for a feature that does not exist in it (S3).
    pub fn for_edition(&self, edition: i32) -> Vec<&Assumption> {
        let mut by_feature: BTreeMap<u32, &Assumption> = BTreeMap::new();
        for a in &self.0 {
            if !a.feature.exists_in(edition) {
                continue;
            }
            match a.edition {
                Some(e) if e == edition => {
                    by_feature.insert(a.feature.number, a);
                }
                None => {
                    by_feature.entry(a.feature.number).or_insert(a);
                }
                Some(_) => {}
            }
        }
        by_feature.into_values().collect()
    }

    /// The value assumed for `feature` in a file of `edition`, as its
    /// number.
    pub fn value(&self, feature: &str, edition: i32) -> Option<i32> {
        self.for_edition(edition)
            .into_iter()
            .find(|a| a.feature.name == feature)
            .and_then(|a| a.feature.values.get(&a.value).copied())
    }
}

//! The result of one path B import and its PS3.3 conversion outcomes.

use std::fmt::Write;

use c600_session::persist::codec::{canonical, nat_text, Json};

use crate::convert::Outcome;
use crate::package::Options;
use crate::source::SourceFile;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportResult {
    Published,
    Refused,
    NotPublished,
    Unknown,
}

impl ImportResult {
    fn wire(self) -> &'static str {
        match self {
            Self::Published => "published",
            Self::Refused => "refused",
            Self::NotPublished => "not_published",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Arguments,
    Assets,
    Watch,
    Source,
    Conversion,
    Package,
    Lock,
    Publication,
}

impl Stage {
    fn wire(self) -> &'static str {
        match self {
            Self::Arguments => "arguments",
            Self::Assets => "assets",
            Self::Watch => "watch",
            Self::Source => "source",
            Self::Conversion => "conversion",
            Self::Package => "package",
            Self::Lock => "lock",
            Self::Publication => "publication",
        }
    }
}

pub struct PackageInfo {
    pub sha256: String,
    pub size: usize,
}

pub struct Report {
    pub result: ImportResult,
    pub stage: Stage,
    pub code: Option<&'static str>,
    pub reason: Option<String>,
    pub options: Options,
    pub source_files: Vec<SourceFile>,
    pub package: Option<PackageInfo>,
    pub generation_id: Option<String>,
    pub outcomes: Vec<Outcome>,
}

impl Report {
    pub fn new(options: Options) -> Self {
        Self {
            result: ImportResult::Refused,
            stage: Stage::Arguments,
            code: None,
            reason: None,
            options,
            source_files: Vec::new(),
            package: None,
            generation_id: None,
            outcomes: Vec::new(),
        }
    }

    pub fn to_json(&self) -> Vec<u8> {
        let source_files = self.source_files.iter().filter_map(|file| {
            let name = file.name.to_str()?;
            Some(Json::object([
                ("name", Json::text(name)),
                ("sha256", Json::text(&file.sha256)),
                ("size", nat_text(u128::from(file.size))),
            ]))
        });
        let outcomes = self.outcomes.iter().map(|outcome| {
            Json::object([
                ("item", Json::text(&outcome.item)),
                ("status", Json::text(outcome.status)),
                ("reason", Json::text(outcome.reason)),
            ])
        });
        canonical(&Json::object([
            ("result", Json::text(self.result.wire())),
            ("stage", Json::text(self.stage.wire())),
            ("code", self.code.map_or(Json::Null, Json::text)),
            ("reason", self.reason.as_deref().map_or(Json::Null, Json::text)),
            (
                "options",
                Json::object([
                    ("include_logs", Json::Bool(self.options.include_logs)),
                    ("raw_copy", Json::Bool(self.options.raw_copy)),
                ]),
            ),
            ("source_files", Json::List(source_files.collect())),
            (
                "package",
                self.package.as_ref().map_or(Json::Null, |package| {
                    Json::object([("sha256", Json::text(&package.sha256)), ("size", nat_text(package.size as u128))])
                }),
            ),
            ("generation_id", self.generation_id.as_deref().map_or(Json::Null, Json::text)),
            ("outcomes", Json::List(outcomes.collect())),
        ]))
    }

    pub fn summary(&self) -> String {
        let mut summary = match self.result {
            ImportResult::Published => "Import published.\n".to_owned(),
            ImportResult::Refused => format!("Import refused at the {} stage.\n", self.stage.wire()),
            ImportResult::NotPublished => "Import did not publish.\n".to_owned(),
            ImportResult::Unknown => "The publication outcome is unknown.\n".to_owned(),
        };
        if let Some(id) = self
            .generation_id
            .as_ref()
            .filter(|_| matches!(self.result, ImportResult::Published | ImportResult::Unknown))
        {
            let _ = writeln!(summary, "Generation {id}.");
        }
        if let Some(reason) = &self.reason {
            if let Some(code) = self.code {
                let _ = write!(summary, "{code} ");
            }
            let _ = writeln!(summary, "{reason}");
        }
        if self.stage < Stage::Conversion {
            summary.push_str("Conversion did not run.\n");
        } else if self.outcomes.is_empty() {
            summary.push_str("Conversion stopped before producing outcomes.\n");
        }
        for outcome in &self.outcomes {
            let _ = writeln!(summary, "{} ({}). {}", outcome.item.escape_debug(), outcome.status, outcome.reason);
        }
        summary
    }
}

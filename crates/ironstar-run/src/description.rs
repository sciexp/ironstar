use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Day {
    pub year: u32,
    pub month: u32,
    pub day: u32,
}

impl Day {
    #[must_use]
    pub fn exists(self) -> bool {
        let leap = self.year.is_multiple_of(4)
            && (!self.year.is_multiple_of(100) || self.year.is_multiple_of(400));
        let days = match self.month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => 0,
        };
        self.year >= 1 && (1..=days).contains(&self.day)
    }
}

/// That no terms are stated is an answer. Nothing written is none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum License {
    Stated(String),
    NoneStated,
}

/// One downloaded file. An empty text means that nobody has filled it in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceFile {
    /// Where exactly it comes from, so that it can be fetched again.
    pub origin: String,
    /// SHA-256, as 64 hexadecimal digits.
    pub checksum: String,
    pub license: Option<License>,
    pub downloaded: Option<Day>,
}

/// One release of an ontology, by the checksum of its file. The same code can be there in
/// one release and withdrawn in the next.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    pub ontology: String,
    pub name: String,
    pub checksum: String,
}

/// Counts and estimates have the same unit and are different things. A code is looked up in
/// the release that stands here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    WholeNumber,
    Decimal,
    Text,
    Count,
    Estimate,
    Code(Release),
}

/// That a column has no unit is an answer, too.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InUnit {
    Unit(String),
    None,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Column {
    pub name: String,
    pub kind: Kind,
    pub unit: Option<InUnit>,
    pub meaning: String,
}

/// The columns of a table, and those that together make a row unique. A table with other
/// columns has another version of the layout.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layout {
    pub version: u32,
    pub columns: Vec<Column>,
    pub key: Vec<String>,
}

/// What is stored in the table itself and in the log.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Description {
    /// Who is asked when something is wrong with the data.
    pub owner: String,
    pub files: Vec<SourceFile>,
    pub layout: Layout,
}

/// A fact that is not known. Files count from 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lacking {
    Owner,
    AnyFile,
    Origin(usize),
    Checksum(usize),
    License(usize),
    Downloaded(usize),
    AnyColumn,
    Key,
    Unit(String),
    Meaning(String),
    /// Of the ontology that the codes of this column come from.
    Release(String),
}

impl fmt::Display for Lacking {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Owner => write!(f, "owner"),
            Self::AnyFile => write!(f, "the source files"),
            Self::Origin(i) => write!(f, "origin of file {i}"),
            Self::Checksum(i) => write!(f, "checksum of file {i}"),
            Self::License(i) => write!(f, "license of file {i}"),
            Self::Downloaded(i) => write!(f, "download day of file {i}"),
            Self::AnyColumn => write!(f, "the columns"),
            Self::Key => write!(f, "key"),
            Self::Unit(c) => write!(f, "unit of {c}"),
            Self::Meaning(c) => write!(f, "meaning of {c}"),
            Self::Release(c) => write!(f, "release of the codes in {c}"),
        }
    }
}

/// The four characters that count as blank.
pub(crate) fn is_blank(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\n')
}

#[must_use]
pub fn filled_in(text: &str) -> bool {
    text.chars().any(|c| !is_blank(c))
}

#[must_use]
pub fn is_checksum(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

fn unless(known: bool, what: impl FnOnce() -> Lacking) -> Option<Lacking> {
    (!known).then(what)
}

impl SourceFile {
    pub fn lacks(&self, i: usize) -> impl Iterator<Item = Lacking> {
        let license = match &self.license {
            Some(License::Stated(terms)) => filled_in(terms),
            Some(License::NoneStated) => true,
            None => false,
        };
        [
            unless(filled_in(&self.origin), || Lacking::Origin(i)),
            unless(is_checksum(&self.checksum), || Lacking::Checksum(i)),
            unless(license, || Lacking::License(i)),
            unless(self.downloaded.is_some_and(Day::exists), || {
                Lacking::Downloaded(i)
            }),
        ]
        .into_iter()
        .flatten()
    }
}

impl Column {
    pub fn lacks(&self) -> impl Iterator<Item = Lacking> {
        let unit = match &self.unit {
            Some(InUnit::Unit(name)) => filled_in(name),
            Some(InUnit::None) => true,
            None => false,
        };
        let release = match &self.kind {
            Kind::Code(r) => {
                filled_in(&r.ontology) && filled_in(&r.name) && is_checksum(&r.checksum)
            }
            _ => true,
        };
        [
            unless(unit, || Lacking::Unit(self.name.clone())),
            unless(filled_in(&self.meaning), || {
                Lacking::Meaning(self.name.clone())
            }),
            unless(release, || Lacking::Release(self.name.clone())),
        ]
        .into_iter()
        .flatten()
    }
}

impl Description {
    /// Everything that is not known, at once.
    #[must_use]
    pub fn lacks(&self) -> Vec<Lacking> {
        let Layout { columns, key, .. } = &self.layout;
        let key_known = !key.is_empty() && key.iter().all(|k| columns.iter().any(|c| c.name == *k));
        unless(filled_in(&self.owner), || Lacking::Owner)
            .into_iter()
            .chain(unless(!self.files.is_empty(), || Lacking::AnyFile))
            .chain(self.files.iter().enumerate().flat_map(|(i, f)| f.lacks(i)))
            .chain(unless(!columns.is_empty(), || Lacking::AnyColumn))
            .chain(unless(key_known, || Lacking::Key))
            .chain(columns.iter().flat_map(Column::lacks))
            .collect()
    }
}

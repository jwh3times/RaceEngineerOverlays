//! What the layout and the theme files share: TOML with a `version` field,
//! read before anything else, so a file from another reo is reported as that
//! rather than as whatever its fields would fail on.

/// Why a settings file couldn't be read as the version this reo reads.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    // Transparent, so a log of the whole chain shows the error once.
    #[error(transparent)]
    Syntax(#[from] toml::de::Error),
    #[error("it has no `version`")]
    NoVersion,
    #[error("version {found} is not one this reo reads (it reads version {reads})")]
    UnknownVersion { found: i64, reads: i64 },
}

/// `text` read as a `T`, when it parses and its `version` is `version`.
pub fn parse<T: serde::de::DeserializeOwned>(text: &str, version: i64) -> Result<T, Error> {
    let table: toml::Table = text.parse()?;
    match table.get("version") {
        Some(toml::Value::Integer(v)) if *v == version => Ok(table.try_into()?),
        Some(toml::Value::Integer(v)) => Err(Error::UnknownVersion {
            found: *v,
            reads: version,
        }),
        _ => Err(Error::NoVersion),
    }
}

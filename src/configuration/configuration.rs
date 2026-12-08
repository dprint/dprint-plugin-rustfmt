use std::collections::BTreeMap;

use serde::Serialize;

/// Resolved configuration.
///
/// Serializes to every rustfmt option the plugin supports, with the names and
/// values a `rustfmt.toml` file uses.
#[derive(Clone, Serialize)]
pub struct Configuration {
  #[serde(flatten)]
  pub(crate) options: BTreeMap<String, toml::Value>,
  #[serde(skip)]
  pub(crate) rustfmt_config: rustfmt_nightly::Config,
}

impl Configuration {
  /// Gets the value of each rustfmt option, keyed by its name in a `rustfmt.toml` file.
  pub fn options(&self) -> &BTreeMap<String, toml::Value> {
    &self.options
  }

  /// Gets the rustfmt configuration that's used for formatting.
  pub fn rustfmt_config(&self) -> &rustfmt_nightly::Config {
    &self.rustfmt_config
  }
}

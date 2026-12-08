use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::str::FromStr;
use std::sync::OnceLock;

use dprint_core::configuration::*;
use rustfmt_nightly::Config;
use rustfmt_nightly::Edition;
use rustfmt_nightly::EmitMode;
use rustfmt_nightly::StyleEdition;
use rustfmt_nightly::Verbosity;
use rustfmt_nightly::Version;

use super::Configuration;

/// The edition used when none is configured.
///
/// rustfmt's own default is 2015, which fails to parse common code like
/// `async fn`. `cargo fmt` passes the crate's edition instead, but the plugin
/// can't see `Cargo.toml`, so it uses the latest one.
pub const DEFAULT_EDITION: &str = "2024";

/// rustfmt options that only apply to its command line, or that dprint handles instead.
const UNSUPPORTED_OPTIONS: &[(&str, &str)] = &[
  ("color", "The plugin always reports errors without color."),
  ("emit_mode", "dprint decides what to do with the output."),
  ("file_lines", "Use dprint's range formatting instead."),
  ("hide_parse_errors", "The plugin always reports parse errors."),
  ("ignore", "Use dprint's \"excludes\" instead."),
  ("make_backup", "dprint writes the files."),
  ("print_misformatted_file_names", "dprint reports the files."),
  ("required_version", "The plugin decides the rustfmt version."),
  ("show_parse_errors", "The plugin always reports parse errors."),
  ("skip_children", "The plugin formats one file at a time."),
  ("unstable_features", "Unstable options are always available."),
  ("verbose", "dprint reports the files."),
];

/// Deprecated rustfmt options that still work, but aren't in the resolved configuration.
const DEPRECATED_OPTIONS: &[&str] = &["fn_args_layout", "merge_imports", "version"];

/// Resolves configuration from a collection of key value strings.
///
/// The keys are rustfmt's option names from a `rustfmt.toml` file. dprint's
/// `lineWidth`, `indentWidth`, `useTabs` and `newLineKind` are also accepted
/// and become `max_width`, `tab_spaces`, `hard_tabs` and `newline_style`.
///
/// # Example
///
/// ```
/// use dprint_core::configuration::ConfigKeyMap;
/// use dprint_core::configuration::resolve_global_config;
/// use dprint_plugin_rustfmt::configuration::resolve_config;
///
/// let mut config_map = ConfigKeyMap::new(); // get a collection of key value pairs from somewhere
/// let global_config_result = resolve_global_config(&mut config_map);
///
/// // check global_config_result.diagnostics here...
///
/// let config_map = ConfigKeyMap::new(); // get a collection of k/v pairs from somewhere
/// let config_result = resolve_config(
///     config_map,
///     &global_config_result.config
/// );
///
/// // check config_result.diagnostics here and use config_result.config
/// ```
pub fn resolve_config(
  config: ConfigKeyMap,
  global_config: &GlobalConfiguration,
) -> ResolveConfigurationResult<Configuration> {
  let mut diagnostics = Vec::new();
  let mut config = config;

  let mut rustfmt_config = create_base_config(&mut config, &mut diagnostics);

  if let Some(line_width) = global_config.line_width {
    rustfmt_config.override_value("max_width", &line_width.to_string());
  }
  if let Some(indent_width) = global_config.indent_width {
    rustfmt_config.override_value("tab_spaces", &indent_width.to_string());
  }
  if let Some(use_tabs) = global_config.use_tabs {
    rustfmt_config.override_value("hard_tabs", &use_tabs.to_string());
  }
  if let Some(new_line_kind) = global_config.new_line_kind {
    rustfmt_config.override_value("newline_style", to_newline_style(new_line_kind));
  }

  for (key, value) in config {
    if let Err(message) = set_option(&mut rustfmt_config, &key, &value) {
      diagnostics.push(ConfigurationDiagnostic {
        property_name: key,
        message,
      });
    }
  }

  // these are how the plugin uses rustfmt, so they aren't configurable
  rustfmt_config.set().emit_mode(EmitMode::Stdout);
  rustfmt_config.set().verbose(Verbosity::Quiet);
  rustfmt_config.set().show_parse_errors(true);

  ResolveConfigurationResult {
    config: Configuration {
      options: get_options(&rustfmt_config),
      rustfmt_config,
    },
    diagnostics,
  }
}

/// Creates the config with the defaults of the configured style edition, the
/// way rustfmt does for a `rustfmt.toml`. The style edition comes from
/// `style_edition`, then the deprecated `version`, then `edition`.
fn create_base_config(config: &mut ConfigKeyMap, diagnostics: &mut Vec<ConfigurationDiagnostic>) -> Config {
  let edition_text = take_string(config, "edition", diagnostics);
  let style_edition_text = take_string(config, "style_edition", diagnostics);
  let version_text = take_string(config, "version", diagnostics);

  let edition = parse_option::<Edition>("edition", edition_text.as_deref(), diagnostics)
    .unwrap_or_else(|| Edition::from_str(DEFAULT_EDITION).unwrap());
  let style_edition = parse_option::<StyleEdition>("style_edition", style_edition_text.as_deref(), diagnostics);
  let version = parse_option::<Version>("version", version_text.as_deref(), diagnostics);

  let mut rustfmt_config = Config::default_for_possible_style_edition(style_edition, Some(edition), version);
  rustfmt_config.set().edition(edition);
  if let Some(style_edition) = style_edition {
    rustfmt_config.set().style_edition(style_edition);
  }
  if let Some(version) = version {
    rustfmt_config.set().version(version);
  }
  rustfmt_config
}

fn take_string(config: &mut ConfigKeyMap, key: &str, diagnostics: &mut Vec<ConfigurationDiagnostic>) -> Option<String> {
  match config.shift_remove(key)? {
    ConfigKeyValue::String(value) => Some(value),
    // ex. `"edition": 2024`
    ConfigKeyValue::Number(value) => Some(value.to_string()),
    _ => {
      diagnostics.push(ConfigurationDiagnostic {
        property_name: key.to_string(),
        message: "Expected a string.".to_string(),
      });
      None
    }
  }
}

fn parse_option<T: FromStr>(
  key: &str,
  value: Option<&str>,
  diagnostics: &mut Vec<ConfigurationDiagnostic>,
) -> Option<T> {
  let value = value?;
  match value.parse::<T>() {
    Ok(value) => Some(value),
    Err(_) => {
      diagnostics.push(ConfigurationDiagnostic {
        property_name: key.to_string(),
        message: format!("Invalid value: {value}"),
      });
      None
    }
  }
}

fn set_option(rustfmt_config: &mut Config, key: &str, value: &ConfigKeyValue) -> Result<(), String> {
  let name = match key {
    "lineWidth" => "max_width",
    "indentWidth" => "tab_spaces",
    "useTabs" => "hard_tabs",
    "newLineKind" => {
      let new_line_kind = value
        .as_string()
        .and_then(|value| NewLineKind::from_str(value).ok())
        .ok_or_else(|| "Expected \"auto\", \"lf\" or \"crlf\".".to_string())?;
      rustfmt_config.override_value("newline_style", to_newline_style(new_line_kind));
      return Ok(());
    }
    _ => key,
  };
  if let Some((_, reason)) = UNSUPPORTED_OPTIONS.iter().find(|(option, _)| *option == name) {
    return Err(format!("Not supported by the dprint plugin. {reason}"));
  }
  if !is_known_option(name) {
    return Err("Unknown property in configuration".to_string());
  }
  let value = to_rustfmt_value(value).ok_or_else(|| "Expected a string, number, boolean or array.".to_string())?;
  if !Config::is_valid_key_val(name, &value) {
    return Err(format!("Invalid value: {value}"));
  }
  rustfmt_config.override_value(name, &value);
  Ok(())
}

fn is_known_option(name: &str) -> bool {
  static OPTION_NAMES: OnceLock<BTreeSet<String>> = OnceLock::new();
  DEPRECATED_OPTIONS.contains(&name)
    || OPTION_NAMES
      .get_or_init(|| get_options(&Config::default()).into_keys().collect())
      .contains(name)
}

/// Converts a value to the text rustfmt parses for its command line overrides.
fn to_rustfmt_value(value: &ConfigKeyValue) -> Option<String> {
  match value {
    ConfigKeyValue::String(value) => Some(value.clone()),
    ConfigKeyValue::Number(value) => Some(value.to_string()),
    ConfigKeyValue::Bool(value) => Some(value.to_string()),
    // rustfmt parses lists (ex. `skip_macro_invocations`) as a JSON array of strings
    ConfigKeyValue::Array(items) => {
      let items = items.iter().map(|item| item.as_string()).collect::<Option<Vec<_>>>()?;
      Some(serde_json::to_string(&items).unwrap())
    }
    ConfigKeyValue::Object(_) | ConfigKeyValue::Null => None,
  }
}

fn to_newline_style(new_line_kind: NewLineKind) -> &'static str {
  match new_line_kind {
    NewLineKind::Auto => "Auto",
    NewLineKind::LineFeed => "Unix",
    NewLineKind::CarriageReturnLineFeed => "Windows",
  }
}

/// Gets the value of every supported option, keyed by its `rustfmt.toml` name.
fn get_options(rustfmt_config: &Config) -> BTreeMap<String, toml::Value> {
  let toml_text = rustfmt_config
    .all_options()
    .to_toml()
    .expect("rustfmt options should serialize");
  let mut options: BTreeMap<String, toml::Value> = toml::from_str(&toml_text).expect("rustfmt options should parse");
  options.retain(|name, _| {
    !DEPRECATED_OPTIONS.contains(&name.as_str()) && !UNSUPPORTED_OPTIONS.iter().any(|(option, _)| option == name)
  });
  options
}

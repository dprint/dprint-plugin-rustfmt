extern crate dprint_development;
extern crate dprint_plugin_rustfmt;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use dprint_core::configuration::*;
use dprint_development::*;
use dprint_plugin_rustfmt::configuration::Configuration;
use dprint_plugin_rustfmt::configuration::resolve_config;
use dprint_plugin_rustfmt::*;
use serde_json::Value;
use serde_json::json;

#[test]
fn test_specs() {
  let global_config = GlobalConfiguration::default();

  run_specs(
    &PathBuf::from("./tests/specs"),
    &ParseSpecOptions {
      default_file_name: "file.rs",
    },
    &RunSpecsOptions {
      fix_failures: false,
      format_twice: true,
    },
    {
      let global_config = global_config.clone();
      Arc::new(move |file_path, file_text, _range, spec_config| {
        let spec_config: ConfigKeyMap = serde_json::from_value(spec_config.clone().into()).unwrap();
        let config_result = resolve_config(spec_config, &global_config);
        ensure_no_diagnostics(&config_result.diagnostics);

        format_text(file_path, file_text, &config_result.config).map_err(|err| err.into())
      })
    },
    Arc::new(move |_file_path, _file_text, _spec_config| panic!("Plugin does not support dprint-core tracing.")),
  )
}

#[test]
fn should_fail_on_parse_error() {
  let err = format_text(
    &PathBuf::from("src/main.rs"),
    "fn main() {\n  let x = ;\n}\n",
    &default_config(),
  )
  .unwrap_err();
  assert!(matches!(err, FormatError::Parse(_)));
  let message = err.to_string();
  assert!(
    message.starts_with("error: expected expression, found `;`"),
    "{message}"
  );
  assert!(message.contains("src/main.rs:2:11"), "{message}");
}

#[test]
fn should_default_to_the_2024_edition() {
  let config = default_config();
  assert_eq!(config.options()["edition"].as_str(), Some("2024"));
  assert_eq!(config.options()["style_edition"].as_str(), Some("2024"));
  // `async fn` doesn't parse in the 2015 edition, rustfmt's own default
  let result = format_text(&PathBuf::from("file.rs"), "async fn f() {}\n", &config).unwrap();
  assert_eq!(result, None);
}

#[test]
fn should_take_the_style_edition_from_the_edition() {
  // like the rustfmt command line, where the 2015 style covers the 2015 to 2021 editions
  let config = config_with(&[("edition", "2021".into())]);
  assert_eq!(config.options()["edition"].as_str(), Some("2021"));
  assert_eq!(config.options()["style_edition"].as_str(), Some("2015"));

  let config = config_with(&[("edition", "2021".into()), ("style_edition", "2024".into())]);
  assert_eq!(config.options()["edition"].as_str(), Some("2021"));
  assert_eq!(config.options()["style_edition"].as_str(), Some("2024"));
}

#[test]
fn should_use_the_global_config() {
  let global_config = GlobalConfiguration {
    line_width: Some(80),
    indent_width: Some(2),
    use_tabs: Some(true),
    new_line_kind: Some(NewLineKind::CarriageReturnLineFeed),
  };
  let result = resolve_config(ConfigKeyMap::new(), &global_config);
  ensure_no_diagnostics(&result.diagnostics);
  let options = result.config.options();
  assert_eq!(options["max_width"].as_integer(), Some(80));
  assert_eq!(options["tab_spaces"].as_integer(), Some(2));
  assert_eq!(options["hard_tabs"].as_bool(), Some(true));
  assert_eq!(options["newline_style"].as_str(), Some("Windows"));
}

#[test]
fn should_prefer_plugin_config_over_global_config() {
  let global_config = GlobalConfiguration {
    line_width: Some(80),
    ..Default::default()
  };
  let config_map = to_config_map(&[("max_width", 120.into()), ("indentWidth", 2.into())]);
  let result = resolve_config(config_map, &global_config);
  ensure_no_diagnostics(&result.diagnostics);
  assert_eq!(result.config.options()["max_width"].as_integer(), Some(120));
  assert_eq!(result.config.options()["tab_spaces"].as_integer(), Some(2));
}

#[test]
fn should_use_crlf_when_configured() {
  let config = config_with(&[("newLineKind", "crlf".into())]);
  let result = format_text(&PathBuf::from("file.rs"), "fn main(){}\n", &config).unwrap();
  assert_eq!(result.unwrap(), "fn main() {}\r\n");
}

#[test]
fn should_keep_crlf_with_auto() {
  let path = PathBuf::from("file.rs");
  // `Auto` is rustfmt's default, and what dprint's "auto" sets
  for config in [default_config(), config_with(&[("newLineKind", "auto".into())])] {
    let result = format_text(&path, "fn main(){let x=1;}\r\n", &config).unwrap();
    assert_eq!(result.unwrap(), "fn main() {\r\n    let x = 1;\r\n}\r\n");
    let result = format_text(&path, "fn main() {\r\n    let x = 1;\r\n}\r\n", &config).unwrap();
    assert_eq!(result, None);
    let result = format_text(&path, "fn main(){let x=1;}\n", &config).unwrap();
    assert_eq!(result.unwrap(), "fn main() {\n    let x = 1;\n}\n");
  }
}

#[test]
fn should_use_the_first_newline_with_auto() {
  // rustfmt converts mixed newlines to the first one
  let result = format_text(&PathBuf::from("file.rs"), "fn a(){}\r\nfn b(){}\n", &default_config()).unwrap();
  assert_eq!(result.unwrap(), "fn a() {}\r\nfn b() {}\r\n");
  let result = format_text(&PathBuf::from("file.rs"), "fn a(){}\nfn b(){}\r\n", &default_config()).unwrap();
  assert_eq!(result.unwrap(), "fn a() {}\nfn b() {}\n");
}

#[test]
fn should_keep_crlf_outside_a_range_with_auto() {
  let path = PathBuf::from("file.rs");
  let text = "fn a(){let x=1;}\r\nfn b(){let y=2;}\r\n";
  let position = text.find("let y").unwrap();
  let result = format_text_range(&path, text, position..position, &default_config()).unwrap();
  assert_eq!(
    result.unwrap(),
    "fn a(){let x=1;}\r\nfn b() {\r\n    let y = 2;\r\n}\r\n"
  );
}

#[test]
fn should_allow_unstable_options() {
  let config = config_with(&[("imports_granularity", "Crate".into())]);
  let result = format_text(&PathBuf::from("file.rs"), "use a::b;\nuse a::c;\n", &config).unwrap();
  assert_eq!(result.unwrap(), "use a::{b, c};\n");
}

#[test]
fn should_take_lists_as_arrays() {
  let config = config_with(&[("skip_macro_invocations", ConfigKeyValue::Array(vec!["my_macro".into()]))]);
  let text = "fn main() {\n    my_macro!(a,b);\n    other!(a,b);\n}\n";
  let result = format_text(&PathBuf::from("file.rs"), text, &config).unwrap();
  assert_eq!(
    result.unwrap(),
    "fn main() {\n    my_macro!(a,b);\n    other!(a, b);\n}\n"
  );
}

#[test]
fn should_report_invalid_config() {
  let config_map = to_config_map(&[
    ("max_width", "wide".into()),
    ("imports_granularity", "Everything".into()),
    ("edition", "2020".into()),
    ("not_an_option", true.into()),
    ("emit_mode", "Files".into()),
    ("ignore", ConfigKeyValue::Array(vec!["src".into()])),
  ]);
  let result = resolve_config(config_map, &GlobalConfiguration::default());
  let diagnostics = result
    .diagnostics
    .iter()
    .map(|d| format!("{}: {}", d.property_name, d.message))
    .collect::<Vec<_>>();
  assert_eq!(
    diagnostics,
    vec![
      "edition: Invalid value: 2020",
      "max_width: Invalid value: wide",
      "imports_granularity: Invalid value: Everything",
      "not_an_option: Unknown property in configuration",
      "emit_mode: Not supported by the dprint plugin. dprint decides what to do with the output.",
      "ignore: Not supported by the dprint plugin. Use dprint's \"excludes\" instead.",
    ]
  );
}

#[test]
fn should_fail_when_line_overflow_errors_are_enabled() {
  let config = config_with(&[("error_on_line_overflow", true.into()), ("max_width", 20.into())]);
  let text = "fn main() {\n    let some_long_name = another_long_name;\n}\n";
  let err = format_text(&PathBuf::from("file.rs"), text, &config).unwrap_err();
  let message = err.to_string();
  assert!(
    message.contains("line formatted, but exceeded maximum width"),
    "{message}"
  );
  assert!(message.contains("file.rs:2"), "{message}");

  // without the option, rustfmt formats what it can like its command line does
  let config = config_with(&[("max_width", 20.into())]);
  assert!(format_text(&PathBuf::from("file.rs"), text, &config).is_ok());
}

#[test]
fn should_format_only_the_items_in_a_range() {
  let path = PathBuf::from("file.rs");
  let text = "fn a(){let x=1;}\nfn b(){let y=2;}\nfn c(){let z=3;}\n";
  let range = text.find("fn b").unwrap()..text.find("fn c").unwrap() - 1;
  let result = format_text_range(&path, text, range, &default_config()).unwrap();
  assert_eq!(
    result.unwrap(),
    "fn a(){let x=1;}\nfn b() {\n    let y = 2;\n}\nfn c(){let z=3;}\n"
  );
}

#[test]
fn should_format_the_item_at_an_empty_range() {
  let path = PathBuf::from("file.rs");
  let text = "fn a(){let x=1;}\nfn b(){let y=2;}\n";
  let position = text.find("let y").unwrap();
  let result = format_text_range(&path, text, position..position, &default_config()).unwrap();
  assert_eq!(result.unwrap(), "fn a(){let x=1;}\nfn b() {\n    let y = 2;\n}\n");
}

#[test]
fn should_end_a_range_ending_after_a_newline_on_the_line_before() {
  let path = PathBuf::from("file.rs");
  let text = "fn a(){}\nfn b(){}\n";
  // the range includes the newline at the end of `fn a`, but nothing of `fn b`
  let result = format_text_range(&path, text, 0..9, &default_config()).unwrap();
  assert_eq!(result.unwrap(), "fn a() {}\nfn b(){}\n");
}

#[test]
fn should_not_change_a_formatted_range() {
  let path = PathBuf::from("file.rs");
  let text = "fn a() {}\nfn b(){}\n";
  let result = format_text_range(&path, text, 0..9, &default_config()).unwrap();
  assert_eq!(result, None);
}

#[test]
fn should_not_change_skipped_files() {
  let path = PathBuf::from("file.rs");
  let text = "#![rustfmt::skip]\nfn main(){}\n";
  assert_eq!(format_text(&path, text, &default_config()).unwrap(), None);

  let text = "// @generated\nfn main(){}\n";
  let config = config_with(&[("format_generated_files", false.into())]);
  assert_eq!(format_text(&path, text, &config).unwrap(), None);
  assert!(format_text(&path, text, &default_config()).unwrap().is_some());

  let config = config_with(&[("disable_all_formatting", true.into())]);
  assert_eq!(format_text(&path, "fn main(){}\n", &config).unwrap(), None);
}

/// The schema is generated from rustfmt's options, so this fails when an
/// update to rustfmt adds, removes, or changes an option. Run it with
/// `UPDATE_SCHEMA=1` to update `deployment/schema.json`.
#[test]
fn should_have_schema_matching_rustfmts_options() {
  let schema_path = PathBuf::from("deployment/schema.json");
  let mut schema: Value = serde_json::from_str(&std::fs::read_to_string(&schema_path).unwrap()).unwrap();
  let (properties, sections) = generate_schema_properties();
  if std::env::var("UPDATE_SCHEMA").is_ok() {
    schema["properties"] = properties;
    schema["x-sections"] = sections;
    std::fs::write(&schema_path, serde_json::to_string_pretty(&schema).unwrap() + "\n").unwrap();
    return;
  }
  assert!(
    schema["properties"] == properties && schema["x-sections"] == sections,
    "deployment/schema.json is out of date. Run the tests with UPDATE_SCHEMA=1 to update it."
  );

  // the defaults are what the plugin resolves without any configuration
  let mut config_map = ConfigKeyMap::new();
  for (name, property) in properties.as_object().unwrap() {
    config_map.insert(
      name.clone(),
      serde_json::from_value(property["default"].clone()).unwrap(),
    );
  }
  let result = resolve_config(config_map, &GlobalConfiguration::default());
  ensure_no_diagnostics(&result.diagnostics);
}

/// Builds the schema's properties from rustfmt's option documentation and the
/// plugin's defaults, with a section for the stable and unstable options.
fn generate_schema_properties() -> (Value, Value) {
  let options = default_config().options().clone();
  let mut docs = Vec::new();
  rustfmt_nightly::Config::print_docs(&mut docs, true);
  let docs = String::from_utf8(docs).unwrap();

  let mut properties = serde_json::Map::new();
  let mut stable = Vec::new();
  let mut unstable = Vec::new();
  let mut lines = docs.lines().peekable();
  while let Some(line) = lines.next() {
    let Some((name, rest)) = line.trim_start().split_once(' ') else {
      continue;
    };
    let Some(default) = options.get(name) else {
      continue;
    };
    let Some((hint, default_text)) = rest.split_once(" Default: ") else {
      continue;
    };
    let mut description = Vec::new();
    while let Some(line) = lines.next_if(|line| !line.trim().is_empty()) {
      description.push(line.trim());
    }

    let mut property = json!({
      "description": description.join(" "),
      "default": serde_json::to_value(default).unwrap(),
    });
    match default {
      toml::Value::Boolean(_) => property["type"] = json!("boolean"),
      toml::Value::Integer(_) => {
        property["type"] = json!("integer");
        property["minimum"] = json!(0);
      }
      toml::Value::Array(_) => {
        property["type"] = json!("array");
        property["items"] = json!({ "type": "string" });
      }
      _ if hint.starts_with('[') => {
        let values = hint
          .trim_matches(|c| c == '[' || c == ']')
          .split('|')
          .map(|value| value.trim_end_matches(" (unstable)"))
          .collect::<Vec<_>>();
        property["type"] = json!("string");
        property["enum"] = json!(values);
      }
      _ => property["type"] = json!("string"),
    }
    properties.insert(name.to_string(), property);
    if default_text.ends_with("(unstable)") {
      unstable.push(name);
    } else {
      stable.push(name);
    }
  }

  let documented = properties.keys().cloned().collect::<BTreeSet<_>>();
  let all = options.keys().cloned().collect::<BTreeSet<_>>();
  assert_eq!(documented, all, "every option should be documented by rustfmt");

  let sections = json!([
    { "title": "Stable", "properties": stable },
    {
      "title": "Unstable",
      "description": "rustfmt only allows these on its nightly channel, but the plugin always does. Their formatting can change in any rustfmt release.",
      "properties": unstable,
    },
  ]);
  (Value::Object(properties), sections)
}

fn default_config() -> Configuration {
  resolve_config(Default::default(), &GlobalConfiguration::default()).config
}

fn config_with(values: &[(&str, ConfigKeyValue)]) -> Configuration {
  let result = resolve_config(to_config_map(values), &GlobalConfiguration::default());
  ensure_no_diagnostics(&result.diagnostics);
  result.config
}

fn to_config_map(values: &[(&str, ConfigKeyValue)]) -> ConfigKeyMap {
  values
    .iter()
    .map(|(key, value)| (key.to_string(), value.clone()))
    .collect()
}

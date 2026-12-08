use std::path::Path;

use rustfmt_nightly::Input;
use rustfmt_nightly::Session;
use rustfmt_nightly::capture_diagnostics;

use crate::configuration::Configuration;

/// Error that occurred while formatting Rust text.
#[derive(Debug, thiserror::Error)]
pub enum FormatError {
  /// The text could not be parsed.
  #[error("{0}")]
  Parse(String),
  /// rustfmt failed, or found a problem it was configured to report (ex. `error_on_line_overflow`).
  #[error("{0}")]
  Rustfmt(String),
}

pub fn format_text(file_path: &Path, input_text: &str, config: &Configuration) -> Result<Option<String>, FormatError> {
  let rustfmt_config = config.rustfmt_config();
  // rustfmt writes these out unchanged to stdout rather than to the session's output
  if rustfmt_config.disable_all_formatting()
    || !rustfmt_config.format_generated_files() && is_generated_file(input_text, config)
  {
    return Ok(None);
  }

  let mut output = Vec::new();
  let ((result, has_parsing_errors), diagnostics) = capture_diagnostics(|| {
    let mut session = Session::new(rustfmt_config.clone(), Some(&mut output));
    let result = session.format(Input::Text(input_text.to_string()));
    let has_parsing_errors = session.has_parsing_errors();
    (result, has_parsing_errors)
  });
  let diagnostics = diagnostics.replace("<stdin>", &file_path.display().to_string());

  let report = result.map_err(|err| FormatError::Rustfmt(join_messages(&err.to_string(), &diagnostics)))?;
  if has_parsing_errors {
    return Err(FormatError::Parse(diagnostics.trim_end().to_string()));
  }
  // the rustfmt CLI prints these and still writes the output, but there's
  // nowhere to print them in a plugin, so only fail when they were asked for
  if report.has_warnings() && (rustfmt_config.error_on_line_overflow() || rustfmt_config.error_on_unformatted()) {
    let report_text = report.to_string().replace("<stdin>", &file_path.display().to_string());
    return Err(FormatError::Rustfmt(join_messages(&report_text, &diagnostics)));
  }

  let output = String::from_utf8(output).map_err(|err| FormatError::Rustfmt(err.to_string()))?;
  // rustfmt outputs nothing when it skips the file (ex. `#![rustfmt::skip]`)
  if output == input_text || output.is_empty() && !input_text.trim().is_empty() {
    Ok(None)
  } else {
    Ok(Some(output))
  }
}

/// Checks for rustfmt's `@generated` marker, which it only looks for in files it reads itself.
fn is_generated_file(text: &str, config: &Configuration) -> bool {
  text
    .lines()
    .take(config.rustfmt_config().generated_marker_line_search_limit())
    .any(|line| line.contains("@generated"))
}

fn join_messages(first: &str, second: &str) -> String {
  let first = first.trim_end();
  let second = second.trim_end();
  match (first.is_empty(), second.is_empty()) {
    (_, true) => first.to_string(),
    (true, false) => second.to_string(),
    (false, false) => format!("{first}\n{second}"),
  }
}

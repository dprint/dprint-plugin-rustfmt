use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;

use rustfmt_nightly::Config;
use rustfmt_nightly::FileLines;
use rustfmt_nightly::FileName;
use rustfmt_nightly::Input;
use rustfmt_nightly::NewlineStyle;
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
  format_with_config(file_path, input_text, config, config.rustfmt_config().clone())
}

/// Formats the statements and items that touch the byte range, and returns the whole text.
///
/// rustfmt formats by line (its `file_lines` option), so a range covers every
/// line it touches.
pub fn format_text_range(
  file_path: &Path,
  input_text: &str,
  range: Range<usize>,
  config: &Configuration,
) -> Result<Option<String>, FormatError> {
  let mut rustfmt_config = config.rustfmt_config().clone();
  // text input is named stdin, like when the rustfmt CLI reads from it
  let ranges = HashMap::from([(FileName::Stdin, vec![to_line_range(input_text, range)])]);
  rustfmt_config.set().file_lines(FileLines::from_ranges(ranges));
  format_with_config(file_path, input_text, config, rustfmt_config)
}

fn format_with_config(
  file_path: &Path,
  input_text: &str,
  config: &Configuration,
  mut rustfmt_config: Config,
) -> Result<Option<String>, FormatError> {
  // rustfmt writes these out unchanged to stdout rather than to the session's output
  if rustfmt_config.disable_all_formatting()
    || !rustfmt_config.format_generated_files() && is_generated_file(input_text, config)
  {
    return Ok(None);
  }
  // The parser turns CRLF newlines into line feeds before rustfmt detects `Auto` from the
  // text, so rustfmt writes line feeds for any text that has a newline (rust-lang/rustfmt#4097).
  // Text without a newline is left as `Auto`, which then uses the native newline.
  if rustfmt_config.newline_style() == NewlineStyle::Auto
    && let Some(newline_style) = detect_newline_style(input_text)
  {
    rustfmt_config.set().newline_style(newline_style);
  }
  let error_on_warnings = rustfmt_config.error_on_line_overflow() || rustfmt_config.error_on_unformatted();

  let mut output = Vec::new();
  let ((result, has_parsing_errors), diagnostics) = capture_diagnostics(|| {
    let mut session = Session::new(rustfmt_config, Some(&mut output));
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
  if report.has_warnings() && error_on_warnings {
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

/// Gets the one-based lines a byte range touches. A range ending right after a
/// newline ends on the line before it, and an empty range is the line it's on.
fn to_line_range(text: &str, range: Range<usize>) -> rustfmt_nightly::Range {
  let bytes = text.as_bytes();
  let start = range.start.min(bytes.len());
  let end = range.end.clamp(start, bytes.len());
  let start_line = count_newlines(&bytes[..start]) + 1;
  let mut end_line = count_newlines(&bytes[..end]) + 1;
  if end > start && bytes[end - 1] == b'\n' {
    end_line -= 1;
  }
  rustfmt_nightly::Range::new(start_line, end_line.max(start_line))
}

fn count_newlines(bytes: &[u8]) -> usize {
  bytes.iter().filter(|byte| **byte == b'\n').count()
}

/// Checks for rustfmt's `@generated` marker, which it only looks for in files it reads itself.
fn is_generated_file(text: &str, config: &Configuration) -> bool {
  text
    .lines()
    .take(config.rustfmt_config().generated_marker_line_search_limit())
    .any(|line| line.contains("@generated"))
}

/// Gets the newline style of the first newline in the text, which is what rustfmt
/// documents `Auto` as using, or `None` when there's no newline.
fn detect_newline_style(text: &str) -> Option<NewlineStyle> {
  let bytes = text.as_bytes();
  let index = bytes.iter().position(|byte| *byte == b'\n')?;
  Some(if index > 0 && bytes[index - 1] == b'\r' {
    NewlineStyle::Windows
  } else {
    NewlineStyle::Unix
  })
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

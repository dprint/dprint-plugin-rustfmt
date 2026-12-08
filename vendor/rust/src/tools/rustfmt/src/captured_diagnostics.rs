//! Lets an embedder collect the parser's diagnostics instead of having them
//! written to stderr, which doesn't exist on some targets (ex. Wasm).

use std::cell::RefCell;
use std::io::{self, Write};

use rustc_errors::ColorConfig;
use rustc_errors::emitter::{Destination, stderr_destination, writer_destination};

thread_local! {
    static CAPTURED: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
}

/// Runs `f` and returns its result along with the diagnostics it emitted,
/// which aren't written to stderr.
pub fn capture_diagnostics<R>(f: impl FnOnce() -> R) -> (R, String) {
    let previous = CAPTURED.with(|captured| captured.replace(Some(Vec::new())));
    let result = f();
    let captured = CAPTURED
        .with(|captured| captured.replace(previous))
        .unwrap_or_default();
    (result, String::from_utf8_lossy(&captured).into_owned())
}

pub(crate) fn destination(color: ColorConfig) -> Destination {
    if CAPTURED.with(|captured| captured.borrow().is_some()) {
        writer_destination(Box::new(CapturedWriter))
    } else {
        stderr_destination(color)
    }
}

struct CapturedWriter;

impl Write for CapturedWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        CAPTURED.with(|captured| {
            if let Some(captured) = captured.borrow_mut().as_mut() {
                captured.extend_from_slice(buf);
            }
        });
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

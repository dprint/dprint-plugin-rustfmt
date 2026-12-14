fn main() {
  println!("cargo:rerun-if-changed=build.rs");
  // rustc's parser grows its stack with `stacker` natively, which can't work in
  // Wasm, so deeply nested code needs a larger stack than the 1 MiB Rust gives
  // a Wasm module. Running out traps and stops the whole `dprint fmt` run
  if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
    println!("cargo:rustc-link-arg-cdylib=-zstack-size=16777216");
  }
}

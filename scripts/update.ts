/**
 * Checks for a new stable Rust release and, when there is one, vendors the
 * rustfmt from it and runs the checks. It doesn't commit or publish anything:
 * the daily maintenance automation runs it locally, then does any fixing,
 * review, PR and release itself.
 *
 * rustfmt loads the compiler's parser crates (`rustc_ast`, `rustc_parse`, ...)
 * from the toolchain's sysroot, and those only ship for host targets. To build
 * for Wasm, this copies rustfmt and the compiler crates it needs from the
 * release's source into `vendor/rust`, applies `patches/*.patch`, and builds
 * them from source with the same Rust release (`RUSTC_BOOTSTRAP=1` in
 * `.cargo/config.toml` allows the unstable features they use, which match that
 * compiler exactly).
 *
 * Pass `--force` to vendor the current version again (ex. after changing a
 * patch), and `--no-checks` to skip the checks.
 *
 * Exits with code 1 when the patches don't apply or the checks fail.
 */
import { $, semver } from "automation";

const rootDirPath = $.path(import.meta.dirname!).parentOrThrow();
const vendorDirPath = rootDirPath.join("vendor/rust");
const toolchainPath = rootDirPath.join("rust-toolchain.toml");
const cargoConfigPath = rootDirPath.join(".cargo/config.toml");
const force = Deno.args.includes("--force");
const noChecks = Deno.args.includes("--no-checks");

const currentVersion = getToolchainVersion();
$.logStep("Getting latest version...");
const latestVersion = await getLatestRustVersion();
$.logLight("Latest stable Rust release:", latestVersion);
if (!force && semver.compare(semver.parse(currentVersion), semver.parse(latestVersion)) >= 0) {
  $.log("No new update found. Exiting.");
  Deno.exit(0);
}

const version = force ? currentVersion : latestVersion;
if (!force) {
  $.log(`Found new version: ${currentVersion} -> ${version}`);
}
await vendorRustfmt(version);

$.logStep("Updating rust-toolchain.toml and .cargo/config.toml...");
toolchainPath.writeTextSync(
  toolchainPath.readTextSync().replace(/channel = "[^"]+"/, `channel = "${version}"`),
);
cargoConfigPath.writeTextSync(
  cargoConfigPath.readTextSync().replace(/CFG_RELEASE = "[^"]+"/, `CFG_RELEASE = "${version}"`),
);

if (noChecks) {
  Deno.exit(0);
}

// a failing check is left for the maintenance automation to fix, and it also
// reviews every minor bump for new or changed options, so this only reports.
$.logStep("Running checks (test + clippy + wasm build)...");
const checks = await runChecks();
const isPatchBump = semver.parse(currentVersion).minor === semver.parse(version).minor;
const summary = `Updated rustfmt (Rust) ${currentVersion} -> ${version} (${isPatchBump ? "patch" : "minor"}).`;
if (!checks.passed) {
  $.log(checks.output);
  $.logError("Error", `${summary} Checks failed.`);
  Deno.exit(1);
}
$.log(`${summary} Checks passed.`);

async function vendorRustfmt(version: string) {
  const tempDir = $.path(await Deno.makeTempDir({ prefix: "rustfmt-vendor-" }));
  try {
    const sourceDir = tempDir.join("rust");
    $.logStep(`Cloning rust-lang/rust ${version}...`);
    await $`git clone --quiet --depth 1 --branch ${version} --filter=blob:none --sparse https://github.com/rust-lang/rust ${sourceDir}`;
    await $`git sparse-checkout set compiler src/tools/rustfmt library/proc_macro tests/ui/attributes/doc_examples`
      .cwd(sourceDir);

    $.logStep("Copying rustfmt and the compiler crates it needs...");
    const crateDirs = getCrateClosure(sourceDir);
    $.logLight(`${crateDirs.length} crates`);
    vendorDirPath.emptyDirSync();
    for (const crateDir of crateDirs) {
      copyCrate(sourceDir.join(crateDir), vendorDirPath.join(crateDir));
    }
    // read from outside their crate directories with `include_str!` and `#[path]`
    for (const path of ["library/proc_macro/src", "tests/ui/attributes/doc_examples"]) {
      sourceDir.join(path).copySync(vendorDirPath.join(path), { overwrite: true });
    }
    for (const file of ["COPYRIGHT", "LICENSE-APACHE", "LICENSE-MIT"]) {
      sourceDir.join(file).copyFileSync(vendorDirPath.join(file));
    }
    addCompilerDependencies(sourceDir);

    $.logStep("Applying patches...");
    const patches = [...rootDirPath.join("patches").readDirSync()].sort((a, b) => a.name.localeCompare(b.name));
    for (const patch of patches) {
      $.logLight(patch.name);
      await $`git apply --directory=vendor/rust ${patch.path}`.cwd(rootDirPath);
    }

    // start from the versions this Rust release built rustfmt with, so the
    // output matches its rustfmt. cargo drops what isn't used and adds the
    // plugin's own dependencies
    $.logStep("Updating Cargo.lock...");
    sourceDir.join("Cargo.lock").copyFileSync(rootDirPath.join("Cargo.lock"));
    await $`cargo metadata --format-version 1`.cwd(rootDirPath).quiet("stdout");
  } finally {
    tempDir.removeSync({ recursive: true });
  }
}

/** Gets rustfmt's directory and those of the compiler crates it depends on, relative to the source root. */
function getCrateClosure(sourceDir: ReturnType<typeof $.path>) {
  const rustfmtLibText = sourceDir.join("src/tools/rustfmt/src/lib.rs").readTextSync();
  const pending = ["src/tools/rustfmt"];
  for (const name of getCompilerExternCrates(rustfmtLibText)) {
    pending.push(`compiler/${name}`);
  }
  const found = new Set<string>();
  while (pending.length > 0) {
    const crateDir = pending.pop()!;
    if (found.has(crateDir)) {
      continue;
    }
    found.add(crateDir);
    const manifestPath = sourceDir.join(crateDir, "Cargo.toml");
    for (const depPath of getPathDependencies(manifestPath.readTextSync())) {
      const depDir = sourceDir.join(crateDir, depPath).resolve();
      pending.push(sourceDir.relative(depDir).replaceAll("\\", "/"));
    }
  }
  return [...found].sort();
}

/** Gets the compiler crates rustfmt loads with `extern crate`, without `rustc_driver`. */
function getCompilerExternCrates(libText: string) {
  return [...libText.matchAll(/^extern crate (rustc_\w+);/gm)]
    .map((m) => m[1])
    .filter((name) => name !== "rustc_driver");
}

/** Gets the `path` of each dependency, except dev-dependencies. */
function getPathDependencies(manifestText: string) {
  const paths = [];
  let section = "";
  for (const line of manifestText.split(/\r?\n/)) {
    const sectionMatch = line.match(/^\[([^\]]+)\]/);
    if (sectionMatch != null) {
      section = sectionMatch[1];
      continue;
    }
    if (section.includes("dev-dependencies")) {
      continue;
    }
    const pathMatch = line.match(/path\s*=\s*"([^"]+)"/);
    if (pathMatch != null && section.includes("dependencies")) {
      paths.push(pathMatch[1]);
    }
  }
  return paths;
}

function copyCrate(from: ReturnType<typeof $.path>, to: ReturnType<typeof $.path>) {
  to.mkdirSync({ recursive: true });
  for (const entry of from.readDirSync()) {
    if (shouldCopy(entry.name)) {
      entry.path.copySync(to.join(entry.name), { overwrite: true });
    }
  }

  function shouldCopy(name: string) {
    // rustfmt's directory is a whole repo, so only take what builds its library
    if (from.basename() === "rustfmt") {
      return [
        "Cargo.toml",
        "build.rs",
        "src",
        "config_proc_macro",
        "LICENSE-APACHE",
        "LICENSE-MIT",
        "Configurations.md",
      ]
        .includes(name);
    }
    return !["tests", "benches"].includes(name);
  }
}

/**
 * Adds the compiler crates rustfmt loads from the sysroot as path dependencies,
 * since cargo doesn't know about them.
 */
function addCompilerDependencies(sourceDir: ReturnType<typeof $.path>) {
  const manifestPath = vendorDirPath.join("src/tools/rustfmt/Cargo.toml");
  const libText = vendorDirPath.join("src/tools/rustfmt/src/lib.rs").readTextSync();
  // rustfmt also loads thin_vec from the sysroot, so use the version rustc_ast depends on
  const thinVecVersion = sourceDir.join("compiler/rustc_ast/Cargo.toml").readTextSync()
    .match(/^thin-vec = "([^"]+)"/m)?.[1];
  if (thinVecVersion == null) {
    throw new Error("Could not find the thin-vec version in rustc_ast's Cargo.toml.");
  }
  const dependencies = [
    "# added by scripts/update.ts",
    `thin-vec = "${thinVecVersion}"`,
    ...getCompilerExternCrates(libText).map((name) => `${name} = { path = "../../../compiler/${name}" }`),
  ];
  const manifestText = manifestPath.readTextSync();
  if (!manifestText.includes("\n[dev-dependencies]")) {
    throw new Error("Could not find [dev-dependencies] in rustfmt's Cargo.toml.");
  }
  manifestPath.writeTextSync(
    manifestText.replace("\n[dev-dependencies]", `${dependencies.join("\n")}\n\n[dev-dependencies]`),
  );
}

function getToolchainVersion() {
  const version = toolchainPath.readTextSync().match(/channel = "([^"]+)"/)?.[1];
  if (version == null) {
    throw new Error("Could not find channel in rust-toolchain.toml.");
  }
  $.logLight("Current Rust version in rust-toolchain.toml:", version);
  return version;
}

async function getLatestRustVersion() {
  const output = await $`git ls-remote --tags --refs https://github.com/rust-lang/rust`.text();
  const versions = output.split("\n")
    .map((line) => line.match(/refs\/tags\/(\d+\.\d+\.\d+)$/)?.[1])
    .filter((v) => v != null)
    .map((v) => semver.parse(v));
  versions.sort(semver.compare);
  return semver.format(versions[versions.length - 1]);
}

// the checks a release has to pass. clippy denies warnings like CI does, and
// the wasm release build is included because that is what actually ships.
async function runChecks(): Promise<{ passed: boolean; output: string }> {
  const results = [];
  for (const command of checkCommands()) {
    results.push(
      await command().cwd(rootDirPath).stdout("inheritPiped").stderr("inheritPiped").captureCombined().noThrow(),
    );
  }
  const failures = results.filter((r) => r.code !== 0);
  return {
    passed: failures.length === 0,
    output: failures.map((r) => r.combined).join("\n\n"),
  };
}

// a function (not a top-level const) so it is hoisted -- `runChecks` is called
// from top-level code above before a const declared here would be initialized.
function checkCommands() {
  return [
    () => $`cargo test`,
    () => $`cargo clippy --all-targets --all-features -- -D warnings`,
    () => $`cargo build --target wasm32-unknown-unknown --features wasm --release`,
  ];
}

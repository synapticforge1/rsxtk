//! End-to-end tests: each one runs the real `rsxtk` binary in its own temporary folder and checks
//! stdout and the exit code. Every command has a passing case and a case that must fail.
//! Nothing here needs the network (`add` always gets an explicit version).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const HELLO_WAT: &str = r#"(module
  (import "wasi_snapshot_preview1" "fd_write" (func $fd_write (param i32 i32 i32 i32) (result i32)))
  (memory 1)
  (export "memory" (memory 0))
  (data (i32.const 8) "Hello, Rosetta Code!\n")
  (func $main (export "_start")
    (i32.store (i32.const 0) (i32.const 8))
    (i32.store (i32.const 4) (i32.const 21))
    (call $fd_write (i32.const 1) (i32.const 0) (i32.const 1) (i32.const 24))
    drop))
"#;

const LIB_WAT: &str = r#"(module
  (func (export "add") (param i32 i32) (result i32)
    local.get 0
    local.get 1
    i32.add))
"#;

const SCRIPT: &str = "---\n[dependencies]\n---\nfn main() {\n    println!(\"script ran\");\n}\n";

/// A fresh, empty folder for one test.
fn workdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join("rsxtk-tests").join(name);
    if dir.exists() { fs::remove_dir_all(&dir).unwrap(); }
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn rsxtk(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rsxtk")).args(args).current_dir(dir).output().unwrap()
}

fn stdout(out: &Output) -> String { String::from_utf8_lossy(&out.stdout).into_owned() }
fn stderr(out: &Output) -> String { String::from_utf8_lossy(&out.stderr).into_owned() }

fn assert_ok(out: &Output) {
    assert!(out.status.success(), "expected success, got {:?}\nstdout:\n{}\nstderr:\n{}", out.status, stdout(out), stderr(out));
}

fn assert_fails(out: &Output) {
    assert!(!out.status.success(), "expected failure, got success\nstdout:\n{}", stdout(out));
}

// --- version ---

#[test]
fn version_matches_cargo_toml() {
    let out = rsxtk(&workdir("version"), &["--version"]);
    assert_ok(&out);
    assert_eq!(stdout(&out).trim(), format!("rsxtk {}", env!("CARGO_PKG_VERSION")));
}

#[test]
fn unknown_command_fails() {
    assert_fails(&rsxtk(&workdir("unknown"), &["nosuchcommand"]));
}

// --- run ---

#[test]
fn run_wat_prints_hello() {
    let dir = workdir("run_wat");
    fs::write(dir.join("hello.wat"), HELLO_WAT).unwrap();
    let out = rsxtk(&dir, &["run", "hello.wat"]);
    assert_ok(&out);
    assert_eq!(stdout(&out), "Hello, Rosetta Code!\n");
}

#[test]
fn run_wasm_prints_hello() {
    let dir = workdir("run_wasm");
    fs::write(dir.join("hello.wasm"), wat::parse_str(HELLO_WAT).unwrap()).unwrap();
    let out = rsxtk(&dir, &["run", "hello.wasm"]);
    assert_ok(&out);
    assert_eq!(stdout(&out), "Hello, Rosetta Code!\n");
}

#[test]
fn run_missing_file_fails() {
    assert_fails(&rsxtk(&workdir("run_missing"), &["run", "nope.wasm"]));
}

#[test]
fn run_unsupported_extension_fails() {
    let dir = workdir("run_ext");
    fs::write(dir.join("notes.txt"), "hi").unwrap();
    let out = rsxtk(&dir, &["run", "notes.txt"]);
    assert_fails(&out);
    assert!(stderr(&out).contains("Unsupported file type"));
}

#[test]
fn run_rs_script_builds_and_runs() {
    let dir = workdir("run_rs");
    fs::write(dir.join("script.rs"), SCRIPT).unwrap();
    let out = rsxtk(&dir, &["run", "script.rs"]);
    assert_ok(&out);
    assert_eq!(stdout(&out), "script ran\n");
    // The cache is plain wasm, never a precompiled .cwasm.
    assert!(dir.join(".tk/script/script.wasm").exists());
    assert!(!dir.join(".tk/script/script.cwasm").exists());
    // Second run comes from the cache and prints the same.
    let again = rsxtk(&dir, &["run", "script.rs"]);
    assert_ok(&again);
    assert_eq!(stdout(&again), "script ran\n");
}

#[test]
fn run_cwasm_is_refused() {
    let dir = workdir("run_cwasm");
    // Any bytes will do: the file must be refused by its kind, before anything reads it.
    fs::write(dir.join("hello.cwasm"), b"\x7fELF not really").unwrap();
    let out = rsxtk(&dir, &["run", "hello.cwasm"]);
    assert_fails(&out);
    assert!(stderr(&out).contains("does not run it"), "stderr:\n{}", stderr(&out));
    assert_eq!(stdout(&out), "");
}

#[test]
fn run_rs_ignores_an_old_cwasm_cache() {
    let dir = workdir("run_rs_old_cache");
    fs::write(dir.join("script.rs"), SCRIPT).unwrap();
    // A cache left by 0.5.2 or earlier, newer than the script: it must not be read, and is removed.
    fs::create_dir_all(dir.join(".tk/script")).unwrap();
    fs::write(dir.join(".tk/script/script.cwasm"), b"planted").unwrap();
    fs::write(dir.join(".tk/script/machine.id"), "0").unwrap();
    let out = rsxtk(&dir, &["run", "script.rs"]);
    assert_ok(&out);
    assert_eq!(stdout(&out), "script ran\n");
    assert!(!dir.join(".tk/script/script.cwasm").exists());
    assert!(!dir.join(".tk/script/machine.id").exists());
}

#[test]
fn scripts_with_one_name_in_two_folders_each_run_their_own() {
    // Review B1: the cache was keyed by name and timestamp only, so b/p.rs ran a/p.rs's module.
    let dir = workdir("run_rs_same_name");
    fs::create_dir_all(dir.join("a")).unwrap();
    fs::create_dir_all(dir.join("b")).unwrap();
    fs::write(dir.join("b/p.rs"), "---\n[dependencies]\n---\nfn main() {\n    println!(\"from b\");\n}\n").unwrap();
    fs::write(dir.join("a/p.rs"), "---\n[dependencies]\n---\nfn main() {\n    println!(\"from a\");\n}\n").unwrap();
    let a = rsxtk(&dir, &["run", "a/p.rs"]);
    assert_ok(&a);
    assert_eq!(stdout(&a), "from a\n");
    let b = rsxtk(&dir, &["run", "b/p.rs"]);
    assert_ok(&b);
    assert_eq!(stdout(&b), "from b\n");
}

#[test]
fn run_rs_rebuilds_an_edit_with_an_older_timestamp() {
    // Review B1: an edit that keeps an older mtime (cp -p, unzip, a restore) was not rebuilt.
    let dir = workdir("run_rs_old_mtime");
    fs::write(dir.join("t.rs"), SCRIPT).unwrap();
    assert_eq!(stdout(&rsxtk(&dir, &["run", "t.rs"])), "script ran\n");
    let file = fs::OpenOptions::new().write(true).open(dir.join("t.rs")).unwrap();
    file.set_len(0).unwrap();
    drop(file);
    fs::write(dir.join("t.rs"), "---\n[dependencies]\n---\nfn main() {\n    println!(\"edited\");\n}\n").unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3 * 24 * 3600);
    fs::OpenOptions::new().write(true).open(dir.join("t.rs")).unwrap().set_modified(old).unwrap();
    let out = rsxtk(&dir, &["run", "t.rs"]);
    assert_ok(&out);
    assert_eq!(stdout(&out), "edited\n");
}

#[test]
fn run_rs_without_manifest_fails() {
    let dir = workdir("run_rs_nomanifest");
    fs::write(dir.join("bare.rs"), "fn main() {}\n").unwrap();
    let out = rsxtk(&dir, &["run", "bare.rs"]);
    assert_fails(&out);
    assert!(stderr(&out).contains("Missing script manifest"));
}

#[test]
fn run_library_from_another_folder_lists_exports() {
    let dir = workdir("run_lib_elsewhere");
    fs::create_dir_all(dir.join("libs")).unwrap();
    fs::write(dir.join("libs/lib.wat"), LIB_WAT).unwrap();
    let out = rsxtk(&dir, &["run", "libs/lib.wat"]);
    assert_ok(&out);
    assert!(stdout(&out).contains("add(i32, i32) -> i32"), "{}", stdout(&out));
}

// --- mod ---

#[test]
fn mod_calls_export_with_arguments() {
    let dir = workdir("mod_wat");
    fs::write(dir.join("lib.wat"), LIB_WAT).unwrap();
    let out = rsxtk(&dir, &["mod", "lib.wat", "add", "2", "3"]);
    assert_ok(&out);
    assert_eq!(stdout(&out).trim(), "5");
}

#[test]
fn mod_missing_argument_fails() {
    let dir = workdir("mod_missing_arg");
    fs::write(dir.join("lib.wat"), LIB_WAT).unwrap();
    let out = rsxtk(&dir, &["mod", "lib.wat", "add", "2"]);
    assert_fails(&out);
    assert!(stderr(&out).contains("Missing argument for parameter 1"));
}

#[test]
fn mod_unknown_function_fails() {
    let dir = workdir("mod_unknown");
    fs::write(dir.join("lib.wat"), LIB_WAT).unwrap();
    let out = rsxtk(&dir, &["mod", "lib.wat", "nosuch", "1"]);
    assert_fails(&out);
    assert!(stderr(&out).contains("Func 'nosuch' not found"));
}

// --- init / initmod ---

#[test]
fn init_writes_a_runnable_template() {
    let dir = workdir("init");
    assert_ok(&rsxtk(&dir, &["init", "fresh"]));
    let text = fs::read_to_string(dir.join("fresh.rs")).unwrap();
    assert!(text.starts_with("---\n[dependencies]\n---\n"));
    let out = rsxtk(&dir, &["run", "fresh.rs"]);
    assert_ok(&out);
    assert_eq!(stdout(&out), "Hello from rsxtk!\n");
}

#[test]
fn init_into_missing_folder_fails() {
    assert_fails(&rsxtk(&workdir("init_missing_dir"), &["init", "no/such/dir/x.rs"]));
}

#[test]
fn initmod_template_builds_and_mod_calls_it() {
    let dir = workdir("initmod");
    assert_ok(&rsxtk(&dir, &["initmod", "my-lib"]));
    let out = rsxtk(&dir, &["mod", "my-lib.rs", "add", "4", "5"]);
    assert_ok(&out);
    assert_eq!(stdout(&out).trim(), "9");
}

// --- build ---

#[test]
fn build_wat_writes_wasm_and_wat() {
    let dir = workdir("build_wat");
    fs::write(dir.join("script.rs"), SCRIPT).unwrap();
    assert_ok(&rsxtk(&dir, &["build", "script.rs", "wat"]));
    assert!(dir.join("script.wasm").exists());
    assert!(fs::read_to_string(dir.join("script.wat")).unwrap().starts_with("(module"));
}

#[test]
fn build_unknown_target_fails() {
    let dir = workdir("build_bad_target");
    fs::write(dir.join("script.rs"), SCRIPT).unwrap();
    assert_fails(&rsxtk(&dir, &["build", "script.rs", "cwasm"]));
}

// --- convert ---

#[test]
fn convert_round_trips_wat_and_wasm() {
    let dir = workdir("convert");
    fs::write(dir.join("lib.wat"), LIB_WAT).unwrap();
    assert_ok(&rsxtk(&dir, &["convert", "lib.wat"]));
    assert_eq!(fs::read(dir.join("lib.wasm")).unwrap(), wat::parse_str(LIB_WAT).unwrap());
    assert_ok(&rsxtk(&dir, &["convert", "lib.wasm", "-o", "back.wat"]));
    assert!(fs::read_to_string(dir.join("back.wat")).unwrap().contains("i32.add"));
}

#[test]
fn convert_invalid_wat_fails() {
    let dir = workdir("convert_bad");
    fs::write(dir.join("bad.wat"), "(module (func (export \"f\") i32.bogus))").unwrap();
    assert_fails(&rsxtk(&dir, &["convert", "bad.wat"]));
}

// --- resource / rsc / build.rs ---

#[test]
fn resource_creates_rsc_folder() {
    let dir = workdir("resource");
    assert_ok(&rsxtk(&dir, &["resource"]));
    assert!(dir.join("rsc").is_dir());
}

#[test]
fn resource_with_a_file_path_fails() {
    let dir = workdir("resource_file");
    fs::write(dir.join("script.rs"), SCRIPT).unwrap();
    assert_fails(&rsxtk(&dir, &["resource", "script.rs"]));
}

#[test]
fn script_reads_rsc_at_run_time() {
    let dir = workdir("rsc_runtime");
    fs::create_dir_all(dir.join("rsc")).unwrap();
    fs::write(dir.join("rsc/greeting.txt"), "hello from rsc\n").unwrap();
    fs::write(dir.join("read.rs"), "---\n[dependencies]\n---\nfn main() {\n    print!(\"{}\", std::fs::read_to_string(\"rsc/greeting.txt\").unwrap());\n}\n").unwrap();
    let out = rsxtk(&dir, &["run", "read.rs"]);
    assert_ok(&out);
    assert_eq!(stdout(&out), "hello from rsc\n");
    fs::remove_file(dir.join("rsc/greeting.txt")).unwrap();
    assert_fails(&rsxtk(&dir, &["run", "read.rs"]));
}

#[test]
fn script_embeds_rsc_and_rebuilds_when_it_changes() {
    let dir = workdir("rsc_embed");
    fs::create_dir_all(dir.join("rsc")).unwrap();
    fs::write(dir.join("rsc/embed.txt"), "v1\n").unwrap();
    fs::write(dir.join("embed.rs"), "---\n[dependencies]\n---\nfn main() {\n    print!(\"{}\", include_str!(\"rsc/embed.txt\"));\n}\n").unwrap();
    let out = rsxtk(&dir, &["run", "embed.rs"]);
    assert_ok(&out);
    assert_eq!(stdout(&out), "v1\n");
    // Make sure the edit is newer than the cached build on coarse-mtime file systems.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    fs::write(dir.join("rsc/embed.txt"), "v2\n").unwrap();
    let out = rsxtk(&dir, &["run", "embed.rs"]);
    assert_ok(&out);
    assert_eq!(stdout(&out), "v2\n");
    fs::remove_dir_all(dir.join("rsc")).unwrap();
    assert_fails(&rsxtk(&dir, &["run", "embed.rs"]));
    assert!(!dir.join(".tk/embed/src/rsc").exists());
}

#[test]
fn build_rs_beside_the_script_is_used() {
    let dir = workdir("build_rs");
    fs::write(dir.join("build.rs"), "fn main() {\n    println!(\"cargo:rustc-env=RSXTK_TEST_MSG=from build.rs\");\n}\n").unwrap();
    fs::write(dir.join("gen.rs"), "---\n[dependencies]\n---\nfn main() {\n    println!(\"{}\", env!(\"RSXTK_TEST_MSG\"));\n}\n").unwrap();
    let out = rsxtk(&dir, &["run", "gen.rs"]);
    assert_ok(&out);
    assert_eq!(stdout(&out), "from build.rs\n");
    fs::remove_file(dir.join("build.rs")).unwrap();
    assert_fails(&rsxtk(&dir, &["run", "gen.rs"]));
    assert!(!dir.join(".tk/gen/build.rs").exists());
}

// --- bench ---

#[test]
fn bench_runs_n_times_and_reports_average() {
    let dir = workdir("bench");
    fs::write(dir.join("hello.wat"), HELLO_WAT).unwrap();
    let out = rsxtk(&dir, &["bench", "hello.wat", "-i", "3"]);
    assert_ok(&out);
    let text = stdout(&out);
    assert_eq!(text.matches("Hello, Rosetta Code!").count(), 3);
    assert!(text.contains("Avg Execution"));
}

#[test]
fn bench_missing_file_fails() {
    assert_fails(&rsxtk(&workdir("bench_missing"), &["bench", "nope.wat"]));
}

#[test]
fn bench_zero_iterations_is_refused_not_a_panic() {
    // Review B3: `-i 0` divided by zero (exit 101).
    let dir = workdir("bench_zero");
    fs::write(dir.join("hello.wat"), HELLO_WAT).unwrap();
    let out = rsxtk(&dir, &["bench", "hello.wat", "-i", "0"]);
    assert_eq!(out.status.code(), Some(2), "stderr:\n{}", stderr(&out));
    assert!(!stderr(&out).contains("panicked"), "{}", stderr(&out));
}

// --- add / remove / list ---

#[test]
fn add_list_and_remove_a_dependency() {
    let dir = workdir("deps");
    fs::write(dir.join("script.rs"), SCRIPT).unwrap();
    assert_ok(&rsxtk(&dir, &["add", "script.rs", "anyhow", "1.0"]));
    assert!(fs::read_to_string(dir.join("script.rs")).unwrap().contains("anyhow = \"1.0\""));
    let listed = rsxtk(&dir, &["list", "script.rs"]);
    assert_ok(&listed);
    assert!(stdout(&listed).contains("anyhow = \"1.0\""));
    assert_ok(&rsxtk(&dir, &["remove", "script.rs", "anyhow"]));
    let text = fs::read_to_string(dir.join("script.rs")).unwrap();
    assert!(!text.contains("anyhow"));
    assert!(text.contains("fn main()"));
}

#[test]
fn add_injects_a_manifest_when_missing() {
    let dir = workdir("deps_inject");
    fs::write(dir.join("bare.rs"), "fn main() {}\n").unwrap();
    assert_ok(&rsxtk(&dir, &["add", "bare.rs", "anyhow", "1.0"]));
    let text = fs::read_to_string(dir.join("bare.rs")).unwrap();
    assert!(text.starts_with("---\n[dependencies]\nanyhow = \"1.0\"\n---\n"), "{}", text);
}

#[test]
fn add_to_an_incomplete_manifest_fails() {
    let dir = workdir("deps_incomplete");
    fs::write(dir.join("broken.rs"), "---\n[dependencies]\nfn main() {}\n").unwrap();
    let out = rsxtk(&dir, &["add", "broken.rs", "anyhow", "1.0"]);
    assert_fails(&out);
    assert!(stderr(&out).contains("Manifest block is incomplete"));
}

#[test]
fn list_without_a_manifest_says_so() {
    let dir = workdir("list_none");
    fs::write(dir.join("bare.rs"), "fn main() {}\n").unwrap();
    let out = rsxtk(&dir, &["list", "bare.rs"]);
    assert_ok(&out);
    assert!(stdout(&out).contains("No manifest found"));
}

#[test]
fn remove_keeps_crates_that_share_a_prefix() {
    let dir = workdir("deps_prefix");
    fs::write(dir.join("script.rs"), "---\n[dependencies]\nserde = \"1\"\nserde_json = \"1\"\n---\nfn main() {}\n").unwrap();
    assert_ok(&rsxtk(&dir, &["remove", "script.rs", "serde"]));
    let text = fs::read_to_string(dir.join("script.rs")).unwrap();
    assert!(!text.contains("serde = "));
    assert!(text.contains("serde_json = \"1\""), "{}", text);
}

#[test]
fn add_replaces_only_the_named_crate() {
    let dir = workdir("deps_replace");
    fs::write(dir.join("script.rs"), "---\n[dependencies]\nserde = \"1.0.100\"\nserde_json = \"1\"\n---\nfn main() {}\n").unwrap();
    assert_ok(&rsxtk(&dir, &["add", "script.rs", "serde", "1.0.200"]));
    let text = fs::read_to_string(dir.join("script.rs")).unwrap();
    assert!(text.contains("serde = \"1.0.200\""), "{}", text);
    assert!(!text.contains("1.0.100"), "{}", text);
    assert!(text.contains("serde_json = \"1\""), "{}", text);
}

// --- fmt ---

#[test]
fn fmt_formats_code_and_keeps_the_manifest() {
    let dir = workdir("fmt");
    fs::write(dir.join("messy.rs"), "---\n[dependencies]\nanyhow = \"1.0\"\n---\nfn main(){println!(\"x\");}\n").unwrap();
    assert_ok(&rsxtk(&dir, &["fmt", "messy.rs"]));
    let text = fs::read_to_string(dir.join("messy.rs")).unwrap();
    assert!(text.starts_with("---\n[dependencies]\nanyhow = \"1.0\"\n---\n"), "{}", text);
    assert!(text.contains("fn main() {\n    println!(\"x\");\n}"), "{}", text);
}

#[test]
fn fmt_missing_file_fails() {
    assert_fails(&rsxtk(&workdir("fmt_missing"), &["fmt", "nope.rs"]));
}

#[test]
fn fmt_formats_as_edition_2021() {
    // Review B2: rustfmt ran as edition 2015 and refused `async fn`, and rsxtk said "Formatted".
    let dir = workdir("fmt_2021");
    fs::write(dir.join("a.rs"), "---\n[dependencies]\n---\nasync fn   f( ){}\nfn main(){  }\n").unwrap();
    assert_ok(&rsxtk(&dir, &["fmt", "a.rs"]));
    let text = fs::read_to_string(dir.join("a.rs")).unwrap();
    assert!(text.contains("async fn f() {}"), "{}", text);
    assert!(text.contains("fn main() {}"), "{}", text);
}

#[test]
fn fmt_of_code_rustfmt_rejects_fails_and_keeps_the_file() {
    // Review B2: a rustfmt failure was reported as success (exit 0).
    let dir = workdir("fmt_reject");
    let original = "---\n[dependencies]\n---\nfn main( {\n";
    fs::write(dir.join("bad.rs"), original).unwrap();
    let out = rsxtk(&dir, &["fmt", "bad.rs"]);
    assert_fails(&out);
    assert!(!stdout(&out).contains("Formatted"), "{}", stdout(&out));
    assert!(stderr(&out).contains("rustfmt failed"), "{}", stderr(&out));
    assert_eq!(fs::read_to_string(dir.join("bad.rs")).unwrap(), original);
}

// --- optimize ---

#[test]
fn optimize_writes_a_valid_module() {
    let dir = workdir("optimize");
    fs::write(dir.join("lib.wasm"), wat::parse_str(LIB_WAT).unwrap()).unwrap();
    assert_ok(&rsxtk(&dir, &["optimize", "-i", "lib.wasm", "-o", "opt.wasm"]));
    let out = rsxtk(&dir, &["mod", "opt.wasm", "add", "2", "3"]);
    assert_ok(&out);
    assert_eq!(stdout(&out).trim(), "5");
}

#[test]
fn optimize_invalid_input_fails() {
    let dir = workdir("optimize_bad");
    fs::write(dir.join("junk.wasm"), b"not wasm").unwrap();
    assert_fails(&rsxtk(&dir, &["optimize", "-i", "junk.wasm"]));
}

// --- info ---

#[test]
fn info_lists_signatures_and_wasi_use() {
    let dir = workdir("info");
    fs::write(dir.join("lib.wat"), LIB_WAT).unwrap();
    fs::write(dir.join("hello.wat"), HELLO_WAT).unwrap();
    let lib = rsxtk(&dir, &["info", "lib.wat"]);
    assert_ok(&lib);
    assert!(stdout(&lib).contains("- add(i32, i32) -> i32"));
    assert!(stdout(&lib).contains("WASI Support: No"));
    let hello = rsxtk(&dir, &["info", "hello.wat"]);
    assert_ok(&hello);
    assert!(stdout(&hello).contains("WASI Support: Yes"));
}

#[test]
fn info_invalid_module_fails() {
    let dir = workdir("info_bad");
    fs::write(dir.join("junk.wasm"), b"not wasm").unwrap();
    assert_fails(&rsxtk(&dir, &["info", "junk.wasm"]));
}

// --- clean ---

#[test]
fn clean_removes_the_build_cache() {
    let dir = workdir("clean");
    fs::write(dir.join("script.rs"), SCRIPT).unwrap();
    assert_ok(&rsxtk(&dir, &["run", "script.rs"]));
    assert!(dir.join(".tk").exists());
    assert_ok(&rsxtk(&dir, &["clean"]));
    assert!(!dir.join(".tk").exists());
    // Nothing to clean is not an error.
    assert_ok(&rsxtk(&dir, &["clean"]));
}

// --- csrun (native, nightly `cargo -Z script`) ---

#[test]
fn csrun_runs_natively() {
    let dir = workdir("csrun");
    fs::write(dir.join("native.rs"), SCRIPT).unwrap();
    let out = rsxtk(&dir, &["csrun", "native.rs"]);
    assert_ok(&out);
    assert_eq!(stdout(&out), "script ran\n");
}

#[test]
fn csrun_missing_file_fails() {
    assert_fails(&rsxtk(&workdir("csrun_missing"), &["csrun", "nope.rs"]));
}

// --- review 2 (before 1.0.1) ---

#[test]
fn a_library_whose_comment_mentions_fn_main_is_still_a_library() {
    // C1: `fn main()` inside a comment or a string made the script build as a binary (E0601).
    let dir = workdir("r2_c1_comment_main");
    fs::write(dir.join("lib.rs"), "---\n[dependencies]\n---\n// the old version had `fn main() {}` here\nconst NOTE: &str = \"fn main( is not here\";\n#[no_mangle]\npub extern \"C\" fn add(a: i32, b: i32) -> i32 { a + b }\n").unwrap();
    let out = rsxtk(&dir, &["mod", "lib.rs", "add", "2", "3"]);
    assert_ok(&out);
    assert_eq!(stdout(&out).trim(), "5");
}

#[test]
fn script_names_cargo_cannot_build_are_refused_by_init_and_run() {
    // C2: `init 2fib` succeeded and `run` then failed inside Cargo with a raw error.
    let dir = workdir("r2_c2_names");
    // Re-review 2: reserved names in any case (`Build.rs` IS `build.rs` on Windows / macOS), and
    // on Windows the device names (`nul`).
    let mut refused = vec!["2fib", "my.script", "build", "deps", "Build", "EXAMPLES"];
    // Only `nul` never ran; CON, com1 and the other device names ran under 1.0.0 (re-review 3).
    if cfg!(windows) { refused.extend(["nul", "NUL"]); }
    for name in refused {
        let out = rsxtk(&dir, &["init", name]);
        assert_fails(&out);
        assert!(stderr(&out).contains("cannot be a script name"), "{}: {}", name, stderr(&out));
        assert!(!dir.join(format!("{}.rs", name)).exists(), "{} was created", name);
    }
    fs::write(dir.join("2fib.rs"), SCRIPT).unwrap();
    let run = rsxtk(&dir, &["run", "2fib.rs"]);
    assert_fails(&run);
    assert!(stderr(&run).contains("cannot be a script name"), "{}", stderr(&run));
    // The hint is itself a valid name (it was `my_my.script.rs`).
    let hint = rsxtk(&dir, &["init", "my.script"]);
    assert!(stderr(&hint).contains("'my_my_script.rs'"), "{}", stderr(&hint));
    assert_ok(&rsxtk(&dir, &["init", "my_my_script"]));
    // Names Cargo builds stay allowed — Rust keywords among them (measured: `fn`, `try` build).
    for ok in ["my-tool", "fn", "try", "_x", "CON", "com1"] { assert_ok(&rsxtk(&dir, &["init", ok])); }
}

#[test]
fn add_accepts_only_cargo_version_requirements() {
    // C3: `add x banana` wrote `x = "banana"` and reported success.
    let dir = workdir("r2_c3_versions");
    fs::write(dir.join("s.rs"), SCRIPT).unwrap();
    // Re-review 2: checked against Cargo's own parser — it also refuses a number after a wildcard,
    // a pre-release on a wildcard, and leading zeros.
    for bad in ["banana", "1.0 foo", "1..2", "v1", ">=", "1.2.3.4", "1.0-", "1.0+", "1.*.3", "1.2.x-rc", "1.0.0-01", "01.2",
        // Re-review 3: a tail needs MAJOR.MINOR.PATCH, and each number fits a u64.
        "1-rc", "1.2-rc", "1.2+b", "18446744073709551616", "1.18446744073709551616",
        // Re-review 4: a bare wildcard is a requirement only on its own.
        ">=1,*", "*,*", "x, >=1"] {
        let out = rsxtk(&dir, &["add", "s.rs", "itoa", bad]);
        assert_fails(&out);
        assert!(stderr(&out).contains("not a valid version requirement"), "{}: {}", bad, stderr(&out));
    }
    assert_eq!(fs::read_to_string(dir.join("s.rs")).unwrap(), SCRIPT);
    for good in ["1", "1.2", "^1.2.3", "~0.4", ">=1, <2", "*", "x", "X", "1.*", "1.2.x", "=1.0.0-alpha.1", "1.0.0+build.5", "1.0.0-rc.0", "18446744073709551615"] {
        assert_ok(&rsxtk(&dir, &["add", "s.rs", "itoa", good]));
        assert!(fs::read_to_string(dir.join("s.rs")).unwrap().contains(&format!("itoa = \"{}\"", good)), "{}", good);
    }
}

#[test]
fn a_second_run_waits_for_the_build_lock() {
    // D1: parallel runs of one script raced on the `.tk` mirror ("os error 32"). Holding the build
    // lock (`.tk/<stem>.lock`) must make `run` wait, say so, and then succeed.
    let dir = workdir("r2_d1_build_lock");
    fs::write(dir.join("q.rs"), SCRIPT).unwrap();
    fs::create_dir_all(dir.join(".tk")).unwrap();
    let held = fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join(".tk/q.lock")).unwrap();
    held.lock().unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_rsxtk")).args(["run", "q.rs"]).current_dir(&dir)
        .stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert!(!dir.join(".tk/q/q.wasm").exists(), "built while the lock was held");
    held.unlock().unwrap();
    let out = child.wait_with_output().unwrap();
    assert_ok(&out);
    assert_eq!(stdout(&out), "script ran\n");
    assert!(stderr(&out).contains("is building 'q'; waiting"), "{}", stderr(&out));
}

/// A WASI `_start` that calls `proc_exit(N)`.
fn exit_wat(n: i32) -> String {
    format!(r#"(module
  (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
  (memory (export "memory") 1)
  (func (export "_start") (call $exit (i32.const {}))))
"#, n)
}

#[test]
fn a_guest_exit_is_handled_the_same_in_run_and_mod() {
    // D3: `mod e.wat _start` with proc_exit(0) failed with a backtrace (exit 1). Now `mod` handles a
    // guest exit as `run` does: status 0 is success; status N is "Exited status: N", exit 1 (as in
    // 1.0.0 — exit codes are part of the promised CLI).
    let dir = workdir("r2_d3_exit");
    fs::write(dir.join("zero.wat"), exit_wat(0)).unwrap();
    fs::write(dir.join("seven.wat"), exit_wat(7)).unwrap();
    assert_ok(&rsxtk(&dir, &["run", "zero.wat"]));
    assert_ok(&rsxtk(&dir, &["mod", "zero.wat", "_start"]));
    for args in [&["run", "seven.wat"][..], &["mod", "seven.wat", "_start"][..]] {
        let out = rsxtk(&dir, args);
        assert_eq!(out.status.code(), Some(1), "{:?}: {}", args, stderr(&out));
        assert!(stderr(&out).contains("Exited status: 7"), "{}", stderr(&out));
        assert!(!stderr(&out).contains("backtrace"), "{}", stderr(&out));
    }
}

#[test]
fn a_wat_file_with_a_byte_order_mark_runs() {
    let dir = workdir("r2_wat_bom");
    fs::write(dir.join("hello.wat"), format!("\u{feff}{}", HELLO_WAT)).unwrap();
    let out = rsxtk(&dir, &["run", "hello.wat"]);
    assert_ok(&out);
    assert_eq!(stdout(&out), "Hello, Rosetta Code!\n");
}

#[test]
fn info_and_run_share_one_cache() {
    // `info x.rs` keyed the cache by the relative path, so it and `run` rebuilt each other.
    let dir = workdir("r2_info_cache");
    fs::write(dir.join("x.rs"), SCRIPT).unwrap();
    assert_ok(&rsxtk(&dir, &["info", "x.rs"]));
    let id = fs::read_to_string(dir.join(".tk/x/source.id")).unwrap();
    assert_ok(&rsxtk(&dir, &["run", "x.rs"]));
    assert_eq!(fs::read_to_string(dir.join(".tk/x/source.id")).unwrap(), id, "run rebuilt after info");
}

#[test]
fn remove_of_an_absent_crate_never_adds_a_dependencies_table() {
    let dir = workdir("r2_remove_no_table");
    let original = "---\n[build-dependencies]\ncc = \"1\"\n---\nfn main() {}\n";
    fs::write(dir.join("t.rs"), original).unwrap();
    let out = rsxtk(&dir, &["remove", "t.rs", "serde"]);
    assert_ok(&out);
    assert!(stdout(&out).contains("nothing changed"), "{}", stdout(&out));
    assert_eq!(fs::read_to_string(dir.join("t.rs")).unwrap(), original);
}

/// Makes `link` a symbolic link to `target` (a path relative to the link's folder). [win-x64,
/// win-arm64] Creating one needs Developer Mode or an administrator; without it the test FAILS,
/// saying so, instead of passing untested.
fn symlink(target: &str, link: &Path, is_dir: bool) {
    #[cfg(unix)]
    let made = { let _ = is_dir; std::os::unix::fs::symlink(target, link) };
    // Windows resolves a link's target only with its own separator (a `../x` target did not).
    #[cfg(windows)]
    let target = target.replace('/', "\\");
    #[cfg(windows)]
    let made = if is_dir { std::os::windows::fs::symlink_dir(&target, link) } else { std::os::windows::fs::symlink_file(&target, link) };
    made.unwrap_or_else(|e| panic!("could not create the symlink {} ({}); on Windows turn on Developer Mode", link.display(), e));
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// `add` writes THROUGH a symlinked script, and on Unix keeps it executable (review 2, U1: the
/// mode dropped to 0644 and the link was replaced by a file). Run on Windows too since 1.0.1.
#[test]
fn add_keeps_the_scripts_mode_and_its_symlink() {
    let dir = workdir("r2_u1_mode_link");
    fs::write(dir.join("real.rs"), SCRIPT).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir.join("real.rs"), fs::Permissions::from_mode(0o755)).unwrap();
    }
    symlink("real.rs", &dir.join("link.rs"), false);
    assert_ok(&rsxtk(&dir, &["add", "link.rs", "itoa", "1"]));
    assert!(is_link(&dir.join("link.rs")), "the link became a file");
    assert!(fs::read_to_string(dir.join("real.rs")).unwrap().contains("itoa = \"1\""));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(dir.join("real.rs")).unwrap().permissions().mode() & 0o777, 0o755);
    }
}

/// A symlink planted at an OUTPUT name is replaced, never followed: a `convert -o` onto a link
/// must not overwrite the link's target (re-review 2: write-through for every output was a
/// containment regression; only add / remove / fmt / optimize-in-place follow a link).
#[test]
fn an_output_symlink_is_replaced_not_followed() {
    let dir = workdir("r2_output_link");
    fs::write(dir.join("lib.wat"), LIB_WAT).unwrap();
    fs::write(dir.join("victim.txt"), "keep me").unwrap();
    symlink("victim.txt", &dir.join("out.wasm"), false);
    assert_ok(&rsxtk(&dir, &["convert", "lib.wat", "-o", "out.wasm"]));
    assert_eq!(fs::read_to_string(dir.join("victim.txt")).unwrap(), "keep me");
    assert!(!is_link(&dir.join("out.wasm")), "the link was followed");
}

/// `optimize` without `-o` rewrites a symlinked module THROUGH its link, as `add` and `fmt` do
/// (re-review 3: it replaced the link with a file).
#[test]
fn optimize_in_place_keeps_a_symlinked_module_a_link() {
    let dir = workdir("r3_optimize_link");
    fs::write(dir.join("lib.wat"), LIB_WAT).unwrap();
    assert_ok(&rsxtk(&dir, &["convert", "lib.wat", "-o", "real.wasm"]));
    symlink("real.wasm", &dir.join("lnk.wasm"), false);
    assert_ok(&rsxtk(&dir, &["optimize", "-i", "lnk.wasm"]));
    assert!(is_link(&dir.join("lnk.wasm")), "the link became a file");
    assert!(fs::read(dir.join("real.wasm")).unwrap().starts_with(b"\0asm"));
}

/// [linux-x64, linux-arm64] A symlink planted at a TEMPORARY name is never followed either: the
/// old temp name `.<name>.rsxtk-<pid>.tmp` was predictable and opened with a plain write (re-review
/// 3). Links at every pid-only name a run could use are planted; the victim file must stay intact.
/// Linux only: its pids follow each other, so the window catches the child's; Windows pids do not
/// (measured 2026-11-20: the window missed and the test passed on the unfixed code there).
#[cfg(target_os = "linux")]
#[test]
fn a_symlink_at_a_temporary_name_is_never_followed() {
    let dir = workdir("r3_temp_link");
    fs::write(dir.join("lib.wat"), LIB_WAT).unwrap();
    fs::write(dir.join("victim.txt"), "keep me").unwrap();
    // The child's pid is unknown before it starts, so cover a window of plausible pids.
    let me = std::process::id();
    for pid in me.saturating_sub(50)..me + 400 {
        symlink("victim.txt", &dir.join(format!(".out.wasm.rsxtk-{}.tmp", pid)), false);
    }
    assert_ok(&rsxtk(&dir, &["convert", "lib.wat", "-o", "out.wasm"]));
    assert_eq!(fs::read_to_string(dir.join("victim.txt")).unwrap(), "keep me");
    assert!(fs::read(dir.join("out.wasm")).unwrap().starts_with(b"\0asm"));
}

/// A link inside `.tk/` is refused before anything is built or locked: at `.tk/<stem>`, at its
/// `src` folder and at the lock file (open items before 1.0.1: the build followed them, writing the
/// mirror — and later loading a module — wherever they pointed). `.tk` itself may be a link.
#[test]
fn a_link_in_the_tk_folder_is_refused() {
    let dir = workdir("tk_links");
    fs::write(dir.join("s.rs"), SCRIPT).unwrap();
    fs::create_dir_all(dir.join("evil")).unwrap();
    let refused = |what: &str| {
        let out = rsxtk(&dir, &["run", "s.rs"]);
        assert_fails(&out);
        assert!(stderr(&out).contains("is a link"), "{}: {}", what, stderr(&out));
        assert_eq!(fs::read_dir(dir.join("evil")).unwrap().count(), 0, "{}: something was written through the link", what);
    };
    fs::create_dir_all(dir.join(".tk")).unwrap();
    symlink("../evil", &dir.join(".tk").join("s"), true);
    refused(".tk/s");
    fs::remove_dir(dir.join(".tk").join("s")).or_else(|_| fs::remove_file(dir.join(".tk").join("s"))).unwrap();
    fs::create_dir_all(dir.join(".tk").join("s")).unwrap();
    symlink("../../evil", &dir.join(".tk").join("s").join("src"), true);
    refused(".tk/s/src");
    fs::remove_dir(dir.join(".tk").join("s").join("src")).or_else(|_| fs::remove_file(dir.join(".tk").join("s").join("src"))).unwrap();
    // Cargo's target folder: a link there had the module built and loaded through it (re-review 14).
    symlink("../../evil", &dir.join(".tk").join("s").join("t"), true);
    refused(".tk/s/t");
    fs::remove_dir(dir.join(".tk").join("s").join("t")).or_else(|_| fs::remove_file(dir.join(".tk").join("s").join("t"))).unwrap();
    // A dangling link at the lock file: following it would create the file it names.
    symlink("../evil/planted", &dir.join(".tk").join("s.lock"), false);
    refused(".tk/s.lock");
}

/// `fmt` stops rustfmt at its time limit, kills it and leaves the script unchanged (review 2, D2:
/// rustfmt ran past 60 s on deeply nested code while holding the script's lock). 200 nested
/// `vec!` keep rustfmt busy for more than 20 s (measured 2026-11-20); a debug build's
/// `RSXTK_TEST_RUSTFMT_LIMIT_MS` shortens the 120-s limit to 1 s here.
#[test]
fn fmt_stops_rustfmt_at_its_time_limit() {
    let dir = workdir("fmt_limit");
    let original = format!("---\n[dependencies]\n---\nfn main() {{ let _x = {}1{}; }}\n", "vec![".repeat(200), "]".repeat(200));
    fs::write(dir.join("deep.rs"), &original).unwrap();
    let started = std::time::Instant::now();
    let out = Command::new(env!("CARGO_BIN_EXE_rsxtk")).args(["fmt", "deep.rs"])
        .env("RSXTK_TEST_RUSTFMT_LIMIT_MS", "1000").current_dir(&dir).output().unwrap();
    assert_fails(&out);
    assert!(stderr(&out).contains("did not finish within"), "{}", stderr(&out));
    assert!(started.elapsed() < std::time::Duration::from_secs(15), "took {:?}", started.elapsed());
    assert_eq!(fs::read_to_string(dir.join("deep.rs")).unwrap(), original);
}

/// [linux-x64, linux-arm64] A script name that is not UTF-8 is a named error, not a panic (U2).
#[cfg(target_os = "linux")]
#[test]
fn a_non_utf8_script_name_is_an_error_not_a_panic() {
    use std::os::unix::ffi::OsStrExt;
    let dir = workdir("r2_u2_non_utf8");
    let name = std::ffi::OsStr::from_bytes(b"\xffbad.rs");
    fs::write(dir.join(name), SCRIPT).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_rsxtk")).arg("run").arg(name).current_dir(&dir).output().unwrap();
    assert_eq!(out.status.code(), Some(1), "stderr:\n{}", stderr(&out));
    assert!(stderr(&out).contains("must be valid UTF-8"), "{}", stderr(&out));
}

// --- review 0.6.0: security ---

/// Creates `out.txt` in its folder (preopen fd 3) and writes "hi"; exits with path_open's errno.
const WRITE_WAT: &str = r#"(module
  (import "wasi_snapshot_preview1" "path_open" (func $po (param i32 i32 i32 i32 i32 i64 i64 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "fd_write" (func $fw (param i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
  (memory (export "memory") 1)
  (data (i32.const 100) "out.txt")
  (data (i32.const 200) "hi")
  (func (export "_start") (local $err i32)
    (local.set $err (call $po (i32.const 3) (i32.const 0) (i32.const 100) (i32.const 7) (i32.const 1)
      (i64.const 536870911) (i64.const 536870911) (i32.const 0) (i32.const 300)))
    (if (local.get $err) (then (call $exit (local.get $err))))
    (i32.store (i32.const 400) (i32.const 200))
    (i32.store (i32.const 404) (i32.const 2))
    (drop (call $fw (i32.load (i32.const 300)) (i32.const 400) (i32.const 1) (i32.const 500)))))
"#;

#[test]
fn guest_folder_is_read_only_without_allow_write() {
    // Review S1 (owner: read-only + --allow-write): a guest could create and overwrite any file
    // beside the module.
    let dir = workdir("s1_read_only");
    fs::write(dir.join("w.wat"), WRITE_WAT).unwrap();
    let out = rsxtk(&dir, &["run", "w.wat"]);
    assert_fails(&out);
    assert!(stderr(&out).contains("Exited status"), "{}", stderr(&out));
    assert!(!dir.join("out.txt").exists());
}

#[test]
fn allow_write_lets_the_guest_write_its_folder() {
    let dir = workdir("s1_allow_write");
    fs::write(dir.join("w.wat"), WRITE_WAT).unwrap();
    let out = rsxtk(&dir, &["run", "--allow-write", "w.wat"]);
    assert_ok(&out);
    assert_eq!(fs::read_to_string(dir.join("out.txt")).unwrap(), "hi");
}

// --- review 0.6.0: hardening (unplanned input fails loudly and safely) ---

#[test]
fn add_puts_the_crate_in_dependencies_not_in_a_later_table() {
    // Review H1: the new entry was appended at the END of the manifest, inside [build-dependencies].
    let dir = workdir("h1_tables");
    fs::write(dir.join("c.rs"), "---\n[dependencies]\nitoa = \"1\"\n\n[build-dependencies]\ncc = \"1\"\n---\nfn main() {}\n").unwrap();
    assert_ok(&rsxtk(&dir, &["add", "c.rs", "anyhow", "1"]));
    let text = fs::read_to_string(dir.join("c.rs")).unwrap();
    assert!(text.starts_with("---\n[dependencies]\nitoa = \"1\"\nanyhow = \"1\"\n\n[build-dependencies]\ncc = \"1\"\n---\n"), "{}", text);
}

#[test]
fn remove_takes_a_multi_line_entry_whole() {
    // Review H1: only the first line of `x = { … }` spanning lines was removed; the rest stayed.
    let dir = workdir("h1_multiline");
    fs::write(dir.join("c.rs"), "---\n[dependencies]\nserde = { version = \"1\",\n  features = [\"derive\"] }\nitoa = \"1\"\n---\nfn main() {}\n").unwrap();
    assert_ok(&rsxtk(&dir, &["remove", "c.rs", "serde"]));
    let text = fs::read_to_string(dir.join("c.rs")).unwrap();
    assert_eq!(text, "---\n[dependencies]\nitoa = \"1\"\n---\nfn main() {}\n");
}

#[test]
fn add_and_remove_understand_the_dependencies_table_form() {
    // Review B6: `[dependencies.serde]` was left in place — `add` wrote a duplicate key (cargo
    // refuses it) and `remove` removed nothing, both reporting success.
    let dir = workdir("b6_table_form");
    let original = "---\n[dependencies]\nitoa = \"1\"\n\n[dependencies.serde]\nversion = \"1\"\nfeatures = [\"derive\"]\n\n[build-dependencies]\ncc = \"1\"\n---\nfn main() {}\n";
    fs::write(dir.join("t.rs"), original).unwrap();
    assert_ok(&rsxtk(&dir, &["add", "t.rs", "serde", "1.0.5"]));
    let added = fs::read_to_string(dir.join("t.rs")).unwrap();
    assert_eq!(added, "---\n[dependencies]\nitoa = \"1\"\nserde = \"1.0.5\"\n\n[build-dependencies]\ncc = \"1\"\n---\nfn main() {}\n");
    fs::write(dir.join("t.rs"), original).unwrap();
    assert_ok(&rsxtk(&dir, &["remove", "t.rs", "serde"]));
    let removed = fs::read_to_string(dir.join("t.rs")).unwrap();
    assert_eq!(removed, "---\n[dependencies]\nitoa = \"1\"\n\n[build-dependencies]\ncc = \"1\"\n---\nfn main() {}\n");
}

#[test]
fn a_commented_dependencies_header_is_still_the_dependencies_table() {
    // Review N2a: `[dependencies] # deps` was not recognised, so `add` wrote a second table.
    let dir = workdir("n2_commented_header");
    fs::write(dir.join("t.rs"), "---\n[dependencies] # deps\nrand = \"0.8\"\n---\nfn main() {}\n").unwrap();
    assert_ok(&rsxtk(&dir, &["add", "t.rs", "serde", "1"]));
    let text = fs::read_to_string(dir.join("t.rs")).unwrap();
    assert_eq!(text, "---\n[dependencies] # deps\nrand = \"0.8\"\nserde = \"1\"\n---\nfn main() {}\n");
}

#[test]
fn remove_ignores_brackets_in_comments_and_strings() {
    // Review N2c: `# [old` opened a "multi-line entry" and `remove` deleted every later line.
    let dir = workdir("n2_brackets");
    let original = "---\n[dependencies]\nserde = \"1\" # [old\nrand = \"1\"\nx = { version = \"2\", path = \"a[b\" }\n\n[features]\ndefault = []\n---\nfn main() {}\n";
    fs::write(dir.join("t.rs"), original).unwrap();
    assert_ok(&rsxtk(&dir, &["remove", "t.rs", "serde"]));
    let text = fs::read_to_string(dir.join("t.rs")).unwrap();
    assert_eq!(text, "---\n[dependencies]\nrand = \"1\"\nx = { version = \"2\", path = \"a[b\" }\n\n[features]\ndefault = []\n---\nfn main() {}\n");
}

#[test]
fn remove_of_an_absent_crate_says_nothing_changed() {
    let dir = workdir("n2_absent");
    fs::write(dir.join("t.rs"), SCRIPT).unwrap();
    let out = rsxtk(&dir, &["remove", "t.rs", "serde"]);
    assert_ok(&out);
    assert!(stdout(&out).contains("nothing changed"), "{}", stdout(&out));
    assert_eq!(fs::read_to_string(dir.join("t.rs")).unwrap(), SCRIPT);
}

#[test]
fn add_waits_for_the_scripts_lock() {
    // Review N3: parallel `add`s all said "Manifest updated" and an entry was lost. A race is too
    // timing-dependent to test (it passed 3/3 on the unfixed code), so this holds the script's
    // lock itself and checks that `add` waits for it. The lock's name is rsxtk's
    // (`lock_script`): the same std `DefaultHasher` over the script's canonical path.
    // Review NEW-3: it waited silently; now it says what it waits for.
    use std::hash::{Hash, Hasher};
    let dir = workdir("n3_lock");
    fs::write(dir.join("p.rs"), SCRIPT).unwrap();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    fs::canonicalize(dir.join("p.rs")).unwrap().hash(&mut h);
    let locks = lock_dir_like_rsxtk();
    fs::create_dir_all(&locks).unwrap();
    let held = fs::OpenOptions::new().create(true).truncate(false).write(true)
        .open(locks.join(format!("{:016x}.lock", h.finish()))).unwrap();
    held.lock().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rsxtk")).args(["add", "p.rs", "itoa", "1"]).current_dir(&dir)
        .stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert!(child.try_wait().unwrap().is_none(), "add finished while the script's lock was held");
    assert_eq!(fs::read_to_string(dir.join("p.rs")).unwrap(), SCRIPT);
    held.unlock().unwrap();
    let out = child.wait_with_output().unwrap();
    assert_ok(&out);
    assert!(stderr(&out).contains("waiting"), "no waiting message:\n{}", stderr(&out));
    assert!(fs::read_to_string(dir.join("p.rs")).unwrap().contains("itoa = \"1\""));
}

/// rsxtk's lock folder (`lock_dir` in src/main.rs), computed the same way.
fn lock_dir_like_rsxtk() -> PathBuf {
    #[cfg(target_os = "linux")]
    {
        let cache = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from).filter(|p| p.is_absolute()).map(|h| h.join(".cache")));
        if let Some(cache) = cache { return cache.join("rsxtk").join("locks"); }
        use std::os::unix::fs::MetadataExt;
        if let Ok(me) = fs::metadata("/proc/self") {
            return std::env::temp_dir().join(format!("rsxtk-locks-{}", me.uid()));
        }
    }
    std::env::temp_dir().join("rsxtk-locks")
}

/// [linux-x64, linux-arm64] A world-writable `.tk` is refused — any user could plant links in it —
/// and a group-writable one (Ubuntu's umask 002) is not (re-review 15).
#[cfg(target_os = "linux")]
#[test]
fn a_world_writable_tk_folder_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let dir = workdir("tk_world_writable");
    fs::write(dir.join("s.rs"), SCRIPT).unwrap();
    fs::create_dir_all(dir.join(".tk")).unwrap();
    fs::set_permissions(dir.join(".tk"), fs::Permissions::from_mode(0o777)).unwrap();
    let out = rsxtk(&dir, &["run", "s.rs"]);
    assert_fails(&out);
    assert!(stderr(&out).contains("can be written by every user"), "{}", stderr(&out));
    assert_eq!(fs::read_dir(dir.join(".tk")).unwrap().count(), 0, "something was built in it");
    fs::set_permissions(dir.join(".tk"), fs::Permissions::from_mode(0o775)).unwrap();
    let out = rsxtk(&dir, &["run", "s.rs"]);
    assert_ok(&out);
    assert_eq!(stdout(&out), "script ran\n");
}

/// [linux-x64, linux-arm64] A link planted at the lock folder's name is refused, and the folder it
/// names keeps its mode (re-review 15: rsxtk followed it and chmod-ed the user's folder to 0700).
#[cfg(target_os = "linux")]
#[test]
fn a_linked_lock_folder_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let dir = workdir("lock_folder_link");
    fs::write(dir.join("s.rs"), SCRIPT).unwrap();
    let victim = dir.join("victim");
    fs::create_dir_all(&victim).unwrap();
    fs::set_permissions(&victim, fs::Permissions::from_mode(0o755)).unwrap();
    let cache = dir.join("cache");
    fs::create_dir_all(cache.join("rsxtk")).unwrap();
    std::os::unix::fs::symlink(&victim, cache.join("rsxtk").join("locks")).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_rsxtk")).args(["add", "s.rs", "itoa", "1"])
        .env("XDG_CACHE_HOME", &cache).current_dir(&dir).output().unwrap();
    assert_fails(&out);
    assert!(stderr(&out).contains("is a link or not a folder"), "{}", stderr(&out));
    assert_eq!(fs::metadata(&victim).unwrap().permissions().mode() & 0o777, 0o755, "the link was followed");
    assert_eq!(fs::read_dir(&victim).unwrap().count(), 0);
    assert_eq!(fs::read_to_string(dir.join("s.rs")).unwrap(), SCRIPT);
    // A plain file at the name: the same named refusal, not a bare "File exists" (re-review 16).
    fs::remove_file(cache.join("rsxtk").join("locks")).unwrap();
    fs::write(cache.join("rsxtk").join("locks"), "").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_rsxtk")).args(["add", "s.rs", "itoa", "1"])
        .env("XDG_CACHE_HOME", &cache).current_dir(&dir).output().unwrap();
    assert_fails(&out);
    assert!(stderr(&out).contains("is a link or not a folder"), "{}", stderr(&out));
}

/// [linux-x64, linux-arm64] Each script's cache folder is private (0700), and one other users could
/// write is removed and rebuilt, so nothing they planted is loaded (re-review 16: in a setgid
/// folder shared with a group, a group member's planted module ran). A fresh cache says nothing.
#[cfg(target_os = "linux")]
#[test]
fn a_cache_others_could_write_is_rebuilt_private() {
    use std::os::unix::fs::PermissionsExt;
    let dir = workdir("tk_private_cache");
    fs::write(dir.join("s.rs"), SCRIPT).unwrap();
    let out = rsxtk(&dir, &["run", "s.rs"]);
    assert_ok(&out);
    assert!(!stderr(&out).contains("rebuilding"), "a fresh cache was called unsafe: {}", stderr(&out));
    let cache = dir.join(".tk").join("s");
    assert_eq!(fs::metadata(&cache).unwrap().permissions().mode() & 0o777, 0o700);
    // As if a group member could write it: open it up and plant a module over the cached one.
    fs::set_permissions(&cache, fs::Permissions::from_mode(0o775)).unwrap();
    fs::write(cache.join("planted"), "x").unwrap();
    fs::write(cache.join("s.wasm"), wat::parse_str(HELLO_WAT).unwrap()).unwrap();
    let out = rsxtk(&dir, &["run", "s.rs"]);
    assert_ok(&out);
    assert!(stderr(&out).contains("rebuilding it as a private cache"), "{}", stderr(&out));
    assert_eq!(stdout(&out), "script ran\n", "the planted module ran");
    assert!(!cache.join("planted").exists());
    assert_eq!(fs::metadata(&cache).unwrap().permissions().mode() & 0o777, 0o700);
    // A removal that fails part-way leaves the folder OPEN, so every later run refuses it instead
    // of trusting what is left (re-review 17: it was made 0700 first, and the next run loaded the
    // planted module). A read-only subfolder with a file in it makes the removal fail.
    fs::set_permissions(&cache, fs::Permissions::from_mode(0o775)).unwrap();
    fs::write(cache.join("s.wasm"), wat::parse_str(HELLO_WAT).unwrap()).unwrap();
    let blocker = cache.join("aaa-blocker");
    fs::create_dir_all(&blocker).unwrap();
    fs::write(blocker.join("f"), "x").unwrap();
    fs::set_permissions(&blocker, fs::Permissions::from_mode(0o555)).unwrap();
    for _ in 0..2 {
        let out = rsxtk(&dir, &["run", "s.rs"]);
        assert_fails(&out);
        assert!(stderr(&out).contains("could not remove"), "{}", stderr(&out));
        assert!(!stdout(&out).contains("Hello"), "the planted module ran");
        assert_eq!(fs::metadata(&cache).unwrap().permissions().mode() & 0o777, 0o775, "tightened after a failed removal");
    }
    fs::set_permissions(&blocker, fs::Permissions::from_mode(0o755)).unwrap();
    let out = rsxtk(&dir, &["run", "s.rs"]);
    assert_ok(&out);
    assert_eq!(stdout(&out), "script ran\n");
}

/// A link to a FOLDER in `rsc/` stops the run with an error naming it (re-review 16: a bare "Is a
/// directory" / "Access is denied" with no path).
#[test]
fn a_folder_link_in_rsc_is_named_in_the_error() {
    let dir = workdir("rsc_folder_link");
    fs::write(dir.join("s.rs"), SCRIPT).unwrap();
    fs::create_dir_all(dir.join("rsc")).unwrap();
    fs::create_dir_all(dir.join("real")).unwrap();
    symlink("../real", &dir.join("rsc").join("sub"), true);
    let out = rsxtk(&dir, &["run", "s.rs"]);
    assert_fails(&out);
    assert!(stderr(&out).contains("a link to a folder in rsc/ is not supported"), "{}", stderr(&out));
    assert!(stderr(&out).contains("sub"), "{}", stderr(&out));
}

/// [linux-x64, linux-arm64] With no usable HOME, the lock folder is a per-user one in the temp
/// folder, `rsxtk-locks-<uid>` (open items before 1.0.1: one shared `/tmp/rsxtk-locks`, made 0700
/// by the first user, blocked every other user). TMPDIR points it into this test's own folder.
#[cfg(target_os = "linux")]
#[test]
fn without_home_the_lock_folder_is_per_user() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let dir = workdir("lock_folder_no_home");
    fs::write(dir.join("s.rs"), SCRIPT).unwrap();
    let tmp = dir.join("tmp");
    fs::create_dir_all(&tmp).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_rsxtk")).args(["add", "s.rs", "itoa", "1"])
        .env_remove("HOME").env_remove("XDG_CACHE_HOME").env("TMPDIR", &tmp).current_dir(&dir).output().unwrap();
    assert_ok(&out);
    let locks = tmp.join(format!("rsxtk-locks-{}", fs::metadata("/proc/self").unwrap().uid()));
    assert_eq!(fs::metadata(&locks).unwrap().permissions().mode() & 0o777, 0o700, "no per-user folder");
    assert!(!tmp.join("rsxtk-locks").exists(), "the shared name was used");
}

/// [linux-x64, linux-arm64] The lock folder is 0700 even when it already existed with a wider mode
/// (the linux-x64 run of 2026-11-20 found it at 0755). `XDG_CACHE_HOME` points the folder into this
/// test's own directory, so the user's real cache is never touched.
#[cfg(target_os = "linux")]
#[test]
fn the_lock_folder_is_private_even_if_it_existed() {
    use std::os::unix::fs::PermissionsExt;
    let dir = workdir("lock_folder_mode");
    fs::write(dir.join("s.rs"), SCRIPT).unwrap();
    let cache = dir.join("cache");
    let locks = cache.join("rsxtk").join("locks");
    fs::create_dir_all(&locks).unwrap();
    fs::set_permissions(&locks, fs::Permissions::from_mode(0o755)).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_rsxtk")).args(["add", "s.rs", "itoa", "1"])
        .env("XDG_CACHE_HOME", &cache).current_dir(&dir).output().unwrap();
    assert_ok(&out);
    assert_eq!(fs::metadata(&locks).unwrap().permissions().mode() & 0o777, 0o700);
    assert_eq!(fs::read_dir(&locks).unwrap().count(), 1, "one lock file, in the redirected folder");
}

#[test]
fn remove_refuses_an_entry_that_never_closes_and_keeps_the_file() {
    // Review NEW-1: `serde = { version = "1"` without its `}` made `remove` drop every later line.
    let dir = workdir("new1_unclosed");
    let original = "---\n[dependencies]\nserde = { version = \"1\"\nrand = \"1\"\n\n[features]\nx = []\n---\nfn main() {}\n";
    fs::write(dir.join("t.rs"), original).unwrap();
    let out = rsxtk(&dir, &["remove", "t.rs", "serde"]);
    assert_fails(&out);
    assert!(stderr(&out).contains("never closes"), "{}", stderr(&out));
    assert_eq!(fs::read_to_string(dir.join("t.rs")).unwrap(), original);
}

#[test]
fn add_refuses_a_manifest_with_multi_line_strings_and_keeps_the_file() {
    // Review NEW-2: a `"""…"""` value holding `[` left fragments behind or made a `[x]` line inside
    // the string read as a table header.
    let dir = workdir("new2_multiline");
    let original = "---\n[dependencies]\nrand = \"1\"\n[package.metadata]\ndoc = \"\"\"\n[x]\n\"\"\"\n---\nfn main() {}\n";
    fs::write(dir.join("t.rs"), original).unwrap();
    let out = rsxtk(&dir, &["remove", "t.rs", "rand"]);
    assert_fails(&out);
    assert!(stderr(&out).contains("multi-line string"), "{}", stderr(&out));
    assert_eq!(fs::read_to_string(dir.join("t.rs")).unwrap(), original);
}

#[test]
fn single_quoted_crate_tables_are_the_crates_too() {
    // Review B8: `[dependencies.'serde']` (a TOML literal-string key) was not recognised: `add`
    // defined serde twice and `remove` left `[dependencies.'serde'.features]` behind.
    let dir = workdir("b8_single_quotes");
    let original = "---\n[dependencies]\nanyhow = \"1\"\n\n[dependencies.'serde']\nversion = \"1\"\n\n[dependencies.'serde'.features]\nx = 1\n---\nfn main() {}\n";
    fs::write(dir.join("t.rs"), original).unwrap();
    assert_ok(&rsxtk(&dir, &["add", "t.rs", "serde", "2"]));
    assert_eq!(fs::read_to_string(dir.join("t.rs")).unwrap(), "---\n[dependencies]\nanyhow = \"1\"\nserde = \"2\"\n---\nfn main() {}\n");
}

#[test]
fn a_single_quoted_dependency_key_is_the_same_crate() {
    // Review B9: `'serde' = "1"` was not matched: `add serde 2` wrote a second serde key.
    let dir = workdir("b9_single_quoted_key");
    fs::write(dir.join("u.rs"), "---\n[dependencies]\n'serde' = \"1\"\nitoa = \"1\"\n---\nfn main() {}\n").unwrap();
    assert_ok(&rsxtk(&dir, &["add", "u.rs", "serde", "2"]));
    assert_eq!(fs::read_to_string(dir.join("u.rs")).unwrap(), "---\n[dependencies]\nitoa = \"1\"\nserde = \"2\"\n---\nfn main() {}\n");
    assert_ok(&rsxtk(&dir, &["remove", "u.rs", "serde"]));
    assert_eq!(fs::read_to_string(dir.join("u.rs")).unwrap(), "---\n[dependencies]\nitoa = \"1\"\n---\nfn main() {}\n");
}

#[test]
fn add_and_remove_take_a_crates_sub_tables_with_it() {
    // Review B7: `[dependencies.serde.features]` stayed behind as an orphan / conflicting table.
    let dir = workdir("b7_subtable");
    let original = "---\n[dependencies]\nanyhow = \"1\"\n\n[dependencies.serde]\nversion = \"1\"\n\n[dependencies.serde.features]\nx = 1\n---\nfn main() {}\n";
    fs::write(dir.join("t.rs"), original).unwrap();
    assert_ok(&rsxtk(&dir, &["remove", "t.rs", "serde"]));
    assert_eq!(fs::read_to_string(dir.join("t.rs")).unwrap(), "---\n[dependencies]\nanyhow = \"1\"\n---\nfn main() {}\n");
}

const TWO_MEMORIES_WAT: &str = r#"(module
  (memory $a 1)
  (memory $b 1)
  (func (export "grow_both") (param i32) (result i32)
    (drop (memory.grow $a (local.get 0)))
    (memory.grow $b (local.get 0))))
"#;

/// Reads up to 100 bytes from fd 0 and writes them to fd 1.
const ECHO_WAT: &str = r#"(module
  (import "wasi_snapshot_preview1" "fd_read" (func $r (param i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "fd_write" (func $w (param i32 i32 i32 i32) (result i32)))
  (memory (export "memory") 1)
  (func (export "_start")
    (i32.store (i32.const 0) (i32.const 64)) (i32.store (i32.const 4) (i32.const 100))
    (drop (call $r (i32.const 0) (i32.const 0) (i32.const 1) (i32.const 8)))
    (i32.store (i32.const 4) (i32.load (i32.const 8)))
    (drop (call $w (i32.const 1) (i32.const 0) (i32.const 1) (i32.const 12)))))
"#;

/// A guest reads the stdin rsxtk was given ("its arguments and stdio", README). On wasmrt 4.0.0 a
/// guest's stdin was always empty (workspace letter C56); 5.0's `inherit_stdin` reads it live.
#[test]
fn a_guest_reads_its_stdin() {
    use std::io::Write;
    let dir = workdir("guest_stdin");
    fs::write(dir.join("echo.wat"), ECHO_WAT).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rsxtk")).args(["run", "echo.wat"]).current_dir(&dir)
        .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped())
        .spawn().unwrap();
    child.stdin.take().unwrap().write_all(b"hi from stdin\n").unwrap();
    let out = child.wait_with_output().unwrap();
    assert_ok(&out);
    assert_eq!(stdout(&out), "hi from stdin\n");
}

const RECURSE_WAT: &str = r#"(module
  (func $sum (export "sum") (param $n i32) (result i32)
    (if (result i32) (i32.eqz (local.get $n))
      (then (i32.const 0))
      (else (i32.add (local.get $n) (call $sum (i32.sub (local.get $n) (i32.const 1))))))))
"#;

/// Review B1 of the wasmrt switch: wasmrt's default cap of 512 frames refused recursions 1.0.1 ran
/// (wasmtime reached ~16,380), and the main thread's stack would have aborted the process long
/// before such a cap. Both depths below fail with the defaults; past the cap is a named error.
#[test]
fn a_guest_recurses_as_deep_as_on_wasmtime() {
    let dir = workdir("b1_depth");
    fs::write(dir.join("rec.wat"), RECURSE_WAT).unwrap();
    let shallow = rsxtk(&dir, &["mod", "rec.wat", "sum", "1000"]);
    assert_ok(&shallow);
    assert_eq!(stdout(&shallow).trim(), "500500");
    let deep = rsxtk(&dir, &["mod", "rec.wat", "sum", "16000"]);
    assert_ok(&deep);
    assert_eq!(stdout(&deep).trim(), "128008000");
    let too_deep = rsxtk(&dir, &["mod", "rec.wat", "sum", "100000"]);
    assert_fails(&too_deep);
    assert_eq!(too_deep.status.code(), Some(1), "an abort is not a named error:\n{}", stderr(&too_deep));
    assert!(stderr(&too_deep).contains("call stack exhausted"), "{}", stderr(&too_deep));
}

/// A guest's calls in progress count against `--max-memory` (wasmrt 5.1, letter C66 H2): on wasmrt 5.0.3
/// a module with 4,000 locals a frame held ~64 MB 2,000 calls deep under an 8 MiB budget; now it stops with
/// the named error. The same recursion runs under the default budget.
#[test]
fn the_frames_of_calls_in_progress_count_against_max_memory() {
    let dir = workdir("h2_frames");
    let wat = format!(r#"(module (func $f (export "f") (param $n i32) (result i32) (local {})
      (if (result i32) (i32.eqz (local.get $n)) (then (i32.const 0))
        (else (call $f (i32.sub (local.get $n) (i32.const 1)))))))"#, "i64 ".repeat(4000));
    fs::write(dir.join("frames.wat"), wat).unwrap();
    let capped = rsxtk(&dir, &["--max-memory", "8", "mod", "frames.wat", "f", "2000"]);
    assert_eq!(capped.status.code(), Some(1), "{}", stderr(&capped));
    assert!(stderr(&capped).contains("call stack exhausted"), "{}", stderr(&capped));
    let roomy = rsxtk(&dir, &["mod", "frames.wat", "f", "2000"]);
    assert_ok(&roomy);
    assert_eq!(stdout(&roomy).trim(), "0");
}

/// Letter C66 S1: on wasmrt 5.0.3, with `--allow-write` and a link to the outside already in the folder, a
/// guest opened `d`, renamed it away, renamed the link onto `d`, and read outside the folder through its
/// old fd. Since 5.1 the last open is refused (errno 76, NOTCAPABLE). Each step prints its number and errno
/// as two characters ('0' + n); then whatever the guest could read.
const ESCAPE_WAT: &str = r#"(module
  (import "wasi_snapshot_preview1" "path_open" (func $open (param i32 i32 i32 i32 i32 i64 i64 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "path_rename" (func $ren (param i32 i32 i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "fd_read" (func $read (param i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "fd_write" (func $write (param i32 i32 i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 64) "d")
  (data (i32.const 72) "d2")
  (data (i32.const 80) "l")
  (data (i32.const 96) "secret.txt")
  (func $rep (param $tag i32) (param $e i32)
    (i32.store8 (i32.const 200) (i32.add (i32.const 48) (local.get $tag)))
    (i32.store8 (i32.const 201) (i32.add (i32.const 48) (local.get $e)))
    (i32.store (i32.const 16) (i32.const 200)) (i32.store (i32.const 20) (i32.const 2))
    (drop (call $write (i32.const 1) (i32.const 16) (i32.const 1) (i32.const 8))))
  (func (export "_start")
    (local $e i32) (local $fd i32)
    (local.set $e (call $open (i32.const 3) (i32.const 1) (i32.const 64) (i32.const 1) (i32.const 2)
      (i64.const 0x1FFFFFFF) (i64.const 0x1FFFFFFF) (i32.const 0) (i32.const 500)))
    (call $rep (i32.const 1) (local.get $e))
    (local.set $fd (i32.load (i32.const 500)))
    (call $rep (i32.const 2) (call $ren (i32.const 3) (i32.const 64) (i32.const 1) (i32.const 3) (i32.const 72) (i32.const 2)))
    (call $rep (i32.const 3) (call $ren (i32.const 3) (i32.const 80) (i32.const 1) (i32.const 3) (i32.const 64) (i32.const 1)))
    (local.set $e (call $open (local.get $fd) (i32.const 1) (i32.const 96) (i32.const 10) (i32.const 0)
      (i64.const 0x1FFFFFFF) (i64.const 0x1FFFFFFF) (i32.const 0) (i32.const 504)))
    (call $rep (i32.const 4) (local.get $e))
    (i32.store (i32.const 16) (i32.const 300)) (i32.store (i32.const 20) (i32.const 64))
    (drop (call $read (i32.load (i32.const 504)) (i32.const 16) (i32.const 1) (i32.const 8)))
    (i32.store (i32.const 20) (i32.load (i32.const 8)))
    (drop (call $write (i32.const 1) (i32.const 16) (i32.const 1) (i32.const 8)))))
"#;

#[test]
fn a_renamed_link_does_not_take_an_open_folder_outside_the_sandbox() {
    let root = workdir("s1_escape");
    let dir = root.join("g");
    fs::create_dir_all(dir.join("d")).unwrap();
    fs::create_dir_all(root.join("victim")).unwrap();
    fs::write(root.join("victim").join("secret.txt"), "SECRETDATA").unwrap();
    symlink("../victim", &dir.join("l"), true);
    fs::write(dir.join("esc.wat"), ESCAPE_WAT).unwrap();
    let out = rsxtk(&root, &["--allow-write", "run", "g/esc.wat"]);
    assert!(!stdout(&out).contains("SECRETDATA"), "the guest read outside its folder: {}", stdout(&out));
    assert!(stdout(&out).starts_with("102030"), "with --allow-write the renames succeed: {}", stdout(&out));
    assert!(stdout(&out).contains("4|"), "the open through the re-pointed fd is NOTCAPABLE: {}", stdout(&out));
    assert_eq!(fs::read_to_string(root.join("victim").join("secret.txt")).unwrap(), "SECRETDATA");
}

#[test]
fn max_memory_is_one_budget_for_all_memories_together() {
    // Review N1 (round 2): caps were per memory, so many memories passed the setting many times.
    let dir = workdir("n1_total");
    fs::write(dir.join("m.wat"), TWO_MEMORIES_WAT).unwrap();
    // 600 pages = 37.5 MiB each: the first fits a 64 MiB budget, the second does not (-1).
    let capped = rsxtk(&dir, &["--max-memory", "64", "mod", "m.wat", "grow_both", "600"]);
    assert_ok(&capped);
    assert_eq!(stdout(&capped).trim(), "-1");
    let roomy = rsxtk(&dir, &["--max-memory", "128", "mod", "m.wat", "grow_both", "600"]);
    assert_ok(&roomy);
    assert_eq!(stdout(&roomy).trim(), "1");
}

const TABLE_WAT: &str = r#"(module
  (table 1 funcref)
  (func (export "grow") (param i32) (result i32)
    (table.grow (ref.null func) (local.get 0))))
"#;

#[test]
fn guest_tables_are_capped_by_max_memory_too() {
    // Review N1: `table.grow` took 19.5 GB of host memory under a 64 MiB cap.
    let dir = workdir("n1_tables");
    fs::write(dir.join("t.wat"), TABLE_WAT).unwrap();
    // 64 MiB / 16 = 4 Mi elements: growing by 10 million is refused (-1), by 1000 granted (old size 1).
    let refused = rsxtk(&dir, &["--max-memory", "64", "mod", "t.wat", "grow", "10000000"]);
    assert_ok(&refused);
    assert_eq!(stdout(&refused).trim(), "-1");
    let granted = rsxtk(&dir, &["--max-memory", "64", "mod", "t.wat", "grow", "1000"]);
    assert_ok(&granted);
    assert_eq!(stdout(&granted).trim(), "1");
}

#[test]
fn add_to_a_script_with_a_byte_order_mark_keeps_one_manifest() {
    // Review H2: a BOM hid the manifest, and `add` injected a second one in front of it.
    let dir = workdir("h2_bom");
    fs::write(dir.join("b.rs"), "\u{feff}---\n[dependencies]\n---\nfn main() {}\n").unwrap();
    assert_ok(&rsxtk(&dir, &["add", "b.rs", "anyhow", "1"]));
    let text = fs::read_to_string(dir.join("b.rs")).unwrap();
    assert_eq!(text, "---\n[dependencies]\nanyhow = \"1\"\n---\nfn main() {}\n");
}

#[test]
fn add_refuses_text_before_the_manifest_and_keeps_the_file() {
    // Review H2: a line before `---` made `add` inject a second manifest (exit 0).
    let dir = workdir("h2_leading");
    let original = "// note\n---\n[dependencies]\n---\nfn main() {}\n";
    fs::write(dir.join("l.rs"), original).unwrap();
    let out = rsxtk(&dir, &["add", "l.rs", "anyhow", "1"]);
    assert_fails(&out);
    assert!(stderr(&out).contains("manifest must start the file"), "{}", stderr(&out));
    assert_eq!(fs::read_to_string(dir.join("l.rs")).unwrap(), original);
}

#[test]
fn fmt_of_an_unclosed_manifest_fails_without_a_panic() {
    // Review H3: `---` without a closing fence indexed past the end (exit 101).
    let dir = workdir("h3_unclosed");
    fs::write(dir.join("a.rs"), "---\nfn main(){}\n").unwrap();
    let out = rsxtk(&dir, &["fmt", "a.rs"]);
    assert_eq!(out.status.code(), Some(1), "stderr:\n{}", stderr(&out));
    assert!(stderr(&out).contains("Manifest block is incomplete"), "{}", stderr(&out));
}

#[test]
fn init_refuses_to_overwrite_an_existing_file() {
    // Review H4: `init keep` replaced keep.rs with the template.
    let dir = workdir("h4_init");
    fs::write(dir.join("keep.rs"), "precious").unwrap();
    let out = rsxtk(&dir, &["init", "keep"]);
    assert_fails(&out);
    assert!(stderr(&out).contains("already exists"), "{}", stderr(&out));
    assert_eq!(fs::read_to_string(dir.join("keep.rs")).unwrap(), "precious");
    assert_fails(&rsxtk(&dir, &["initmod", "keep"]));
    assert_eq!(fs::read_to_string(dir.join("keep.rs")).unwrap(), "precious");
}

#[test]
fn fmt_leaves_a_users_rs_tmp_file_alone() {
    // Review H5: fmt wrote and then deleted a fixed `<name>.rs.tmp`.
    let dir = workdir("h5_tmp");
    fs::write(dir.join("x.rs"), "---\n[dependencies]\n---\nfn main(){}\n").unwrap();
    fs::write(dir.join("x.rs.tmp"), "user data").unwrap();
    assert_ok(&rsxtk(&dir, &["fmt", "x.rs"]));
    assert_eq!(fs::read_to_string(dir.join("x.rs.tmp")).unwrap(), "user data");
}

const GROW_WAT: &str = r#"(module
  (memory 1)
  (func (export "grow") (param i32) (result i32)
    (memory.grow (local.get 0))))
"#;

#[test]
fn guest_memory_is_capped_by_max_memory() {
    // Review H6 (owner: a memory cap, no time limit): memory.grow took gigabytes unchecked.
    let dir = workdir("h6_memory");
    fs::write(dir.join("grow.wat"), GROW_WAT).unwrap();
    // 1000 pages = 62.5 MiB: refused (-1) under a 16 MiB cap, granted (old size 1) under the default.
    let capped = rsxtk(&dir, &["--max-memory", "16", "mod", "grow.wat", "grow", "1000"]);
    assert_ok(&capped);
    assert_eq!(stdout(&capped).trim(), "-1");
    let default = rsxtk(&dir, &["mod", "grow.wat", "grow", "1000"]);
    assert_ok(&default);
    assert_eq!(stdout(&default).trim(), "1");
    // The default cap is 4096 MiB: 65536 pages (4 GiB) more are refused.
    let huge = rsxtk(&dir, &["mod", "grow.wat", "grow", "65536"]);
    assert_ok(&huge);
    assert_eq!(stdout(&huge).trim(), "-1");
}

#[test]
fn optimize_refuses_an_invalid_module_and_writes_nothing() {
    // Review H8: walrus panicked (exit 101) on some invalid modules; they are validated first now.
    let dir = workdir("h8_optimize");
    // Parses as wasm, but the function returns an i64 where an i32 is declared.
    fs::write(dir.join("bad.wasm"), wat::parse_str("(module (func (result i32) i64.const 1))").unwrap()).unwrap();
    let out = rsxtk(&dir, &["optimize", "-i", "bad.wasm", "-o", "out.wasm"]);
    assert_eq!(out.status.code(), Some(1), "stderr:\n{}", stderr(&out));
    assert!(stderr(&out).contains("not a valid WebAssembly module"), "{}", stderr(&out));
    assert!(!dir.join("out.wasm").exists());
}

#[test]
fn convert_refuses_to_overwrite_its_input() {
    // Review H9: `convert e.wasm -o e.wasm` replaced the binary with WAT text.
    let dir = workdir("h9_convert");
    let bytes = wat::parse_str(LIB_WAT).unwrap();
    fs::write(dir.join("e.wasm"), &bytes).unwrap();
    let out = rsxtk(&dir, &["convert", "e.wasm", "-o", "e.wasm"]);
    assert_fails(&out);
    assert!(stderr(&out).contains("is the input file"), "{}", stderr(&out));
    assert_eq!(fs::read(dir.join("e.wasm")).unwrap(), bytes);
}

#[test]
fn a_truncated_script_cache_is_rebuilt() {
    // Review H10: a half-written cached module counted as fresh and failed on every run.
    let dir = workdir("h10_cache");
    fs::write(dir.join("hello.rs"), SCRIPT).unwrap();
    assert_ok(&rsxtk(&dir, &["run", "hello.rs"]));
    let cached = dir.join(".tk/hello/hello.wasm");
    let file = fs::OpenOptions::new().write(true).open(&cached).unwrap();
    file.set_len(100).unwrap();
    drop(file);
    let out = rsxtk(&dir, &["run", "hello.rs"]);
    assert_ok(&out);
    assert_eq!(stdout(&out), "script ran\n");
}

#[test]
fn add_refuses_an_invalid_crate_name_or_version() {
    // Review H11: names and versions went into the manifest unchecked (quotes, line breaks).
    let dir = workdir("h11_names");
    fs::write(dir.join("s.rs"), SCRIPT).unwrap();
    let bad_name = rsxtk(&dir, &["add", "s.rs", "evil\"\n[x]", "1"]);
    assert_fails(&bad_name);
    assert!(stderr(&bad_name).contains("not a valid crate name"), "{}", stderr(&bad_name));
    let bad_version = rsxtk(&dir, &["add", "s.rs", "anyhow", "1\"\nx = \"2"]);
    assert_fails(&bad_version);
    assert!(stderr(&bad_version).contains("not a valid version"), "{}", stderr(&bad_version));
    assert_eq!(fs::read_to_string(dir.join("s.rs")).unwrap(), SCRIPT);
}

#[test]
fn mod_refuses_extra_arguments() {
    // Review H13: `mod lib.wat add 1 2 3` silently dropped the 3.
    let dir = workdir("h13_mod_extra");
    fs::write(dir.join("lib.wat"), LIB_WAT).unwrap();
    let out = rsxtk(&dir, &["mod", "lib.wat", "add", "1", "2", "3"]);
    assert_fails(&out);
    assert!(stderr(&out).contains("takes 2 argument(s); 3 were given"), "{}", stderr(&out));
}

// --- below-the-floor items of the wasmrt switch review (A1–A7) ---

/// A module whose start function writes "started" and then exits with `$status`, or returns when
/// `$status` is -1; it exports `add`.
fn start_wat(status: i32) -> String {
    format!(r#"(module
  (import "wasi_snapshot_preview1" "fd_write" (func $fd_write (param i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "proc_exit" (func $proc_exit (param i32)))
  (memory 1)
  (data (i32.const 16) "started\n")
  (func $s
    (i32.store (i32.const 0) (i32.const 16))
    (i32.store (i32.const 4) (i32.const 8))
    (drop (call $fd_write (i32.const 1) (i32.const 0) (i32.const 1) (i32.const 8)))
    (if (i32.ge_s (i32.const {status}) (i32.const 0)) (then (call $proc_exit (i32.const {status})))))
  (start $s)
  (func (export "add") (param i32 i32) (result i32) (i32.add (local.get 0) (local.get 1))))
"#)
}

#[test]
fn mod_and_info_report_a_closed_stdout_instead_of_panicking() {
    // Review A1: `println!` panicked when stdout was closed.
    let dir = workdir("a1_closed_stdout");
    fs::write(dir.join("lib.wat"), LIB_WAT).unwrap();
    for args in [&["mod", "lib.wat", "add", "2", "3"][..], &["info", "lib.wat"][..]] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rsxtk")).args(args).current_dir(&dir)
            .stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
        drop(child.stdout.take());
        let out = child.wait_with_output().unwrap();
        assert_fails(&out);
        assert!(stderr(&out).contains("could not write to stdout"), "{:?}: {}", args, stderr(&out));
        assert!(!stderr(&out).contains("panicked"), "{:?}: {}", args, stderr(&out));
    }
}

#[test]
fn an_exit_in_the_start_function_is_the_guests_exit_status() {
    // Review A2: proc_exit in a start function was "host function trapped".
    let dir = workdir("a2_start_exit");
    fs::write(dir.join("zero.wat"), start_wat(0)).unwrap();
    fs::write(dir.join("three.wat"), start_wat(3)).unwrap();
    for cmd in [&["run", "zero.wat"][..], &["mod", "zero.wat", "add", "1", "2"][..]] {
        let out = rsxtk(&dir, cmd);
        assert_ok(&out);
        assert_eq!(stdout(&out), "started\n", "{:?}", cmd);
    }
    for cmd in [&["run", "three.wat"][..], &["mod", "three.wat", "add", "1", "2"][..]] {
        let out = rsxtk(&dir, cmd);
        assert_fails(&out);
        assert!(stderr(&out).contains("Exited status: 3"), "{:?}: {}", cmd, stderr(&out));
        assert!(!stderr(&out).contains("trapped"), "{:?}: {}", cmd, stderr(&out));
    }
}

#[test]
fn mod_checks_the_call_before_the_start_function_runs() {
    // Review A3: the start function ran before `mod` found the function missing or an argument bad.
    let dir = workdir("a3_mod_checks_first");
    fs::write(dir.join("s.wat"), start_wat(-1)).unwrap();
    for cmd in [&["mod", "s.wat", "nosuch"][..], &["mod", "s.wat", "add", "x", "2"][..], &["mod", "s.wat", "add", "1"][..]] {
        let out = rsxtk(&dir, cmd);
        assert_fails(&out);
        assert!(!stdout(&out).contains("started"), "{:?}: {}", cmd, stdout(&out));
    }
    let out = rsxtk(&dir, &["mod", "s.wat", "add", "1", "2"]);
    assert_ok(&out);
    assert_eq!(stdout(&out), "started\n3\n");
}

#[test]
fn mod_names_an_argument_that_does_not_parse() {
    // Review A4: "invalid digit found in string", with no word of which argument.
    let dir = workdir("a4_bad_argument");
    fs::write(dir.join("lib.wat"), LIB_WAT).unwrap();
    let out = rsxtk(&dir, &["mod", "lib.wat", "add", "2", "x3"]);
    assert_fails(&out);
    assert!(stderr(&out).contains("Invalid argument for parameter 1 (i32): 'x3'"), "{}", stderr(&out));
}

#[test]
fn mod_prints_v128_and_reference_results_as_1_0_did() {
    // Review A5: 1.0 printed `V128(<decimal>)` and `FuncRef(None)`; the switch printed hex.
    let dir = workdir("a5_mod_results");
    fs::write(dir.join("r.wat"), r#"(module
  (func $f (export "v") (result v128) (v128.const i64x2 0x102 1))
  (func (export "nf") (result funcref) (ref.null func))
  (func (export "ne") (result externref) (ref.null extern))
  (elem declare func $f)
  (func (export "f") (result funcref) (ref.func $f)))
"#).unwrap();
    for (func, want) in [("v", "V128(18446744073709551874)"), ("nf", "FuncRef(None)"), ("ne", "ExternRef(None)"), ("f", "FuncRef(Some(..))")] {
        let out = rsxtk(&dir, &["mod", "r.wat", func]);
        assert_ok(&out);
        assert_eq!(stdout(&out).trim(), want, "{}", func);
    }
}

#[test]
fn a_wat_error_on_a_long_line_is_printed_short() {
    // Review A6: the error quoted the whole source line (2 MB for a 2 MB line).
    let dir = workdir("a6_long_wat_line");
    let wat = format!("(module (func (call ${})))\n", "a".repeat(300_000));
    fs::write(dir.join("long.wat"), wat).unwrap();
    for cmd in [&["run", "long.wat"][..], &["convert", "long.wat"][..]] {
        let out = rsxtk(&dir, cmd);
        assert_fails(&out);
        assert!(stderr(&out).len() < 2_000, "{:?}: {} bytes", cmd, stderr(&out).len());
        assert!(stderr(&out).contains("characters in all"), "{:?}: {}", cmd, stderr(&out));
    }
}

#[cfg(unix)]
#[test]
fn a_wasm_file_is_refused_on_its_first_bytes() {
    // Review A7: a .wasm was read whole before its magic was checked. A FIFO that writes four
    // bytes and then stays open shows it: reading it whole would wait until the writer closes.
    let dir = workdir("a7_magic_first");
    let fifo = dir.join("x.wasm");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let writer = {
        let fifo = fifo.clone();
        std::thread::spawn(move || {
            use std::io::Write;
            let mut f = fs::OpenOptions::new().write(true).open(fifo).unwrap();
            let _ = f.write_all(b"junk");
            std::thread::sleep(std::time::Duration::from_secs(20));
        })
    };
    let mut child = Command::new(env!("CARGO_BIN_EXE_rsxtk")).args(["run", "x.wasm"]).current_dir(&dir)
        .stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
    let started = std::time::Instant::now();
    while child.try_wait().unwrap().is_none() {
        if started.elapsed() > std::time::Duration::from_secs(10) {
            let _ = child.kill();
            panic!("rsxtk read the whole .wasm before checking its magic");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let out = child.wait_with_output().unwrap();
    assert_fails(&out);
    assert!(stderr(&out).contains("bad magic"), "{}", stderr(&out));
    drop(writer);
}

#[test]
fn info_names_reference_types_as_1_0_did() {
    // Review B of the wasmrt switch: `info` printed wasmrt's `funcref` where 1.0 printed `(ref null func)`.
    let dir = workdir("b_info_ref_types");
    fs::write(dir.join("r.wat"), r#"(module
  (func (export "f") (param funcref externref) (result i32) (i32.const 1)))
"#).unwrap();
    let out = rsxtk(&dir, &["info", "r.wat"]);
    assert_ok(&out);
    assert!(stdout(&out).contains("  - f((ref null func), (ref null extern)) -> i32"), "{}", stdout(&out));
}

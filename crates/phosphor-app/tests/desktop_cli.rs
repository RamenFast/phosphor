// SPDX-License-Identifier: GPL-3.0-or-later
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use serde_json::Value;

// The JSON Schema keywords published by outputs.render and outputs.bench.
fn schema_accepts(value: &Value, schema: &Value) -> bool {
    if let Some(kind) = schema.get("type") {
        let matches = |kind: &Value| match kind.as_str().unwrap() {
            "object" => value.is_object(), "array" => value.is_array(),
            "string" => value.is_string(), "boolean" => value.is_boolean(),
            "number" => value.is_number(), "integer" => value.is_i64() || value.is_u64(),
            "null" => value.is_null(), other => panic!("untested schema type: {other}"),
        };
        if !kind.as_array().map_or_else(|| matches(kind), |kinds| kinds.iter().any(matches)) {
            return false;
        }
    }
    if schema.get("const").is_some_and(|constant| constant != value)
        || schema.get("enum").is_some_and(|choices| !choices.as_array().unwrap().contains(value)) {
        return false;
    }
    if let Some(fields) = value.as_object() {
        if schema.get("required").is_some_and(|required| required.as_array().unwrap()
            .iter().any(|key| !fields.contains_key(key.as_str().unwrap()))) {
            return false;
        }
        for (key, field) in fields {
            if let Some(property) = schema.get("properties").and_then(|p| p.get(key)) {
                if !schema_accepts(field, property) { return false; }
            } else if let Some(additional) = schema.get("additionalProperties")
                && (additional == false || !schema_accepts(field, additional)) {
                return false;
            }
        }
    }
    if let (Some(values), Some(items)) = (value.as_array(), schema.get("items"))
        && !values.iter().all(|value| schema_accepts(value, items)) {
        return false;
    }
    if let Some(condition) = schema.get("if") {
        let branch = if schema_accepts(value, condition) { "then" } else { "else" };
        if let Some(branch) = schema.get(branch) { return schema_accepts(value, branch); }
    }
    true
}

fn command() -> Command {
    // timeout owns a process group, including ffmpeg grandchildren on a hang.
    let mut command = Command::new("/usr/bin/timeout");
    command.args(["--kill-after=2s", "30s", env!("CARGO_BIN_EXE_phosphor")]);
    command.env("PHOSPHOR_CTL_SOCKET", "/nonexistent/phosphor-desktop-test.sock");
    command
}

fn envelope(output: &Output, code: i32) -> serde_json::Value {
    assert_eq!(output.status.code(), Some(code), "stderr: {}\nstdout: {}",
        String::from_utf8_lossy(&output.stderr), String::from_utf8_lossy(&output.stdout));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["tool"], "phosphor");
    for key in ["version", "ts"] {
        assert!(value[key].as_str().is_some_and(|s| !s.is_empty()), "{key}: {value}");
    }
    assert!(value["ts"].as_str().unwrap().ends_with('Z'), "{value}");
    if code != 0 {
        assert_eq!(value["status"], "error");
        for key in ["error", "fix"] {
            assert!(value[key].as_str().is_some_and(|s| !s.is_empty()), "{key}: {value}");
        }
    }
    value
}

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let base = std::env::var_os("JCODE_SCRATCH_DIR")
            .map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let dir = base.join(format!("phosphor-cli-{}-{}", std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    fn command(&self) -> Command {
        let mut command = command();
        command.env("XDG_CONFIG_HOME", self.0.join("config"));
        command.env("TMPDIR", &self.0);
        command
    }

    fn wav(&self, seconds: u32) -> PathBuf {
        use std::io::Write;
        let path = self.0.join("silence.wav");
        let rate = 48000u32;
        let bytes = rate * seconds * 4;
        let mut file = std::fs::File::create(&path).unwrap();
        file.write_all(b"RIFF").unwrap();
        file.write_all(&(bytes + 36).to_le_bytes()).unwrap();
        file.write_all(b"WAVEfmt \x10\0\0\0\x01\0\x02\0").unwrap();
        file.write_all(&rate.to_le_bytes()).unwrap();
        file.write_all(&(rate * 4).to_le_bytes()).unwrap();
        file.write_all(b"\x04\0\x10\0data").unwrap();
        file.write_all(&bytes.to_le_bytes()).unwrap();
        file.set_len(u64::from(bytes) + 44).unwrap();
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

fn render(fixture: &Fixture, input: &Path, output: &Path) -> Command {
    let mut command = fixture.command();
    command.arg("render").arg(input).arg(output)
        .args(["--renderer", "cpu", "--size", "32x32", "--rate", "48000"]);
    command
}

fn bad_arguments(args: &[&str]) {
    let output = command().args(args).output().unwrap();
    assert_eq!(output.status.code(), Some(3), "{args:?}: {}",
               String::from_utf8_lossy(&output.stderr));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|e| panic!("{args:?}: {e}: {:?}", output.stdout));
    assert_eq!(value["status"], "error", "{args:?}");
    assert_eq!(value["tool"], "phosphor");
    for key in ["version", "ts", "error", "fix"] {
        assert!(value[key].as_str().is_some_and(|s| !s.is_empty()), "{args:?}: {key}");
    }
}

#[test]
fn real_tiny_render_and_error_envelopes_match_published_schema() {
    let fixture = Fixture::new();
    let input = fixture.wav(1);
    let output = fixture.0.join("tiny.mp4");
    let dump = fixture.0.join("frame.ppm");
    let result = render(&fixture, &input, &output)
        .args(["--dump-frame", &format!("0:{}", dump.display())]).output().unwrap();
    let value = envelope(&result, 0);
    assert_eq!(value["status"], "ok");
    assert_eq!(value["frames"], 60);
    assert_eq!(value["output"], output.to_str().unwrap());
    assert!(std::fs::metadata(output).unwrap().len() > 100);
    assert!(std::fs::read(dump).unwrap().starts_with(b"P6\n32 32\n255\n"));

    let schema = envelope(&command().arg("schema").output().unwrap(), 0);
    let error = envelope(&command().arg("render").output().unwrap(), 3);
    let render_schema = &schema["outputs"]["render"];
    for object in [&value, &error] {
        assert!(schema_accepts(object, render_schema), "{object}");
    }
    for key in ["frames", "output", "status", "ts"] {
        let mut missing = value.clone();
        missing.as_object_mut().unwrap().remove(key);
        assert!(!schema_accepts(&missing, render_schema), "missing {key} accepted");
    }
    let mut wrong_type = value.clone();
    wrong_type["frames"] = serde_json::json!("60");
    assert!(!schema_accepts(&wrong_type, render_schema));
    let mut no_fix = error.clone();
    no_fix.as_object_mut().unwrap().remove("fix");
    assert!(!schema_accepts(&no_fix, render_schema));
    assert!(schema["verbs"]["render"]["flags"]["--dump-frame"]
        .as_str().unwrap().contains("PPM"));
}

#[test]
fn encoder_failure_does_not_wait_on_blocked_decoder() {
    let fixture = Fixture::new();
    let input = fixture.wav(30);
    let output = fixture.0.join("absent/out.mp4");
    let value = envelope(&render(&fixture, &input, &output).output().unwrap(), 4);
    assert!(value["error"].as_str().unwrap().contains("encode failed"), "{value}");
}

#[test]
fn verbose_decoder_and_encoder_cannot_fill_stderr_and_deadlock() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new();
    let input = fixture.wav(1);
    let output = fixture.0.join("verbose.mp4");
    let wrapper = fixture.0.join("ffmpeg");
    std::fs::write(&wrapper,
        "#!/bin/sh\n/usr/bin/head -c 262144 /dev/zero >&2\nexec /usr/bin/ffmpeg \"$@\"\n").unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o700)).unwrap();
    let value = envelope(&render(&fixture, &input, &output)
        .env("PATH", &fixture.0).output().unwrap(), 0);
    assert_eq!(value["frames"], 60);
}

#[test]
fn missing_decoder_and_dump_write_failure_are_actionable() {
    let fixture = Fixture::new();
    let input = fixture.wav(1);
    let output = fixture.0.join("out.mp4");
    let value = envelope(&render(&fixture, &input, &output)
        .env("PATH", &fixture.0).output().unwrap(), 4);
    assert!(value["error"].as_str().unwrap().contains("ffmpeg decode"));
    let dump = format!("0:{}/absent/frame.ppm", fixture.0.display());
    let value = envelope(&render(&fixture, &input, &output)
        .args(["--dump-frame", &dump]).output().unwrap(), 4);
    assert!(value["error"].as_str().unwrap().contains("dump-frame failed"));
    let value = envelope(&render(&fixture, &input, &output)
        .args(["--dump-frame", "0:/dev/full"]).output().unwrap(), 4);
    assert!(value["error"].as_str().unwrap().contains("dump-frame failed"));
}

#[test]
fn nonstandard_sample_rate_preserves_sixty_frames_per_second() {
    let fixture = Fixture::new();
    let input = fixture.wav(1);
    let output = fixture.0.join("fractional.mp4");
    let value = envelope(&render(&fixture, &input, &output)
        .args(["--rate", "48059", "--json"]).output().unwrap(), 0);
    assert_eq!(value["frames"], 60);
}

#[test]
fn benchmark_missing_decoder_returns_partial_report_and_exit_four() {
    let fixture = Fixture::new();
    let wav = fixture.wav(1);
    let signals = fixture.0.join("phosphor-bench-rust");
    std::fs::create_dir(&signals).unwrap();
    for name in ["sweep", "chaos"] {
        std::fs::copy(&wav, signals.join(format!("signal-{name}.wav"))).unwrap();
    }
    let value = envelope(&fixture.command().args(["bench", "--seconds", "1", "--json"])
        .env("PATH", &fixture.0).output().unwrap(), 4);
    assert_eq!(value["all_gates_pass"], false);
    assert!(value["runs"].as_array().unwrap().is_empty());
    assert_eq!(value["errors"].as_array().unwrap().len(), 7);
    assert!(!value["gates"].as_object().unwrap().is_empty());
    let schema = envelope(&command().arg("schema").output().unwrap(), 0);
    assert!(schema_accepts(&value, &schema["outputs"]["bench"]), "{value}");
    let mut invalid = value.clone();
    invalid["errors"][0]["error"] = serde_json::json!(false);
    assert!(!schema_accepts(&invalid, &schema["outputs"]["bench"]));
}

#[test]
fn unavailable_socket_and_unbuilt_offline_probe_keep_exit_two() {
    envelope(&command().arg("tap").output().unwrap(), 2);
    envelope(&command().args(["probe", "--at", "1"]).output().unwrap(), 2);
    let value = envelope(&command().arg("probe").output().unwrap(), 0);
    assert_eq!(value["running"], false);
}

#[test]
fn probe_and_tap_reject_unknown_or_incomplete_options_before_connecting() {
    for verb in ["probe", "tap"] {
        for tail in [vec!["--nonsuchflag"], vec!["--socket"],
                     vec!["--socket", "--json"], vec!["--socket", ""],
                     vec!["stray"]] {
            let mut args = vec![verb];
            args.extend(tail);
            bad_arguments(&args);
        }
    }
}

#[test]
fn render_rejects_invalid_arguments_with_actionable_errors() {
    for tail in [vec![], vec!["in.wav", "out.mp4", "--rate", "0"],
                 vec!["in.wav", "out.mp4", "--rate", "59"],
                 vec!["in.wav", "out.mp4", "--size", "0x720"],
                 vec!["in.wav", "out.mp4", "--size", "721x720"],
                 vec!["in.wav", "out.mp4", "--output", "yaml"],
                 vec!["in.wav", "out.mp4", "--output"],
                 vec!["/nonexistent/input.wav", "out.mp4"]] {
        let mut args = vec!["render"];
        args.extend(tail);
        bad_arguments(&args);
    }
}

#[test]
fn bench_rejects_invalid_duration_and_output_before_running() {
    for tail in [vec!["--seconds", "zzz"], vec!["--seconds", "0"],
                 vec!["--seconds"], vec!["--output", "yaml"], vec!["--output"]] {
        let mut args = vec!["bench"];
        args.extend(tail);
        bad_arguments(&args);
    }
}

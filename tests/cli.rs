//! Integration tests for the CLI add flow against a stubbed `gsettings`.

use std::env;
use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use gtk::glib::{Variant, VariantTy};

const BIN: &str = env!("CARGO_BIN_EXE_gweather-add-loc");

const GSETTINGS_STUB: &str = r#"#!/bin/sh
case "$1" in
    get)
        cat "$STUB_STATE/current"
        ;;
    set)
        if [ -n "${STUB_FAIL_SET:-}" ]; then
            echo "stub gsettings: write refused" >&2
            exit 1
        fi
        printf '%s' "$4" > "$STUB_STATE/written"
        ;;
    *)
        echo "unexpected gsettings call: $*" >&2
        exit 1
        ;;
esac
"#;

static NEXT_ID: AtomicU32 = AtomicU32::new(0);

struct Sandbox {
    root: PathBuf,
    bin: PathBuf,
    state: PathBuf,
}

impl Sandbox {
    fn new() -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let root = env::temp_dir().join(format!("gweather-add-loc-{}-{id}", std::process::id()));
        let bin = root.join("bin");
        let state = root.join("state");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(&state).unwrap();
        let sandbox = Self { root, bin, state };
        sandbox.write_stub("gsettings", GSETTINGS_STUB);
        sandbox.write_stub("flatpak", "#!/bin/sh\nexit 1\n");
        sandbox.write_stub("pkill", "#!/bin/sh\nexit 0\n");
        sandbox.write_stub(
            "gnome-weather",
            "#!/bin/sh\ntouch \"$STUB_STATE/restarted\"\n",
        );
        sandbox.set_current("[]\n");
        sandbox
    }

    fn write_stub(&self, name: &str, body: &str) {
        let path = self.bin.join(name);
        fs::write(&path, body).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn set_current(&self, text: &str) {
        fs::write(self.state.join("current"), text).unwrap();
    }

    fn written(&self) -> String {
        fs::read_to_string(self.state.join("written")).unwrap()
    }

    /// `Store::restart_weather` sleeps before spawning, so poll for the marker.
    fn wait_for_restart(&self) -> bool {
        for _ in 0..40 {
            if self.state.join("restarted").exists() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        false
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(BIN);
        let path = format!(
            "{}:{}",
            self.bin.display(),
            env::var("PATH").unwrap_or_default()
        );
        cmd.args(args)
            .env("PATH", path)
            .env("STUB_STATE", &self.state)
            .env_remove("STUB_FAIL_SET");
        cmd
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().expect("run binary")
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn entries(text: &str) -> Vec<(String, f64, f64)> {
    let ty = VariantTy::new("av").expect("valid variant type");
    let root = Variant::parse(Some(ty), text).expect("valid av text");
    assert!(root.is_normal_form());
    (0..root.n_children())
        .map(|i| {
            let entry = root.child_value(i).as_variant().expect("boxed entry");
            assert_eq!(entry.child_value(0).get::<u32>(), Some(2));
            let payload = entry.child_value(1).as_variant().expect("payload");
            let name = payload.child_value(0).str().expect("name").to_string();
            let coords = payload.child_value(3);
            assert_eq!(coords.n_children(), 1);
            let pair = coords.child_value(0);
            let lat = pair.child_value(0).get::<f64>().expect("lat").to_degrees();
            let lon = pair.child_value(1).get::<f64>().expect("lon").to_degrees();
            (name, lat, lon)
        })
        .collect()
}

#[test]
fn adds_location_to_empty_list() {
    let sandbox = Sandbox::new();
    let out = sandbox.run(&["--no-restart", "Berlin", "52.52", "13.405"]);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("Successfully added 'Berlin'"));

    let entries = entries(&sandbox.written());
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].0, "Berlin");
    assert!((entries[0].1 - 52.52).abs() < 1e-6);
    assert!((entries[0].2 - 13.405).abs() < 1e-6);
}

#[test]
fn inserts_at_top_and_preserves_existing_entries() {
    let sandbox = Sandbox::new();
    let first = sandbox.run(&["--no-restart", "Berlin", "52.52", "13.405"]);
    assert!(first.status.success());
    sandbox.set_current(&sandbox.written());

    let name = "Zürich \"O'Brien\" & <x>";
    let out = sandbox.run(&["--no-restart", name, "47.37", "8.54"]);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let entries = entries(&sandbox.written());
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].0, name);
    assert!((entries[0].1 - 47.37).abs() < 1e-6);
    assert!((entries[0].2 - 8.54).abs() < 1e-6);
    assert_eq!(entries[1].0, "Berlin");
    assert!((entries[1].1 - 52.52).abs() < 1e-6);
    assert!((entries[1].2 - 13.405).abs() < 1e-6);
}

#[test]
fn no_restart_skips_weather_restart() {
    let sandbox = Sandbox::new();
    let out = sandbox.run(&["--no-restart", "Berlin", "52.52", "13.405"]);
    assert!(out.status.success());
    assert!(!String::from_utf8_lossy(&out.stdout).contains("Restarting"));
    assert!(!sandbox.state.join("restarted").exists());
}

#[test]
fn restarts_weather_after_adding() {
    let sandbox = Sandbox::new();
    let out = sandbox.run(&["Berlin", "52.52", "13.405"]);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("Restarting GNOME Weather..."),
        "stdout: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(sandbox.wait_for_restart(), "gnome-weather was not started");
}

#[test]
fn failed_write_returns_failure() {
    let sandbox = Sandbox::new();
    let out = sandbox
        .command(&["--no-restart", "Berlin", "52.52", "13.405"])
        .env("STUB_FAIL_SET", "1")
        .output()
        .expect("run binary");
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Error:"), "stderr: {stderr}");
    assert!(stderr.contains("write refused"), "stderr: {stderr}");
    assert!(!sandbox.state.join("written").exists());
}

#[test]
fn invalid_coordinates_return_failure() {
    let sandbox = Sandbox::new();
    let out = sandbox.run(&["--no-restart", "Berlin", "abc", "13.405"]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Error:"), "stderr: {stderr}");
    assert!(stderr.contains("numbers"), "stderr: {stderr}");
}

#[test]
fn non_utf8_argument_returns_failure() {
    let sandbox = Sandbox::new();
    let out = sandbox
        .command(&[])
        .arg(OsString::from_vec(vec![0xff]))
        .output()
        .expect("run binary");
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Error:"), "stderr: {stderr}");
    assert!(stderr.contains("UTF-8"), "stderr: {stderr}");
}

#![allow(dead_code)]

use std::path::Path;

pub fn copy_fixture(name: &str) -> tempfile::TempDir {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name);
    let dir = tempfile::tempdir().unwrap();
    copy_dir(&source, dir.path());
    dir
}

pub fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

pub fn protodactyl(dir: &Path) -> assert_cmd::Command {
    let mut c = assert_cmd::Command::cargo_bin("protodactyl").unwrap();
    c.current_dir(dir);
    c
}

pub fn json_out(o: &std::process::Output) -> serde_json::Value {
    serde_json::from_slice(&o.stdout).unwrap()
}

pub fn fixture_path(rel: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(rel)
}

pub fn read_tree(dir: impl AsRef<Path>) -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    collect_tree(dir.as_ref(), "", &mut files);
    files.sort();
    files
}

fn collect_tree(dir: &Path, prefix: &str, out: &mut Vec<(String, Vec<u8>)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().to_string_lossy().into_owned();
        let key = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        if entry.file_type().unwrap().is_dir() {
            collect_tree(&entry.path(), &key, out);
        } else {
            out.push((key, std::fs::read(entry.path()).unwrap()));
        }
    }
}

pub fn fake_flutter_name() -> &'static str {
    if cfg!(windows) {
        "fake_flutter.bat"
    } else {
        "fake_flutter"
    }
}

pub fn path_flutter_name() -> &'static str {
    if cfg!(windows) {
        "flutter.bat"
    } else {
        "flutter"
    }
}

#[derive(Default)]
pub struct FakeFlutter {
    record: Option<std::path::PathBuf>,
    out: Option<std::path::PathBuf>,
    copies: Vec<(std::path::PathBuf, String)>,
    lines: usize,
    exit: i32,
    sleep: u32,
}

impl FakeFlutter {
    pub fn new() -> FakeFlutter {
        FakeFlutter::default()
    }

    pub fn record(mut self, file: &Path) -> FakeFlutter {
        self.record = Some(file.to_path_buf());
        self
    }

    pub fn out(mut self, dir: &Path) -> FakeFlutter {
        self.out = Some(dir.to_path_buf());
        self
    }

    pub fn copy(mut self, source: &Path, name: &str) -> FakeFlutter {
        self.copies.push((source.to_path_buf(), name.to_string()));
        self
    }

    pub fn lines(mut self, count: usize) -> FakeFlutter {
        self.lines = count;
        self
    }

    pub fn exit(mut self, code: i32) -> FakeFlutter {
        self.exit = code;
        self
    }

    pub fn sleep(mut self, seconds: u32) -> FakeFlutter {
        self.sleep = seconds;
        self
    }

    pub fn install(&self, bin: &Path, name: &str) -> std::path::PathBuf {
        let path = bin.join(name);
        std::fs::write(&path, self.body()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        path
    }

    #[cfg(windows)]
    fn body(&self) -> String {
        let win = |p: &Path| p.display().to_string().replace('/', "\\");
        let mut text = String::from("@echo off\r\n");
        if let Some(record) = &self.record {
            let record = win(record);
            text.push_str(&format!("echo ARGS=%* >> \"{record}\"\r\n"));
            text.push_str(&format!("echo CWD=%CD% >> \"{record}\"\r\n"));
            text.push_str(&format!(
                "echo SUPPRESS=%FLUTTER_SUPPRESS_ANALYTICS% >> \"{record}\"\r\n"
            ));
            if let Some(out) = &self.out {
                let defines = win(&out.join("defines.json"));
                text.push_str(&format!(
                    "echo DEFINES_BEGIN >> \"{record}\"\r\nif exist \"{defines}\" type \"{defines}\" >> \"{record}\"\r\necho. >> \"{record}\"\r\necho DEFINES_END >> \"{record}\"\r\n"
                ));
            }
        }
        if self.lines > 0 {
            text.push_str(&format!(
                "for /L %%i in (1,1,{}) do echo log line %%i\r\n",
                self.lines
            ));
        }
        if let Some(out) = &self.out {
            for (source, name) in &self.copies {
                text.push_str(&format!(
                    "copy /Y \"{}\" \"{}\" >nul\r\n",
                    win(source),
                    win(&out.join(name))
                ));
            }
        }
        if self.sleep > 0 {
            text.push_str(&format!("ping -n {} 127.0.0.1 >nul\r\n", self.sleep + 1));
        }
        text.push_str(&format!("exit /b {}\r\n", self.exit));
        text
    }

    #[cfg(not(windows))]
    fn body(&self) -> String {
        let mut text = String::from("#!/bin/sh\n");
        if let Some(record) = &self.record {
            let record = record.display();
            text.push_str(&format!("echo \"ARGS=$*\" >> \"{record}\"\n"));
            text.push_str(&format!("echo \"CWD=$(pwd)\" >> \"{record}\"\n"));
            text.push_str(&format!(
                "echo \"SUPPRESS=$FLUTTER_SUPPRESS_ANALYTICS\" >> \"{record}\"\n"
            ));
            if let Some(out) = &self.out {
                let defines = out.join("defines.json");
                let defines = defines.display();
                text.push_str(&format!(
                    "echo DEFINES_BEGIN >> \"{record}\"\n[ -f \"{defines}\" ] && cat \"{defines}\" >> \"{record}\"\necho >> \"{record}\"\necho DEFINES_END >> \"{record}\"\n"
                ));
            }
        }
        if self.lines > 0 {
            text.push_str(&format!(
                "i=1\nwhile [ $i -le {} ]; do echo \"log line $i\"; i=$((i+1)); done\n",
                self.lines
            ));
        }
        if let Some(out) = &self.out {
            for (source, name) in &self.copies {
                text.push_str(&format!(
                    "cp \"{}\" \"{}\"\n",
                    source.display(),
                    out.join(name).display()
                ));
            }
        }
        if self.sleep > 0 {
            text.push_str(&format!("sleep {}\n", self.sleep));
        }
        text.push_str(&format!("exit {}\n", self.exit));
        text
    }
}

pub fn path_with(bin: &Path) -> std::ffi::OsString {
    let mut paths = vec![bin.to_path_buf()];
    if let Some(existing) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&existing));
    }
    std::env::join_paths(paths).unwrap()
}

mod fake_flutter;
#[allow(unused_imports)]
pub use fake_flutter::*;

mod fake_gradle;
#[allow(unused_imports)]
pub use fake_gradle::*;

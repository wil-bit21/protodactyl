use std::path::{Path, PathBuf};

pub fn gradlew_name() -> &'static str {
    if cfg!(windows) {
        "gradlew.bat"
    } else {
        "gradlew"
    }
}

#[derive(Default)]
pub struct FakeGradle {
    record: Option<PathBuf>,
    out: Option<PathBuf>,
    copies: Vec<(PathBuf, String)>,
    lines: usize,
    exit: i32,
    sleep: u32,
    echo: Vec<String>,
}

impl FakeGradle {
    pub fn new() -> FakeGradle {
        FakeGradle::default()
    }

    pub fn record(mut self, file: &Path) -> FakeGradle {
        self.record = Some(file.to_path_buf());
        self
    }

    pub fn out(mut self, dir: &Path) -> FakeGradle {
        self.out = Some(dir.to_path_buf());
        self
    }

    pub fn copy(mut self, source: &Path, name: &str) -> FakeGradle {
        self.copies.push((source.to_path_buf(), name.to_string()));
        self
    }

    pub fn lines(mut self, count: usize) -> FakeGradle {
        self.lines = count;
        self
    }

    pub fn echo(mut self, line: &str) -> FakeGradle {
        self.echo.push(line.to_string());
        self
    }

    pub fn exit(mut self, code: i32) -> FakeGradle {
        self.exit = code;
        self
    }

    pub fn sleep(mut self, seconds: u32) -> FakeGradle {
        self.sleep = seconds;
        self
    }

    pub fn install(&self, app: &Path) -> PathBuf {
        let path = app.join(gradlew_name());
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
                "echo ENV=%PROTODACTYL_DEFINES% >> \"{record}\"\r\n"
            ));
            if let Some(out) = &self.out {
                let defines = win(&out.join("defines.json"));
                text.push_str(&format!(
                    "echo DEFINES_BEGIN >> \"{record}\"\r\nif exist \"{defines}\" type \"{defines}\" >> \"{record}\"\r\necho. >> \"{record}\"\r\necho DEFINES_END >> \"{record}\"\r\n"
                ));
            }
        }
        for line in &self.echo {
            text.push_str(&format!("echo {line}\r\n"));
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
                "echo \"ENV=$PROTODACTYL_DEFINES\" >> \"{record}\"\n"
            ));
            if let Some(out) = &self.out {
                let defines = out.join("defines.json");
                let defines = defines.display();
                text.push_str(&format!(
                    "echo DEFINES_BEGIN >> \"{record}\"\n[ -f \"{defines}\" ] && cat \"{defines}\" >> \"{record}\"\necho >> \"{record}\"\necho DEFINES_END >> \"{record}\"\n"
                ));
            }
        }
        for line in &self.echo {
            text.push_str(&format!("echo '{line}'\n"));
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

pub fn fake_java_home(version: &str) -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    let bin = home.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let (name, body) = if cfg!(windows) {
        (
            "java.bat",
            format!("@echo off\r\necho openjdk version \"{version}\" 1>&2\r\n"),
        )
    } else {
        (
            "java",
            format!("#!/bin/sh\necho 'openjdk version \"{version}\"' >&2\n"),
        )
    };
    let path = bin.join(name);
    std::fs::write(&path, body).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    home
}

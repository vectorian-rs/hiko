use serde_json::{Value, json};
use std::{fs, path::PathBuf, process::Command};

pub struct Project(pub PathBuf);
impl Drop for Project {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

impl Project {
    pub fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("hiko-provider-{name}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("home")).unwrap();
        Self(root)
    }

    pub fn write(&self, name: &str, body: &str) {
        fs::write(self.0.join(name), body).unwrap();
    }

    pub fn host(&self) -> Command {
        let binary = self.0.join("hiko");
        let mut cmd = Command::new(if binary.exists() {
            binary
        } else {
            super::HOST.into()
        });
        cmd.current_dir(&self.0)
            .env_clear()
            .env("HOME", self.0.join("home"));
        cmd
    }

    pub fn invoke(&self, args: &[&str], success: bool) -> String {
        let out = self.host().args(args).output().unwrap();
        assert_eq!(out.status.success(), success, "{args:?}: {out:?}");
        if success {
            String::from_utf8(out.stdout).unwrap()
        } else {
            assert!(out.stdout.is_empty(), "{out:?}");
            String::from_utf8(out.stderr).unwrap()
        }
    }

    pub fn inventory(&self, args: &[&str], scope: &str, expected: &[(&str, &str)]) {
        let plain = self.invoke(args, true);
        assert_eq!(
            plain,
            expected
                .iter()
                .map(|(name, provider)| format!("{name}\t{provider}\n"))
                .collect::<String>()
        );
        let mut args = args.to_vec();
        args.push("--json");
        let output: Value = serde_json::from_str(&self.invoke(&args, true)).unwrap();
        let modules: Vec<_> = expected
            .iter()
            .map(|(name, provider)| json!({"name":name,"provider":provider}))
            .collect();
        assert_eq!(output, json!({"scope":scope,"modules":modules}));
    }
}

pub const MANIFEST: &str = "[defaults]\npolicy='test'\n[policies.test]\npath='policy.toml'\n";

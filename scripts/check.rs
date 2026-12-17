#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::process::Command;

fn output(command: &mut Command) -> String {
    let result = command.output().expect("start check selector");
    assert!(
        result.status.success(),
        "{command:?}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).expect("UTF-8 paths")
}

fn main() {
    let reference = std::env::var("CHECK_BASE").unwrap_or_else(|_| "origin/main".into());
    let base = Command::new("git")
        .args(["merge-base", "HEAD", &reference])
        .output()
        .unwrap();
    let mut checks = BTreeSet::new();
    if base.status.success() {
        let sha = String::from_utf8(base.stdout).unwrap();
        let base = sha.trim();
        let tracked = output(Command::new("git").args([
            "diff",
            "--no-renames",
            "--name-only",
            "-z",
            base,
            "--",
        ]));
        let new =
            output(Command::new("git").args(["ls-files", "--others", "--exclude-standard", "-z"]));
        checks.insert("application");
        for path in tracked
            .split_terminator('\0')
            .chain(new.split_terminator('\0'))
        {
            select(path, &mut checks);
        }
    } else {
        eprintln!("No merge base with {reference}, selecting all checks");
    }
    if checks.is_empty() {
        checks.extend(ALL);
    }
    for check in checks {
        println!("{check}");
    }
}

const ALL: [&str; 4] = ["application", "release", "website", "media"];

fn select(path: &str, checks: &mut BTreeSet<&'static str>) {
    if path.starts_with("tools/media/") {
        checks.insert("media");
    }

    if path.starts_with("tools/release/")
        || matches!(
            path,
            "examples/support/executable_fixture.rs" | "release-plz.toml" | "cliff.toml"
        )
        || path.starts_with(".github/workflows/")
    {
        checks.insert("release");
    }
    if path.starts_with("site/")
        || path.starts_with("docs/")
        || path.starts_with("tools/site/")
        || matches!(
            path,
            "README.md"
                | "GLOSSARY.md"
                | "GLOSSARY-MAP.md"
                | "CONTRIBUTING.md"
                | "book.toml"
                | "install.sh"
                | "install.ps1"
                | "wrangler.jsonc"
                | "scripts/build-site.sh"
                | ".github/dependency-pins.json"
                | ".github/workflows/ci.yml"
                | ".github/workflows/docs.yml"
                | ".github/workflows/website-deploy.yml"
        )
    {
        checks.insert("website");
    }
}

#[test]
fn mixed_inputs_keep_both_specialist_checks() {
    let mut checks = BTreeSet::new();
    select("tools/release/src/main.rs", &mut checks);
    select("docs/src/install.md", &mut checks);
    assert_eq!(checks, BTreeSet::from(["release", "website"]));
    checks.clear();
    select(".github/workflows/ci.yml", &mut checks);
    assert_eq!(checks, BTreeSet::from(["release", "website"]));
}

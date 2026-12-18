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
    let hosted = std::env::args().nth(1).as_deref() == Some("--github");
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
        for path in tracked
            .split_terminator('\0')
            .chain(new.split_terminator('\0'))
        {
            select(path, &mut checks);
        }
    } else {
        eprintln!("No merge base with {reference}, selecting all checks");
    }
    if !base.status.success() {
        checks.extend(ALL);
    }
    if hosted {
        for (key, name) in [
            ("code", "application"),
            ("release_tools", "release"),
            ("media", "media"),
            ("website", "website"),
            ("winget", "winget"),
            ("packages_repository", "packages-repository"),
            ("binstall", "binstall"),
        ] {
            println!("{key}={}", checks.contains(name));
        }
        println!("check={}", matrix(&checks));
    } else {
        println!("CI changelog");
        if matrix(&checks) {
            println!("CI Windows");
        }
        for check in checks {
            if matches!(check, "winget" | "packages-repository" | "binstall") {
                println!("CI {check}");
            } else {
                println!("{check}");
            }
        }
    }
}

const ALL: [&str; 7] = [
    "application",
    "release",
    "website",
    "media",
    "winget",
    "packages-repository",
    "binstall",
];
fn matrix(checks: &BTreeSet<&str>) -> bool {
    ["application", "release", "media"]
        .iter()
        .any(|key| checks.contains(key))
}

fn select(path: &str, checks: &mut BTreeSet<&'static str>) {
    let infrastructure = matches!(
        path,
        ".github/workflows/ci.yml" | "scripts/check.sh" | "scripts/check.rs"
    );
    if infrastructure {
        checks.extend(ALL);
        return;
    }
    if matches!(
        path,
        "Cargo.toml"
            | "examples/check-binstall.rs"
            | ".github/actions/cargo-download-cache/action.yml"
            | ".github/workflows/cargo-binstall.yml"
    ) {
        checks.insert("binstall");
    }
    if matches!(
        path,
        ".github/workflows/winget.yml" | "tools/release/src/winget.rs"
    ) {
        checks.insert("winget");
    }
    if matches!(
        path,
        ".github/workflows/package-repository.yml" | "tools/release/src/repository.rs"
    ) {
        checks.insert("packages-repository");
    }
    if !path.ends_with(".md")
        && ![
            "docs/",
            "site/",
            "tools/site/",
            "tools/release/",
            ".github/ISSUE_TEMPLATE/",
        ]
        .iter()
        .any(|prefix| path.starts_with(prefix))
        && !matches!(
            path,
            "book.toml"
                | "scripts/build-site.sh"
                | "wrangler.jsonc"
                | ".gitignore"
                | ".github/workflows/docs.yml"
                | ".github/workflows/release.yml"
                | ".github/workflows/release-plz.yml"
                | "release-plz.toml"
                | "cliff.toml"
                | ".github/workflows/winget.yml"
                | ".github/workflows/package-repository.yml"
                | ".github/workflows/website-deploy.yml"
        )
    {
        checks.insert("application");
    }
    if path.starts_with("tools/media/") {
        checks.insert("media");
    }

    if path.starts_with("tools/release/")
        || matches!(
            path,
            "examples/support/executable_fixture.rs" | "release-plz.toml" | "cliff.toml"
        )
        || matches!(
            path,
            ".github/workflows/release.yml"
                | ".github/workflows/release-plz.yml"
                | ".github/workflows/winget.yml"
                | ".github/workflows/package-repository.yml"
                | ".github/workflows/website-deploy.yml"
        )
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
    select("tools/media/README.md", &mut checks);
    assert_eq!(checks, BTreeSet::from(["media"]));
    assert!(matrix(&checks));
    checks.clear();
    select(".github/workflows/docs.yml", &mut checks);
    assert_eq!(checks, BTreeSet::from(["website"]));
    select(".github/workflows/ci.yml", &mut checks);
    assert_eq!(checks, BTreeSet::from(ALL));
}
#[test]
#[cfg(unix)]
fn required_ci_enforces_selected_jobs() {
    use std::collections::BTreeSet;
    let workflow = std::fs::read_to_string(".github/workflows/ci.yml").unwrap();
    let gate = workflow.split_once("\n  ci:\n").unwrap().1;
    let script = gate.split_once("        run: |\n").unwrap().1;
    let script = script
        .lines()
        .map(|line| line.strip_prefix("          ").unwrap_or(line))
        .collect::<Vec<_>>()
        .join("\n");
    let jobs = gate
        .split_once("    needs: [")
        .unwrap()
        .1
        .split_once(']')
        .unwrap()
        .0;
    let run = |event: &str, flags: &str, success: &str, override_result: Option<(&str, &str)>| {
        let flags = flags.split_whitespace().collect::<BTreeSet<_>>();
        let outputs = "check code release_tools media website winget packages_repository binstall"
            .split_whitespace()
            .map(|name| format!(r#""{name}":"{}""#, flags.contains(name)))
            .collect::<Vec<_>>();
        let outputs = if event == "pull_request" {
            outputs.join(",")
        } else {
            String::new()
        };
        let success = success.split_whitespace().collect::<BTreeSet<_>>();
        let data = jobs
            .split(", ")
            .map(|job| {
                let result = match override_result {
                    Some((name, result)) if job == name => result,
                    _ if success.contains(job) => "success",
                    _ => "skipped",
                };
                let values = if job == "changes" { &outputs[..] } else { "" };
                format!(r#""{job}":{{"result":"{result}","outputs":{{{values}}}}}"#)
            })
            .collect::<Vec<_>>()
            .join(",");
        let output = std::process::Command::new("bash")
            .args(["-ec", &script])
            .env("EVENT", event)
            .env(
                "RESULTS",
                if flags.contains("missing") {
                    format!("{{{data}}}").replace("\"website\"", "\"unknown\"")
                } else {
                    format!("{{{data}}}")
                },
            )
            .output()
            .unwrap();
        output.status.success()
    };
    for (flags, success) in [
        ("", "changes changelog"),
        ("check code", "changes changelog check"),
        ("check media", "changes changelog check"),
        ("check release_tools", "changes changelog check"),
        ("website", "changes changelog website"),
        (
            "check code website winget packages_repository binstall",
            "changes changelog check website winget packages-repository binstall",
        ),
    ] {
        assert!(run("pull_request", flags, success, None), "{flags}");
        for job in success.split_whitespace() {
            assert!(
                !run("pull_request", flags, success, Some((job, "skipped"))),
                "{job}"
            );
        }
    }
    assert!(!run("pull_request", "missing", "changes changelog", None));
    for result in ["failure", "cancelled", "timed_out", ""] {
        assert!(!run(
            "pull_request",
            "",
            "changes changelog",
            Some(("check", result))
        ));
    }
    for event in ["schedule", "workflow_dispatch"] {
        assert!(run(event, "", "check binstall", None));
        assert!(!run(event, "", "check", None));
    }
}

#[test]
fn shared_commands_run_under_their_own_selection() {
    let ci = include_str!("../.github/workflows/ci.yml");
    for (flag, command) in [
        ("code", "application"),
        ("media", "media"),
        ("release_tools", "release"),
    ] {
        let step = ci
            .split("\n      - ")
            .find(|s| s.contains(&format!("run: bash scripts/check.sh --run {command}")))
            .unwrap();
        assert!(step.contains(&format!("needs.changes.outputs.{flag} == 'true'")));
    }
    assert!(
        include_str!("../.github/workflows/docs.yml")
            .contains("run: bash scripts/check.sh --run website")
    );
}

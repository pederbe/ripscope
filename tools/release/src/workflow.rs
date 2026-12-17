//! Checks the guarded release workflow runs before it builds or publishes anything.

use crate::common::{Result, crate_version, repository};
use serde_json::Value;
use std::fs;

/// Fails unless `tag` names the version in `Cargo.toml`, as `v0.1.0` names 0.1.0.
pub fn check_tag(args: &[String]) -> Result<()> {
    let [tag] = args else {
        return Err("usage: ripscope-release check-tag TAG".into());
    };
    let version = crate_version(&repository()?.join("Cargo.toml"))?;
    if *tag != format!("v{version}") {
        return Err(format!("tag {tag} does not name version {version}").into());
    }
    Ok(())
}

/// Fails unless the GitHub environment description in `FILE` is the `release`
/// environment with at least one valid required reviewer.
pub fn check_environment(args: &[String]) -> Result<()> {
    let [file] = args else {
        return Err("usage: ripscope-release check-environment FILE".into());
    };
    environment(&serde_json::from_slice(&fs::read(file)?)?)
}

fn environment(value: &Value) -> Result<()> {
    let rules: Vec<&Value> = value["protection_rules"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|rule| rule["type"] == "required_reviewers")
        .collect();
    if value["name"] != "release" || rules.is_empty() {
        return Err("release environment with reviewers required".into());
    }
    let reviewers = rules[0]["reviewers"]
        .as_array()
        .filter(|reviewers| !reviewers.is_empty())
        .ok_or("at least one required reviewer required")?;
    let valid = |reviewer: &Value| {
        (reviewer["type"] == "User" || reviewer["type"] == "Team")
            && reviewer["reviewer"]["id"].as_u64().is_some_and(|id| id > 0)
    };
    if !reviewers.iter().all(valid) {
        return Err("invalid required reviewer".into());
    }
    Ok(())
}

/// The automatic publication environment has tag restrictions and no human gate.
pub fn check_automated_environment(args: &[String]) -> Result<()> {
    let [file] = args else {
        return Err("usage: ripscope-release check-automated-environment FILE".into());
    };
    automated_environment(&serde_json::from_slice(&fs::read(file)?)?)
}

fn automated_environment(value: &Value) -> Result<()> {
    if value["name"] != "automated-release"
        || value["deployment_branch_policy"]["custom_branch_policies"] != true
        || !value["protection_rules"]
            .as_array()
            .is_some_and(|rules| rules.iter().all(|rule| rule["type"] == "branch_policy"))
    {
        return Err(
            "automated-release needs custom tag restrictions and no approval or wait rules".into(),
        );
    }
    Ok(())
}

/// Prints one field of a release profile, such as `linux zig_url`.
pub fn profile(args: &[String]) -> Result<()> {
    let [platform, field] = args else {
        return Err("usage: ripscope-release profile (linux | windows) FIELD".into());
    };
    if !["linux", "windows"].contains(&platform.as_str()) {
        return Err(format!("no {platform} release profile").into());
    }
    let path = repository()?.join(format!("tools/release/{platform}-release-profile.json"));
    let profile: Value = serde_json::from_slice(&fs::read(path)?)?;
    match &profile[field] {
        Value::String(text) => println!("{text}"),
        Value::Null => return Err(format!("the {platform} profile has no {field}").into()),
        value => println!("{value}"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn automatic_publication_requires_its_own_restricted_environment() {
        let valid = json!({"name":"automated-release", "protection_rules":[{"type":"branch_policy"}],
            "deployment_branch_policy":{"custom_branch_policies":true}});
        automated_environment(&valid).unwrap();
        for invalid in [
            json!({"name":"release"}),
            json!({"name":"automated-release", "protection_rules":[]}),
            json!({"name":"automated-release", "protection_rules":[{"type":"required_reviewers"}], "deployment_branch_policy":{"custom_branch_policies":true}}),
        ] {
            assert!(automated_environment(&invalid).is_err());
        }
    }

    #[test]
    fn publication_needs_the_release_environment_with_real_reviewers() {
        let valid = json!({"name": "release", "protection_rules": [
            {"type": "wait_timer"},
            {"type": "required_reviewers", "reviewers": [{"type": "User", "reviewer": {"id": 7}}]},
        ]});
        environment(&valid).unwrap();
        for invalid in [
            json!({"name": "staging", "protection_rules": valid["protection_rules"].clone()}),
            json!({"name": "release", "protection_rules": [{"type": "wait_timer"}]}),
            json!({"name": "release", "protection_rules": [{"type": "required_reviewers", "reviewers": []}]}),
            json!({"name": "release", "protection_rules": [{"type": "required_reviewers",
                "reviewers": [{"type": "Bot", "reviewer": {"id": 7}}]}]}),
            json!({"name": "release", "protection_rules": [{"type": "required_reviewers",
                "reviewers": [{"type": "Team", "reviewer": {"id": 0}}]}]}),
            json!({"name": "release", "protection_rules": [{"type": "required_reviewers",
                "reviewers": [{"type": "User", "reviewer": {"id": "7"}}]}]}),
        ] {
            assert!(environment(&invalid).is_err(), "{invalid}");
        }
    }
}

#[cfg(all(test, unix))]
mod delivery_tests {
    use std::{fs, path::Path, process::Command};

    fn executable(root: &Path, name: &str, script: &str) {
        let path = root.join("bin").join(name);
        crate::executable_fixture::write(&path, script, 0o755);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn executable_script_starts_during_parallel_launches() {
        use std::sync::atomic::{AtomicBool, Ordering};

        let stop = AtomicBool::new(false);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                let stop = &stop;
                scope.spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        assert!(Command::new("/bin/true").status().unwrap().success());
                    }
                });
            }
            let result = std::panic::catch_unwind(|| {
                for attempt in 0..1000 {
                    let root = tempfile::tempdir().unwrap();
                    fs::create_dir(root.path().join("bin")).unwrap();
                    executable(root.path(), "probe", "#!/bin/true\n");
                    let output = Command::new(root.path().join("bin/probe"))
                        .output()
                        .unwrap_or_else(|error| {
                            panic!("script startup attempt={attempt}: {error}")
                        });
                    assert!(output.status.success(), "attempt={attempt}: {output:?}");
                    assert!(output.stdout.is_empty(), "attempt={attempt}: {output:?}");
                    assert!(output.stderr.is_empty(), "attempt={attempt}: {output:?}");
                }
            });
            stop.store(true, Ordering::Relaxed);
            if let Err(error) = result {
                std::panic::resume_unwind(error);
            }
        });
    }

    fn workflow_script(name: &str) -> String {
        fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../.github/workflows")
                .join(name),
        )
        .unwrap()
        .rsplit_once("        run: |\n")
        .unwrap()
        .1
        .lines()
        .map(|line| line.strip_prefix("          ").unwrap_or(line))
        .collect::<Vec<_>>()
        .join("\n")
    }

    fn run(root: &Path, script: &str, mode: &str) -> std::process::Output {
        Command::new("bash")
            .args(["-c", script])
            .current_dir(root)
            .env(
                "PATH",
                format!(
                    "{}:{}",
                    root.join("bin").display(),
                    std::env::var("PATH").unwrap()
                ),
            )
            .env("RUNNER_TEMP", root)
            .env("GITHUB_STEP_SUMMARY", root.join("summary"))
            .env("GITHUB_REPOSITORY", "fixture/ripscope")
            .env("TAG", "v0.2.6")
            .env("CLOUDFLARE_DEPLOY_HOOK", "https://example.invalid/hook")
            .env("GITHUB_OUTPUT", root.join("output"))
            .env("PR_NUMBER", "123")
            .env(
                "RELEASES",
                r#"[{"package_name":"ripscope","tag":"v0.3.0"}]"#,
            )
            .env("FIXTURE_TRACE", root.join("trace"))
            .env("FIXTURE_MODE", mode)
            .output()
            .unwrap()
    }

    #[test]
    fn published_release_dispatches_existing_followups_and_reports_failure() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("bin")).unwrap();
        executable(
            root.path(),
            "gh",
            r#"#!/bin/bash
set -euo pipefail
echo "$*" >> "$FIXTURE_TRACE"
if [ "$FIXTURE_MODE" = failure ] && [ "$3" = winget.yml ]; then exit 1; fi
"#,
        );
        let workflow = fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/release.yml"),
        )
        .unwrap();
        let publish = workflow.split_once("\n  publish:\n").unwrap().1;
        assert!(publish.contains("if: needs.preflight.outputs.publish == 'true'"));
        assert!(
            publish.contains("- name: Dispatch release follow-ups\n        if: inputs.automatic\n")
        );
        let script = workflow_script("release.yml");
        let expected = [
            "workflow run package-repository.yml --repo fixture/ripscope --ref main -f tag=v0.2.6\n",
            "workflow run winget.yml --repo fixture/ripscope --ref main -f tag=v0.2.6 -f submit=true\n",
            "workflow run website-deploy.yml --repo fixture/ripscope --ref main\n",
        ];
        for (mode, success) in [("success", true), ("failure", false)] {
            fs::write(root.path().join("trace"), "").unwrap();
            let output = run(root.path(), &script, mode);
            assert_eq!(output.status.success(), success, "{output:?}");
            assert_eq!(
                fs::read_to_string(root.path().join("trace")).unwrap(),
                expected.concat()
            );
        }
    }

    #[test]
    fn website_refresh_reports_hook_failure() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("bin")).unwrap();
        executable(
            root.path(),
            "curl",
            r#"#!/bin/bash
set -euo pipefail
echo requested >> "$FIXTURE_TRACE"
if [ "$FIXTURE_MODE" = failure ]; then exit 22; fi
printf '{"success":true,"result":{"build_uuid":"fixture"}}' > "${!#}"
"#,
        );
        let script = workflow_script("website-deploy.yml");
        for (mode, success) in [("success", true), ("failure", false)] {
            fs::write(root.path().join("trace"), "").unwrap();
            let output = run(root.path(), &script, mode);
            assert_eq!(
                output.status.success(),
                success,
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(
                fs::read_to_string(root.path().join("trace")).unwrap(),
                "requested\n"
            );
        }
    }

    #[test]
    fn required_ci_enforces_selected_jobs() {
        use std::collections::BTreeSet;
        let workflow = fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/ci.yml"),
        )
        .unwrap();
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
        let run =
            |event: &str, flags: &str, success: &str, override_result: Option<(&str, &str)>| {
                let flags = flags.split_whitespace().collect::<BTreeSet<_>>();
                let outputs =
                    "code release_tools media website winget packages_repository binstall"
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
            ("code", "changes changelog check"),
            ("release_tools", "changes changelog check"),
            ("website", "changes changelog website"),
            (
                "code website winget packages_repository binstall",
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
    fn release_pr_waits_for_the_schedule_and_drafts_before_a_refresh() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("bin")).unwrap();
        executable(
            root.path(),
            "gh",
            r#"#!/bin/bash
set -euo pipefail
case "$1 $2" in
  'pr list') printf '%s\n' "$FIXTURE_MODE";;
  'pr ready'|'pr merge') echo "$*" >> "$FIXTURE_TRACE";;
  *) exit 1;;
esac
"#,
        );
        let script = release_step("Prepare weekly release or refresh an open release pull request");
        let recovery = r#"[{"number":158,"headRefName":"release-plz-recovery-0.3.3"}]"#;
        for (event, open, expected, trace) in [
            ("push", "[]", "run=false\n", ""),
            (
                "push",
                r#"[{"number":123,"headRefName":"release-plz-example"}]"#,
                "run=true\n",
                "pr ready 123 --undo --repo fixture/ripscope\n",
            ),
            ("schedule", "[]", "run=true\n", ""),
            ("workflow_dispatch", "[]", "run=true\n", ""),
            ("push", recovery, "run=false\n", ""),
            ("schedule", recovery, "run=false\n", ""),
        ] {
            fs::write(root.path().join("output"), "").unwrap();
            fs::write(root.path().join("trace"), "").unwrap();
            let output = run(
                root.path(),
                &format!("export EVENT={event}\n{script}"),
                open,
            );
            assert!(output.status.success(), "{output:?}");
            assert_eq!(
                fs::read_to_string(root.path().join("output")).unwrap(),
                expected
            );
            assert_eq!(
                fs::read_to_string(root.path().join("trace")).unwrap(),
                trace
            );
        }
        let promote = release_step("Mark the completed release ready and enable auto-merge");
        let output = run(
            root.path(),
            &format!("export PR='{{\"number\":123}}'\n{promote}"),
            "",
        );
        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            fs::read_to_string(root.path().join("trace")).unwrap(),
            concat!(
                "pr ready 123 --repo fixture/ripscope\n",
                "pr merge 123 --repo fixture/ripscope --squash --auto\n",
            )
        );
    }

    fn release_step(name: &str) -> String {
        let workflow = fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/release-plz.yml"),
        )
        .unwrap();
        workflow
            .split_once(&format!("      - name: {name}\n"))
            .unwrap()
            .1
            .split_once("        run: |\n")
            .unwrap()
            .1
            .lines()
            .take_while(|line| line.is_empty() || line.starts_with("          "))
            .map(|line| line.strip_prefix("          ").unwrap_or(line))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn release_pr_updates_the_emacs_header_and_keeps_an_already_matching_header() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("bin")).unwrap();
        fs::create_dir_all(root.path().join("contrib/emacs")).unwrap();
        fs::write(
            root.path().join("contrib/emacs/ripscope.el"),
            ";; Version: 0.2.7\n;; Other metadata\n",
        )
        .unwrap();
        let git = |args: &[&str]| {
            let output = Command::new("git")
                .args(args)
                .current_dir(root.path())
                .output()
                .unwrap();
            assert!(output.status.success(), "{args:?}: {output:?}");
            String::from_utf8(output.stdout).unwrap()
        };
        git(&["init", "--quiet"]);
        git(&["branch", "-M", "main"]);
        git(&["config", "user.name", "Fixture"]);
        git(&["config", "user.email", "fixture@example.invalid"]);
        fs::write(
            root.path().join("CHANGELOG.md"),
            "# Changelog\n\n## [Unreleased]\n\n## [0.2.7] - 2026-11-09\n\nOld notes\n",
        )
        .unwrap();
        fs::write(root.path().join("Cargo.toml"), "version = \"0.2.8\"\n").unwrap();
        fs::write(root.path().join("Cargo.lock"), "version = \"0.2.8\"\n").unwrap();
        git(&[
            "add",
            "contrib/emacs/ripscope.el",
            "CHANGELOG.md",
            "Cargo.toml",
            "Cargo.lock",
        ]);
        git(&["commit", "--quiet", "-m", "Initial metadata"]);
        git(&["init", "--bare", "--quiet", "remote.git"]);
        git(&["remote", "add", "origin", "remote.git"]);
        git(&["push", "--quiet", "origin", "main"]);
        git(&[
            "push",
            "--quiet",
            "origin",
            "HEAD:refs/heads/release-plz-fixture",
        ]);
        executable(
            root.path(),
            "gh",
            "#!/bin/bash\nif [ \"$1\" = api ]; then echo v0.2.7; fi\n",
        );
        executable(
            root.path(),
            "git-cliff",
            "#!/bin/bash\ncase \" $* \" in\n  *' --bumped-version '*) echo v0.3.0;;\n  *) printf '# Changelog\\n\\n## [Unreleased]\\n\\n## [0.3.0] - 2026-11-12\\n\\n### Changed\\n\\n- Complete notes\\n' > CHANGELOG.md;;\nesac\n",
        );
        executable(
            root.path(),
            "release-plz",
            r#"#!/bin/bash
set -euo pipefail
echo "$*" >> "$FIXTURE_TRACE"
sed -i "s/^version = .*/version = \"${2#ripscope@}\"/" Cargo.toml Cargo.lock
"#,
        );
        executable(
            root.path(),
            "cargo",
            r#"#!/bin/bash
if [ "$1" = metadata ]; then
  version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
  printf '{"packages":[{"name":"ripscope","version":"%s"}]}\n' "$version"
else
  test "$FIXTURE_MODE" != invalid-notes
fi
"#,
        );
        let script = format!(
            "export RELEASE_BRANCH=release-plz-fixture\n{}",
            release_step("Complete and check the release pull request")
        );
        let output = run(root.path(), &script, "success");
        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            fs::read_to_string(root.path().join("contrib/emacs/ripscope.el")).unwrap(),
            ";; Version: 0.3.0\n;; Other metadata\n"
        );
        let updated = git(&["rev-parse", "refs/remotes/origin/release-plz-fixture"]);
        let output = run(root.path(), &script, "success");
        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            git(&["rev-parse", "refs/remotes/origin/release-plz-fixture"]),
            updated
        );
        assert_eq!(
            fs::read_to_string(root.path().join("trace")).unwrap(),
            "set-version ripscope@0.3.0\n"
        );
        let output = run(root.path(), &script, "invalid-notes");
        assert!(!output.status.success(), "{output:?}");
        assert_eq!(
            git(&["rev-parse", "refs/remotes/origin/release-plz-fixture"]),
            updated
        );
    }

    #[test]
    fn release_dispatch_uses_the_new_tag_and_exact_source_and_reports_failure() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("bin")).unwrap();
        executable(
            root.path(),
            "git",
            r#"#!/bin/bash
set -euo pipefail
case "$*" in
  'fetch origin refs/tags/v0.3.0') ;;
  'rev-parse FETCH_HEAD^{commit}') echo 0123456789012345678901234567890123456789;;
  *) exit 1;;
esac
"#,
        );
        executable(
            root.path(),
            "gh",
            r#"#!/bin/bash
set -euo pipefail
echo "$*" >> "$FIXTURE_TRACE"
test "$FIXTURE_MODE" != failure
"#,
        );
        let script = release_step("Build and publish the tagged release");
        for (mode, expected) in [("success", true), ("failure", false)] {
            fs::write(root.path().join("trace"), "").unwrap();
            let output = run(root.path(), &script, mode);
            assert_eq!(output.status.success(), expected, "{output:?}");
            assert_eq!(
                fs::read_to_string(root.path().join("trace")).unwrap(),
                "workflow run release.yml --repo fixture/ripscope --ref v0.3.0 -f tag=v0.3.0 -f source_sha=0123456789012345678901234567890123456789 -f publish=true -f automatic=true\n"
            );
        }
        fs::write(root.path().join("trace"), "").unwrap();
        let output = run(
            root.path(),
            &format!("export RELEASES='[]'\n{script}"),
            "success",
        );
        assert!(output.status.success(), "{output:?}");
        assert_eq!(fs::read_to_string(root.path().join("trace")).unwrap(), "");
    }
}

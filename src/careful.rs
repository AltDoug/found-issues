//! Which changes always wait for a person, even if everything else would let
//! them merge by themselves. A wrong yes costs more than a wrong no.
use crate::git::git_exact;
use crate::project::Project;
use std::io;

/// Names of files and folders that decide what is installed, built or run.
const NAMES: [&str; 127] = [
    ".github",
    ".gitlab",
    ".gitlab-ci.yml",
    ".circleci",
    ".buildkite",
    ".drone.yml",
    ".travis.yml",
    ".cirrus.yml",
    "appveyor.yml",
    ".appveyor.yml",
    "azure-pipelines.yml",
    "bitbucket-pipelines.yml",
    "cloudbuild.yaml",
    "buildspec.yml",
    ".husky",
    ".githooks",
    ".claude",
    ".claude-plugin",
    ".codex",
    ".codex-plugin",
    ".agents",
    ".gemini",
    ".antigravity",
    ".cursor",
    ".cursorrules",
    ".windsurf",
    ".clinerules",
    ".roo",
    ".kiro",
    ".opencode",
    ".mcp.json",
    "mcp.json",
    "hooks.json",
    ".vscode",
    ".idea",
    ".zed",
    ".devcontainer",
    ".gitmodules",
    ".gitattributes",
    ".npmrc",
    ".yarnrc",
    ".yarnrc.yml",
    ".yarn",
    ".pnpmfile.cjs",
    ".pnpmfile.mjs",
    "bunfig.toml",
    ".nvmrc",
    ".tool-versions",
    "mise.toml",
    ".mise.toml",
    ".cargo",
    "rust-toolchain",
    "rust-toolchain.toml",
    ".mvn",
    "mvnw",
    "mvnw.cmd",
    "gradlew",
    "gradlew.bat",
    "gradle.properties",
    "gradle-wrapper.properties",
    ".bazelrc",
    "turbo.json",
    "nx.json",
    "lerna.json",
    ".pre-commit-config.yaml",
    "agents.md",
    "claude.md",
    "gemini.md",
    "codeowners",
    "jenkinsfile",
    "containerfile",
    "compose.yml",
    "compose.yaml",
    "gnumakefile",
    "cmakelists.txt",
    "cmakepresets.json",
    "meson.build",
    "configure",
    "configure.ac",
    "sconstruct",
    "taskfile.yml",
    "taskfile.yaml",
    "justfile",
    "rakefile",
    "procfile",
    "vagrantfile",
    "build.rs",
    "setup.py",
    "setup.cfg",
    "conftest.py",
    "tox.ini",
    "noxfile.py",
    "pytest.ini",
    "package.json",
    "package-lock.json",
    "npm-shrinkwrap.json",
    "pnpm-workspace.yaml",
    "pyproject.toml",
    "pipfile",
    "cargo.toml",
    "go.mod",
    "go.sum",
    "go.work",
    "go.work.sum",
    "global.json",
    "nuget.config",
    "directory.packages.props",
    "libs.versions.toml",
    "environment.yml",
    "gemfile",
    "composer.json",
    "pom.xml",
    "mix.exs",
    "pubspec.yaml",
    "flake.nix",
    "podfile",
    "package.swift",
    "wrangler.toml",
    "wrangler.json",
    "wrangler.jsonc",
    "vercel.json",
    "netlify.toml",
    "fly.toml",
    "firebase.json",
    "app.yaml",
    "manifest.json",
    "deno.json",
];

/// The same by the end of a name. Pictures and styles change how it looks.
const ENDS: [&str; 39] = [
    ".lock",
    ".lockb",
    "-lock.yaml",
    ".resolved",
    ".gradle",
    ".gradle.kts",
    ".bazel",
    ".bzl",
    ".mk",
    ".cmake",
    ".nix",
    ".gemspec",
    ".podspec",
    ".pbxproj",
    ".csproj",
    ".fsproj",
    ".vbproj",
    ".vcxproj",
    ".props",
    ".targets",
    ".sln",
    ".tf",
    ".tfvars",
    ".env",
    ".pem",
    ".key",
    ".css",
    ".scss",
    ".sass",
    ".less",
    ".svg",
    ".png",
    ".jpg",
    ".jpeg",
    ".gif",
    ".webp",
    ".ico",
    ".sql",
    ".exe",
];

/// Words in a path that stand for logins, money, data and publishing.
const WORDS: [&str; 57] = [
    "auth",
    "authn",
    "authz",
    "authenticate",
    "authentication",
    "authorization",
    "authorize",
    "oauth",
    "sso",
    "jwt",
    "login",
    "logins",
    "logout",
    "signin",
    "signup",
    "password",
    "passwords",
    "secret",
    "secrets",
    "credential",
    "credentials",
    "permission",
    "permissions",
    "security",
    "crypto",
    "encryption",
    "payment",
    "payments",
    "billing",
    "checkout",
    "invoice",
    "invoices",
    "stripe",
    "paypal",
    "refund",
    "refunds",
    "payout",
    "payouts",
    "pricing",
    "subscription",
    "subscriptions",
    "migration",
    "migrations",
    "migrate",
    "deploy",
    "deployment",
    "deployments",
    "release",
    "releases",
    "publish",
    "infra",
    "infrastructure",
    "terraform",
    "kubernetes",
    "k8s",
    "helm",
    "webhooks",
];

/// `payment-form`, `PaymentForm` and `APIPayment` are two words each.
fn words(part: &str) -> Vec<String> {
    let signs: Vec<char> = part.chars().collect();
    let mut all = vec![String::new()];
    for (at, sign) in signs.iter().enumerate() {
        let before = at.checked_sub(1).map_or(' ', |at| signs[at]);
        let after = signs.get(at + 1).copied().unwrap_or(' ');
        let begins = sign.is_uppercase() && (before.is_lowercase() || after.is_lowercase());
        if !sign.is_alphanumeric() || begins {
            all.push(String::new());
        }
        if sign.is_alphanumeric() {
            all.last_mut()
                .expect("one word")
                .extend(sign.to_lowercase());
        }
    }
    all
}

pub fn is_test(path: &str) -> bool {
    const TESTS: [&str; 9] = [
        "test",
        "tests",
        "spec",
        "specs",
        "testdata",
        "fixtures",
        "snapshots",
        "snap",
        "e2e",
    ];
    path.split('/')
        .flat_map(words)
        .any(|word| TESTS.contains(&&*word))
}

fn waits(path: &str, own: &[String]) -> bool {
    let low = path.to_lowercase();
    let mut parts = low.split('/');
    let mentioned = |own: &String| {
        let own = own.trim_start_matches("./").trim_end_matches('/');
        low == own || low.starts_with(&format!("{own}/")) || low.split('/').any(|part| part == own)
    };
    parts.any(|part| {
        NAMES.contains(&part)
            || part.starts_with(".env")
            || part.starts_with("requirements")
            || part.starts_with("docker-compose")
            || part.starts_with("dockerfile")
            || part.starts_with("makefile")
            || part.starts_with(".woodpecker")
            || part.starts_with("lefthook.")
            || part.starts_with(".lefthook.")
            || part.contains(".config.")
            // Which tests run, and how.
            || part.contains(".conf.")
            || ["phpunit", "jest.", "vitest.", ".mocharc", ".rspec"]
                .iter()
                .any(|begin| part.starts_with(begin))
            || part.starts_with("tsconfig")
            || part.starts_with(".eslintrc")
    }) || ENDS.iter().any(|end| low.ends_with(end))
        || path
            .split('/')
            .flat_map(words)
            .any(|word| WORDS.contains(&&*word))
        || own.iter().any(mentioned)
}

fn changes_inline_tests(patch: &str) -> bool {
    let Some((_, hunks)) = patch.split_once("\n@@ ") else {
        return false;
    };
    let mut below_cfg_test = false;
    for line in hunks.lines().skip(1) {
        let (kind, line) = match line.as_bytes().first() {
            Some(kind @ (b' ' | b'+' | b'-')) => (*kind, &line[1..]),
            _ => continue,
        };
        let source = line.trim_start_matches('\u{feff}').trim_start();
        below_cfg_test |= source.match_indices("#[cfg(test)]").any(|(index, _)| {
            let prefix = source[..index].trim_end();
            prefix.is_empty()
                || ((prefix.starts_with("#[") || prefix.starts_with("#!["))
                    && prefix.ends_with(']'))
        });
        if kind != b' '
            && (below_cfg_test
                || ["expect(", "#[test", "#[ignore", "should_panic", ">>>"]
                    .iter()
                    .any(|marker| line.contains(marker))
                || line
                    .split(|ch: char| !ch.is_alphanumeric())
                    .any(|word| word == "assert"))
        {
            return true;
        }
    }
    false
}

/// The first thing in this change that a person has to see.
pub fn reason(
    project: &Project,
    base: &str,
    head: &str,
    own: &[String],
) -> io::Result<Option<String>> {
    let ask = |kind: &[&str], path: &[&str]| {
        let args = [
            // Without -z Git writes unusual names in its own way.
            &["diff-tree", "-r", "-z", "--no-renames"][..],
            kind,
            &[base, head],
            path,
        ];
        git_exact(&project.root, &args.concat())
    };
    // `:100644 100755 OLD NEW M<zero>path<zero>`
    let raw = ask(&["--raw"], &[])?;
    let mut parts = raw.split_terminator('\0');
    while let (Some(modes), Some(path)) = (parts.next(), parts.next()) {
        if waits(path, own) {
            return Ok(Some(format!("it changes {path}")));
        }
        let mut modes = modes.trim_start_matches(':').split(' ');
        let (old, new) = (modes.next().unwrap_or(""), modes.next().unwrap_or(""));
        let usual = |mode: &str| matches!(mode, "100644" | "000000");
        if old != new && !(usual(old) && usual(new)) {
            return Ok(Some(format!("it changes what kind of file {path} is")));
        }
        if new == "160000" || new == "120000" {
            return Ok(Some(format!("{path} is a link")));
        }
        // One new line can switch off a whole test.
        if is_test(path) && old != "000000" {
            return Ok(Some(format!("it changes existing tests in {path}")));
        }
        // Python loads this one before the tests that are there already.
        if is_test(path) && path.ends_with("/__init__.py") {
            return Ok(Some(format!("the existing tests would load {path}")));
        }
        if old != "000000" {
            let patch = ask(
                &[
                    "--patch",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--no-color",
                    // Keep an unchanged #[cfg(test)] even far above the edit.
                    "--unified=1000000000",
                ],
                &["--", path],
            )?;
            if changes_inline_tests(&patch) {
                return Ok(Some(format!("it changes existing tests in {path}")));
            }
        }
    }
    // `added<tab>removed<tab>path<zero>`, and `-` for a file that isn't text.
    for line in ask(&["--numstat"], &[])?.split_terminator('\0') {
        let (added, rest) = line.split_once('\t').unwrap_or((line, ""));
        if added == "-" {
            let path = rest.split_once('\t').map_or("", |(_, path)| path);
            return Ok(Some(format!("{path} is not a text file")));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changed_test_markers_wait() {
        for line in [
            "assert a()",
            "assert_eq!(a(), 1)",
            "let price = value.expect(\"price\");",
            "#[test]",
            "#[ignore]",
            "#[should_panic]",
            "/// >>> price()",
        ] {
            assert!(changes_inline_tests(&format!(
                "patch\n@@ -1 +1 @@\n-{line}\n+changed"
            )));
        }
        assert!(!changes_inline_tests(
            "patch\n@@ -1 +1 @@\n+let assertion = 1;"
        ));
    }

    #[test]
    fn cfg_test_text_only_waits_in_an_attribute() {
        assert!(!changes_inline_tests(
            "patch\n@@ -1,2 +1,2 @@\n let text = \"#[cfg(test)]\";\n-previous\n+changed"
        ));
        assert!(changes_inline_tests(
            "patch\n@@ -1,2 +1,2 @@\n #[doc = \"#[cfg(test)]\"] #[cfg(test)]\n-previous\n+changed"
        ));
    }

    #[test]
    fn sensitive_places_wait_and_others_do_not() {
        for path in [
            ".github/workflows/ci.yml",
            "web/package.json",
            "Cargo.lock",
            "src/auth/session.ts",
            "src/PaymentForm.tsx",
            "db/migrations/003.py",
            "app/login_view.rb",
            "vite.config.ts",
            "requirements-dev.txt",
            "assets/logo.svg",
            "scripts/deploy.sh",
            ".env.example",
            "CLAUDE.md",
            "tsconfig.build.json",
            ".mcp.json",
            ".cargo/config.toml",
            ".pnpmfile.cjs",
            "lib/CMakeLists.txt",
            ".travis.yml",
            "azure-pipelines.yml",
            ".agents/skills/x/SKILL.md",
            ".githooks/pre-commit",
            "rules/common.mk",
            ".woodpecker.yaml",
            "lefthook.toml",
            "Dockerfile.prod",
            "Makefile.am",
            "gradle/libs.versions.toml",
            "lib/BUILD.bazel",
            "phpunit.xml.dist",
            "karma.conf.js",
            "web/jest.setup.ts",
            ".mocharc.yml",
            ".rspec",
        ] {
            assert!(waits(path, &[]), "{path}");
        }
        for path in [
            "README.md",
            "src/author.py",
            "src/tokenizer.rs",
            "docs/guide.md",
            "lib/key_map.c",
            "src/released.txt",
            "src/configured.py",
            "src/compose.py",
            "docs/hooks.md",
        ] {
            assert!(!waits(path, &[]), "{path}");
        }
        let own = ["docs/legal/".to_owned(), "prices.md".to_owned()];
        assert!(waits("docs/Legal/terms.md", &own) && waits("a/prices.md", &own));
        assert!(!waits("docs/legality.md", &own));
        for (path, test) in [
            ("tests/a.py", true),
            ("src/a.test.ts", true),
            ("src/ATest.java", true),
            ("test_a.py", true),
            ("src/latest.py", false),
            ("src/contest.rs", false),
        ] {
            assert_eq!(is_test(path), test, "{path}");
        }
    }
}

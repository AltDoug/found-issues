//! Which changes always wait for a person, even if everything else would let
//! them merge by themselves. A wrong yes costs more than a wrong no.
use crate::git::git;
use crate::project::Project;
use std::io;

/// Names of files and folders that decide what is installed, built or run.
const NAMES: [&str; 62] = [
    ".github",
    ".gitlab",
    ".gitlab-ci.yml",
    ".circleci",
    ".buildkite",
    ".husky",
    ".claude",
    ".codex",
    ".cursor",
    ".vscode",
    ".devcontainer",
    ".gitmodules",
    ".gitattributes",
    ".npmrc",
    ".yarnrc",
    ".yarnrc.yml",
    ".nvmrc",
    ".tool-versions",
    ".pre-commit-config.yaml",
    "agents.md",
    "claude.md",
    "gemini.md",
    "codeowners",
    "jenkinsfile",
    "dockerfile",
    "makefile",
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
    "gemfile",
    "composer.json",
    "pom.xml",
    "mix.exs",
    "pubspec.yaml",
    "flake.nix",
    "podfile",
    "package.swift",
    "wrangler.toml",
    "vercel.json",
    "netlify.toml",
    "fly.toml",
    "firebase.json",
    "app.yaml",
    "manifest.json",
    "deno.json",
];

/// The same by the end of a name. Pictures and styles change how it looks.
const ENDS: [&str; 26] = [
    ".lock",
    ".lockb",
    "-lock.yaml",
    ".resolved",
    ".gradle",
    ".gradle.kts",
    ".csproj",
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
            || part.contains(".config.")
            || part.starts_with("tsconfig")
            || part.starts_with(".eslintrc")
    }) || ENDS.iter().any(|end| low.ends_with(end))
        || path
            .split('/')
            .flat_map(words)
            .any(|word| WORDS.contains(&&*word))
        || own.iter().any(mentioned)
}

/// The first thing in this change that a person has to see.
pub fn reason(
    project: &Project,
    base: &str,
    head: &str,
    own: &[String],
) -> io::Result<Option<String>> {
    let ask = |kind: &[&str]| {
        let args = [
            &["diff-tree", "-r", "--no-renames"][..],
            kind,
            &[base, head],
        ];
        git(&project.root, &args.concat())
    };
    // `:100644 100755 OLD NEW M<tab>path`
    for line in ask(&["--raw"])?.lines() {
        let Some((modes, path)) = line.split_once('\t') else {
            continue;
        };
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
    }
    // `added<tab>removed<tab>path`, and `-` for a file that isn't text.
    for line in ask(&["--numstat"])?.lines() {
        let mut parts = line.splitn(3, '\t');
        let (added, removed) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        let path = parts.next().unwrap_or("");
        if added == "-" {
            return Ok(Some(format!("{path} is not a text file")));
        }
        if is_test(path) && removed != "0" {
            return Ok(Some(format!("it changes existing tests in {path}")));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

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

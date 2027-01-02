//! Lightweight asynchronous Git repository status probe for the subtle toolbar pill.

use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitRepoStatus {
    pub branch: String,
    pub changed_count: usize,
}

impl GitRepoStatus {
    pub fn pill_text(&self) -> String {
        if self.changed_count == 0 {
            format!("⎇ {} ✓", self.branch)
        } else {
            format!("⎇ {} • {}", self.branch, self.changed_count)
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.changed_count > 0
    }
}

/// Parses the output of `git status --porcelain=v1 --branch`.
pub fn parse_porcelain_v1_branch(output: &str) -> Option<GitRepoStatus> {
    let mut lines = output.lines();
    let header = lines.next()?.trim();
    let branch_part = header.strip_prefix("## ")?;

    let branch = if let Some(rest) = branch_part.strip_prefix("No commits yet on ") {
        rest.trim().to_string()
    } else if let Some(rest) = branch_part.strip_prefix("Initial commit on ") {
        rest.trim().to_string()
    } else if branch_part.starts_with("HEAD (no branch)") {
        "HEAD".to_string()
    } else {
        branch_part
            .split("...")
            .next()
            .unwrap_or(branch_part)
            .split_whitespace()
            .next()
            .unwrap_or("HEAD")
            .to_string()
    };

    if branch.is_empty() {
        return None;
    }

    let changed_count = lines.filter(|line| !line.trim().is_empty()).count();
    Some(GitRepoStatus {
        branch,
        changed_count,
    })
}

/// Checks whether `dir` is inside a Git repository and returns its branch + dirty count.
/// Returns `None` cleanly if `git` is unavailable or `dir` is not a repository.
pub fn probe_git_status(dir: &Path) -> Option<GitRepoStatus> {
    if !dir.is_dir() {
        return None;
    }
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["status", "--porcelain=v1", "--branch"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    parse_porcelain_v1_branch(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_clean_branch() {
        let out = "## main...origin/main\n";
        let st = parse_porcelain_v1_branch(out).expect("clean branch");
        assert_eq!(st.branch, "main");
        assert_eq!(st.changed_count, 0);
        assert!(!st.is_dirty());
        assert_eq!(st.pill_text(), "⎇ main ✓");
    }

    #[test]
    fn parses_dirty_branch_with_ahead_marker() {
        let out = "## feat/files...origin/feat/files [ahead 2]\n M src/main.rs\n?? src/new.rs\nD  old.txt\n";
        let st = parse_porcelain_v1_branch(out).expect("dirty branch");
        assert_eq!(st.branch, "feat/files");
        assert_eq!(st.changed_count, 3);
        assert!(st.is_dirty());
        assert_eq!(st.pill_text(), "⎇ feat/files • 3");
    }

    #[test]
    fn parses_initial_commit_and_detached_head() {
        let init = "## No commits yet on main\nA  README.md\n";
        let st_init = parse_porcelain_v1_branch(init).expect("initial commit");
        assert_eq!(st_init.branch, "main");
        assert_eq!(st_init.changed_count, 1);

        let detached = "## HEAD (no branch)\n";
        let st_det = parse_porcelain_v1_branch(detached).expect("detached head");
        assert_eq!(st_det.branch, "HEAD");
        assert_eq!(st_det.changed_count, 0);
        assert_eq!(st_det.pill_text(), "⎇ HEAD ✓");
    }

    #[test]
    fn returns_none_for_invalid_output() {
        assert_eq!(parse_porcelain_v1_branch(""), None);
        assert_eq!(parse_porcelain_v1_branch("fatal: not a git repository"), None);
    }
}

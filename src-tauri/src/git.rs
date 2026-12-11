use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use rusqlite::Connection;
use tauri::{AppHandle, Emitter, Manager};

use crate::db::{self, mark_merged_if_open, open_tasks, set_git_error, Db};
use crate::tray;

const POLL_INTERVAL: Duration = Duration::from_secs(45);
const LOG_LIMIT: &str = "2000";

pub enum PollKind {
    Project(String),
}

pub struct Poller {
    pub tx: std::sync::Mutex<Sender<PollKind>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservedCommit {
    pub sha: String,
    pub subject: String,
}

pub struct Scan {
    pub commits: Vec<ObservedCommit>,
    pub warning: Option<String>,
}

pub fn subject_matches(subject: &str, number: i64) -> bool {
    leading_task_number(subject) == Some(number)
}

pub fn leading_task_number(subject: &str) -> Option<i64> {
    let rest = subject.trim_start();
    let rest = rest.strip_prefix('#').unwrap_or(rest);
    let mut digits = 0usize;
    for byte in rest.bytes() {
        if byte.is_ascii_digit() {
            digits += 1;
        } else {
            break;
        }
    }
    if digits == 0 {
        return None;
    }
    let number: i64 = rest[..digits].parse().ok()?;
    if number <= 0 {
        return None;
    }
    if digits == rest.len() {
        return Some(number);
    }
    let next = rest[digits..].chars().next()?;
    if next == ':' || next.is_whitespace() {
        Some(number)
    } else {
        None
    }
}

pub fn apply_observed_commits(conn: &Connection, project_id: &str, commits: &[ObservedCommit]) -> Result<usize, String> {
    let tasks = open_tasks(conn, project_id)?;
    let mut changed = 0;
    for task in tasks {
        if let Some(commit) = commits.iter().find(|commit| subject_matches(&commit.subject, task.number)) {
            if mark_merged_if_open(conn, &task.id, &commit.sha, &commit.subject)? {
                changed += 1;
            }
        }
    }
    Ok(changed)
}

pub fn spawn(app: AppHandle) -> Sender<PollKind> {
    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .name("git-poller".into())
        .spawn(move || poll_loop(app, rx))
        .expect("git poller");
    tx
}

fn poll_loop(app: AppHandle, rx: Receiver<PollKind>) {
    poll(&app, None);
    let mut next = Instant::now() + POLL_INTERVAL;
    loop {
        let wait = next.saturating_duration_since(Instant::now());
        match rx.recv_timeout(wait) {
            Ok(PollKind::Project(id)) => poll(&app, Some(id.as_str())),
            Err(RecvTimeoutError::Timeout) => {
                poll(&app, None);
                next = Instant::now() + POLL_INTERVAL;
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

fn poll(app: &AppHandle, only: Option<&str>) {
    let db = app.state::<Db>();
    let targets = {
        let conn = db::lock(&db);
        match db::repo_targets(&conn) {
            Ok(targets) => targets,
            Err(error) => {
                eprintln!("tasker: не удалось прочитать репозитории: {error}");
                return;
            }
        }
    };
    let mut dirty = false;
    for target in targets {
        if only.is_some_and(|id| id != target.id) {
            continue;
        }
        let scan = scan_repository(Path::new(&target.repo_path), &target.watch_branch);
        let conn = db::lock(&db);
        let project_changed = match scan {
            Ok(scan) => apply_scan(&conn, &target.id, scan),
            Err(error) => set_git_error(&conn, &target.id, Some(error.as_str())),
        };
        match project_changed {
            Ok(changed) => dirty |= changed,
            Err(error) => eprintln!("tasker: не удалось записать результат git: {error}"),
        }
    }
    if dirty {
        publish(app);
    }
}

fn apply_scan(conn: &Connection, project_id: &str, scan: Scan) -> Result<bool, String> {
    let merged = apply_observed_commits(conn, project_id, &scan.commits)?;
    let error_changed = set_git_error(conn, project_id, scan.warning.as_deref())?;
    Ok(merged > 0 || error_changed)
}

fn publish(app: &AppHandle) {
    let db = app.state::<Db>();
    let state = {
        let conn = db::lock(&db);
        let revision = db.revision.fetch_add(1, Ordering::Relaxed) + 1;
        match db::load_state(&conn) {
            Ok(mut state) => {
                state.revision = revision;
                tray::set_review_count(app, state.review_count);
                state
            }
            Err(error) => {
                eprintln!("tasker: не удалось прочитать состояние: {error}");
                return;
            }
        }
    };
    let _ = app.emit("state-changed", &state);
}

pub fn scan_repository(repo: &Path, branch: &str) -> Result<Scan, String> {
    if !repo.is_dir() {
        return Err("Папка репозитория не найдена".into());
    }
    let path = repo.to_string_lossy();
    if path.starts_with('-') || path.contains('\0') {
        return Err("Некорректный путь к репозиторию".into());
    }
    let inside = run_git(repo, &["rev-parse", "--is-inside-work-tree"], Duration::from_secs(10))?;
    if inside != "true" {
        return Err("Это не git-репозиторий".into());
    }
    let branch = branch.trim().strip_prefix("origin/").unwrap_or(branch.trim());
    if branch.is_empty() {
        return Err("Не указана ветка".into());
    }

    let mut warning = None;
    let remotes = run_git(repo, &["remote"], Duration::from_secs(10))?;
    if remotes.lines().any(|line| line.trim() == "origin") {
        if let Err(error) = run_git(repo, &["fetch", "--prune", "origin", branch], Duration::from_secs(20)) {
            warning = Some(format!("Не удалось обновить origin/{branch}: {error}"));
        }
    }

    let remote_ref = format!("refs/remotes/origin/{branch}");
    let local_ref = format!("refs/heads/{branch}");
    let selected = if ref_exists(repo, &remote_ref) {
        remote_ref
    } else if ref_exists(repo, &local_ref) {
        local_ref
    } else {
        let missing = format!("Ветка {branch} не найдена");
        return Err(match warning {
            Some(warning) => format!("{warning}. {missing}"),
            None => missing,
        });
    };

    let log = run_git(
        repo,
        &["log", "-n", LOG_LIMIT, "--no-merges", "--pretty=format:%H%x09%s", &selected],
        Duration::from_secs(20),
    )?;
    Ok(Scan {
        commits: parse_log(&log),
        warning,
    })
}

fn ref_exists(repo: &Path, reference: &str) -> bool {
    run_git(repo, &["rev-parse", "--verify", "--quiet", reference], Duration::from_secs(10)).is_ok()
}

pub fn parse_log(log: &str) -> Vec<ObservedCommit> {
    log.lines()
        .filter(|line| !line.is_empty())
        .filter_map(|line| {
            let (sha, subject) = line.split_once('\t')?;
            if sha.len() < 7 {
                return None;
            }
            Some(ObservedCommit {
                sha: sha.to_string(),
                subject: subject.to_string(),
            })
        })
        .collect()
}

fn run_git(repo: &Path, args: &[&str], timeout: Duration) -> Result<String, String> {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(repo)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never");
    let mut child = command
        .spawn()
        .map_err(|error| format!("Не удалось запустить git: {error}"))?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                let output = child
                    .wait_with_output()
                    .map_err(|error| format!("Не удалось прочитать вывод git: {error}"))?;
                if output.status.success() {
                    return Ok(String::from_utf8_lossy(&output.stdout).trim().to_string());
                }
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
                let detail = if stderr.is_empty() { stdout } else { stderr };
                return Err(if detail.is_empty() {
                    format!("git завершился с кодом {}", output.status)
                } else {
                    detail
                });
            }
            Ok(None) if started.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Превышено время ожидания git".into());
            }
            Ok(None) => thread::sleep(Duration::from_millis(30)),
            Err(error) => return Err(format!("Не удалось дождаться git: {error}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{self, open_memory};
    use crate::model::TaskStatus;
    use std::fs;
    use std::process::Command;

    #[test]
    fn subject_matches_leading_task_numbers_only() {
        let samples = [
            ("123 fix", 123, true),
            ("123: fix", 123, true),
            ("123 - fix", 123, true),
            ("#123 fix", 123, true),
            ("#123: fix", 123, true),
            ("  #0123: keep", 123, true),
            ("123", 123, true),
            ("fix 123 login", 123, false),
            ("1234 fix", 123, false),
            ("1234: fix", 123, false),
            ("1234: fix", 1234, true),
            ("123fix", 123, false),
            ("Merge branch 'feature'", 123, false),
        ];
        for (subject, number, expected) in samples {
            assert_eq!(subject_matches(subject, number), expected, "{subject} / {number}");
        }
    }

    #[test]
    fn review_task_merges_once_and_review_count_drops() {
        let conn = open_memory();
        db::create_project(&conn, "Demo").unwrap();
        let state = db::load_state(&conn).unwrap();
        let project_id = state.projects[0].id.clone();
        db::create_task(&conn, &project_id, "#123", "Починить вход").unwrap();
        db::create_task(&conn, &project_id, "456", "Другая").unwrap();
        let state = db::load_state(&conn).unwrap();
        let review_id = state.projects[0]
            .columns
            .iter()
            .find(|column| column.is_review)
            .unwrap()
            .id
            .clone();
        let task_123 = state.projects[0].tasks.iter().find(|task| task.number == 123).unwrap();
        let task_456 = state.projects[0].tasks.iter().find(|task| task.number == 456).unwrap();
        db::set_task_column(&conn, &task_123.id, &review_id).unwrap();
        db::set_task_column(&conn, &task_456.id, &review_id).unwrap();
        assert_eq!(db::load_state(&conn).unwrap().review_count, 2);

        let commits = vec![
            ObservedCommit { sha: "aaaaaaaa".into(), subject: "fix 123 login".into() },
            ObservedCommit { sha: "bbbbbbbb".into(), subject: "1234: соседний номер".into() },
            ObservedCommit { sha: "cccccccc".into(), subject: "123: Починить вход".into() },
        ];
        assert_eq!(apply_observed_commits(&conn, &project_id, &commits).unwrap(), 1);
        let state = db::load_state(&conn).unwrap();
        assert_eq!(state.review_count, 1);
        let merged = state.projects[0].tasks.iter().find(|task| task.number == 123).unwrap();
        assert_eq!(merged.status, TaskStatus::Merged);
        assert_eq!(merged.merged_commit.as_deref(), Some("cccccccc"));
        assert_eq!(merged.merged_subject.as_deref(), Some("123: Починить вход"));
        let still_review = state.projects[0].tasks.iter().find(|task| task.number == 456).unwrap();
        assert_eq!(still_review.status, TaskStatus::Active);
        assert_eq!(still_review.column_id.as_deref(), Some(review_id.as_str()));

        let updated_at = merged.updated_at.clone();
        assert_eq!(apply_observed_commits(&conn, &project_id, &commits).unwrap(), 0);
        let again = db::load_state(&conn).unwrap();
        let merged_again = again.projects[0].tasks.iter().find(|task| task.number == 123).unwrap();
        assert_eq!(merged_again.status, TaskStatus::Merged);
        assert_eq!(merged_again.updated_at, updated_at);
        assert_eq!(again.review_count, 1);
    }

    #[test]
    fn scan_skips_merge_commits() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("test-repos").join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-b", "dev"]);
        fs::write(dir.join("a.txt"), "a").unwrap();
        git(&dir, &["add", "a.txt"]);
        git(&dir, &["commit", "-m", "123: first"]);
        git(&dir, &["checkout", "-b", "feature"]);
        fs::write(dir.join("b.txt"), "b").unwrap();
        git(&dir, &["add", "b.txt"]);
        git(&dir, &["commit", "-m", "side work"]);
        git(&dir, &["checkout", "dev"]);
        git(&dir, &["merge", "--no-ff", "feature", "-m", "Merge branch feature"]);

        let scan = scan_repository(&dir, "dev").unwrap();
        let subjects: Vec<_> = scan.commits.iter().map(|commit| commit.subject.as_str()).collect();
        assert!(subjects.contains(&"123: first"));
        assert!(subjects.contains(&"side work"));
        assert!(!subjects.iter().any(|subject| subject.contains("Merge")));
        assert!(scan.warning.is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    fn git(dir: &Path, args: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .env("GIT_AUTHOR_NAME", "Tasker Test")
            .env("GIT_AUTHOR_EMAIL", "tasker@example.com")
            .env("GIT_COMMITTER_NAME", "Tasker Test")
            .env("GIT_COMMITTER_EMAIL", "tasker@example.com")
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }
}

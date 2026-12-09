use serde::Serialize;

pub const PALETTE: [&str; 12] = [
    "#E5484D",
    "#F76B15",
    "#E5A000",
    "#30A46C",
    "#12A594",
    "#0090FF",
    "#3E63DD",
    "#8E4EC6",
    "#D6409F",
    "#A18072",
    "#7C66DC",
    "#00A2C7",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Todo,
    InProgress,
    Review,
    Testing,
    Merged,
}

impl TaskStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Todo => "todo",
            Self::InProgress => "in_progress",
            Self::Review => "review",
            Self::Testing => "testing",
            Self::Merged => "merged",
        }
    }

    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "todo" => Ok(Self::Todo),
            "in_progress" => Ok(Self::InProgress),
            "review" => Ok(Self::Review),
            "testing" => Ok(Self::Testing),
            "merged" => Ok(Self::Merged),
            _ => Err("Неизвестный статус".into()),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusCounts {
    pub todo: i64,
    pub in_progress: i64,
    pub review: i64,
    pub testing: i64,
    pub merged: i64,
}

impl StatusCounts {
    pub fn bump(&mut self, status: TaskStatus) {
        match status {
            TaskStatus::Todo => self.todo += 1,
            TaskStatus::InProgress => self.in_progress += 1,
            TaskStatus::Review => self.review += 1,
            TaskStatus::Testing => self.testing += 1,
            TaskStatus::Merged => self.merged += 1,
        }
    }
}

impl Default for StatusCounts {
    fn default() -> Self {
        Self {
            todo: 0,
            in_progress: 0,
            review: 0,
            testing: 0,
            merged: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub project_id: String,
    pub number: i64,
    pub title: String,
    pub status: TaskStatus,
    pub task_url: Option<String>,
    pub mr_url: Option<String>,
    pub merged_commit: Option<String>,
    pub merged_subject: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDetails {
    pub id: String,
    pub name: String,
    pub color: String,
    pub repo_path: Option<String>,
    pub watch_branch: String,
    pub git_error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub counts: StatusCounts,
    pub tasks: Vec<Task>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppState {
    pub view: String,
    pub projects: Vec<ProjectDetails>,
    pub review_count: i64,
    pub revision: u64,
}

pub fn next_color(used: &[String]) -> String {
    if let Some(color) = PALETTE.iter().find(|color| !used.iter().any(|item| item == *color)) {
        return (*color).to_string();
    }
    PALETTE
        .iter()
        .min_by_key(|color| used.iter().filter(|item| item == color).count())
        .copied()
        .unwrap_or(PALETTE[0])
        .to_string()
}

pub fn normalize_task_number(input: &str) -> Result<i64, String> {
    let trimmed = input.trim();
    let digits = trimmed.strip_prefix('#').unwrap_or(trimmed).trim();
    if digits.is_empty() || !digits.chars().all(|ch| ch.is_ascii_digit()) {
        return Err("Номер задачи должен быть целым числом".into());
    }
    let number: i64 = digits
        .parse()
        .map_err(|_| "Номер задачи слишком большой".to_string())?;
    if number <= 0 {
        return Err("Номер задачи должен быть больше нуля".into());
    }
    Ok(number)
}

pub fn normalize_http_url(input: &str) -> Result<Option<String>, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > 2000 {
        return Err("Ссылка слишком длинная".into());
    }
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        return Err("Ссылка должна начинаться с http:// или https://".into());
    }
    if trimmed.chars().any(|ch| ch.is_whitespace() || ch.is_control()) {
        return Err("В ссылке не должно быть пробелов".into());
    }
    Ok(Some(trimmed.to_string()))
}

pub fn normalize_branch(input: &str) -> Result<String, String> {
    let mut branch = input.trim();
    if branch.is_empty() {
        return Ok("dev".to_string());
    }
    branch = branch.strip_prefix("origin/").unwrap_or(branch);
    if branch.is_empty()
        || branch.starts_with('-')
        || branch.contains("..")
        || branch.chars().any(|ch| ch.is_whitespace() || ch == '\0')
    {
        return Err("Некорректное имя ветки".into());
    }
    Ok(branch.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assigns_first_unused_palette_color() {
        assert_eq!(next_color(&[]), PALETTE[0]);
        let used = vec![PALETTE[0].to_string()];
        assert_eq!(next_color(&used), PALETTE[1]);
    }

    #[test]
    fn normalizes_task_numbers() {
        assert_eq!(normalize_task_number("  #0123 ").unwrap(), 123);
        assert!(normalize_task_number("0").is_err());
        assert!(normalize_task_number("12a").is_err());
    }

    #[test]
    fn accepts_http_links_and_rejects_other_schemes() {
        assert_eq!(normalize_http_url("  ").unwrap(), None);
        assert_eq!(
            normalize_http_url(" https://gitlab.example/mr/3 ").unwrap().as_deref(),
            Some("https://gitlab.example/mr/3")
        );
        assert!(normalize_http_url("javascript:alert(1)").is_err());
        assert!(normalize_http_url("file:///etc/passwd").is_err());
        assert!(normalize_http_url("https://example.com/a b").is_err());
    }
}

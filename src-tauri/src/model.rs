use serde::{Deserialize, Serialize};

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
    Active,
    Merged,
}

impl TaskStatus {
    pub fn from_db(value: &str) -> Self {
        if value == "merged" {
            Self::Merged
        } else {
            Self::Active
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    pub id: String,
    pub name: String,
    pub position: i64,
    pub is_review: bool,
    pub is_testing: bool,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub project_id: String,
    pub number: i64,
    pub title: String,
    pub status: TaskStatus,
    pub column_id: Option<String>,
    pub task_url: Option<String>,
    pub mr_urls: Vec<String>,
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
    pub columns: Vec<Column>,
    pub tasks: Vec<Task>,
    pub notes: Vec<NoteSummary>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteSummary {
    pub id: String,
    pub title: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteBlock {
    pub id: String,
    pub kind: NoteBlockKind,
    pub text: String,
    #[serde(default)]
    pub language: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum NoteBlockKind {
    Text,
    Code,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub project_id: String,
    pub project_name: String,
    pub title: String,
    pub blocks: Vec<NoteBlock>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MuscleProgress {
    pub muscle: String,
    pub weekly_sets: i64,
    pub done_sets: i64,
    pub total_sets: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Exercise {
    pub id: String,
    pub name: String,
    pub muscle: String,
    pub sets: i64,
    pub weight: f64,
    pub start_weight: f64,
    pub day: i64,
    pub done: bool,
    pub position: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExerciseTemplate {
    pub id: String,
    pub name: String,
    pub muscle: String,
    pub sets: i64,
    pub weight: f64,
    pub start_weight: f64,
    pub position: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayHabit {
    pub day: i64,
    pub walked: bool,
    pub overate: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PastWeek {
    pub id: String,
    pub starts_on: String,
    pub exercises: Vec<Exercise>,
    pub walked_days: i64,
    pub overate_days: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkoutBoard {
    pub muscles: Vec<MuscleProgress>,
    pub templates: Vec<ExerciseTemplate>,
    pub exercises: Vec<Exercise>,
    pub past_weeks: Vec<PastWeek>,
    pub habits: Vec<DayHabit>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppState {
    pub view: String,
    pub section: String,
    pub projects: Vec<ProjectDetails>,
    pub review_count: i64,
    pub workout: WorkoutBoard,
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

pub fn normalize_column_name(input: &str) -> Result<String, String> {
    let name = input.trim();
    if name.is_empty() {
        return Err("Введите название колонки".into());
    }
    if name.chars().count() > 40 {
        return Err("Название колонки слишком длинное".into());
    }
    Ok(name.to_string())
}

pub fn normalize_muscle(input: &str) -> Result<String, String> {
    let muscle = input.trim();
    if muscle.is_empty() {
        return Err("Введите название группы мышц".into());
    }
    if muscle.chars().count() > 40 {
        return Err("Название группы мышц слишком длинное".into());
    }
    Ok(muscle.to_string())
}

pub fn normalize_sets(sets: i64) -> Result<i64, String> {
    if (1..=99).contains(&sets) {
        Ok(sets)
    } else {
        Err("Подходов должно быть от 1 до 99".into())
    }
}

pub fn normalize_weekly_sets(sets: i64) -> Result<i64, String> {
    if (0..=300).contains(&sets) {
        Ok(sets)
    } else {
        Err("Цель по подходам должна быть от 0 до 300".into())
    }
}

pub fn normalize_weight(input: &str) -> Result<f64, String> {
    let trimmed = input.trim().replace(',', ".");
    if trimmed.is_empty() {
        return Err("Укажите вес".into());
    }
    let value: f64 = trimmed.parse().map_err(|_| "Вес должен быть числом".to_string())?;
    if !value.is_finite() || value < 0.0 || value > 1000.0 {
        return Err("Некорректный вес".into());
    }
    Ok((value * 100.0).round() / 100.0)
}

pub fn normalize_day(day: i64) -> Result<i64, String> {
    if (0..=6).contains(&day) {
        Ok(day)
    } else {
        Err("Неизвестный день недели".into())
    }
}

pub fn normalize_exercise_name(input: &str) -> Result<String, String> {
    let name = input.trim();
    if name.is_empty() {
        return Err("Введите название упражнения".into());
    }
    if name.chars().count() > 80 {
        return Err("Название упражнения слишком длинное".into());
    }
    Ok(name.to_string())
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
    fn normalizes_column_names() {
        assert_eq!(normalize_column_name("  Готово ").unwrap(), "Готово");
        assert!(normalize_column_name("   ").is_err());
        assert!(normalize_column_name(&"а".repeat(41)).is_err());
    }

    #[test]
    fn normalizes_workout_inputs() {
        assert_eq!(normalize_muscle("  Предплечья ").unwrap(), "Предплечья");
        assert!(normalize_muscle("   ").is_err());
        assert!(normalize_muscle(&"а".repeat(41)).is_err());
        assert_eq!(normalize_weight(" 72,5 ").unwrap(), 72.5);
        assert!(normalize_weight("-1").is_err());
        assert!(normalize_sets(0).is_err());
        assert_eq!(normalize_weekly_sets(0).unwrap(), 0);
        assert!(normalize_day(7).is_err());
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

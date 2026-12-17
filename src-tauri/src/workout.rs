use std::collections::HashMap;

use chrono::{Datelike, Duration, Local, NaiveDate, SecondsFormat, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use crate::model::{
    normalize_day, normalize_exercise_name, normalize_muscle, normalize_sets, normalize_weekly_sets, normalize_weight, DayHabit,
    Exercise, ExerciseTemplate, MuscleProgress, PastWeek, WorkoutBoard,
};

const DEFAULT_MUSCLES: [&str; 9] = [
    "Грудь",
    "Спина",
    "Бицепс",
    "Трицепс",
    "Плечи",
    "Икры",
    "Ноги",
    "Поясница",
    "Пресс",
];

const LEGACY_MUSCLES: [(&str, &str); 9] = [
    ("chest", "Грудь"),
    ("back", "Спина"),
    ("biceps", "Бицепс"),
    ("triceps", "Трицепс"),
    ("shoulders", "Плечи"),
    ("calves", "Икры"),
    ("legs", "Ноги"),
    ("lower_back", "Поясница"),
    ("abs", "Пресс"),
];

pub fn ensure(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS muscle_targets (
            muscle TEXT PRIMARY KEY,
            weekly_sets INTEGER NOT NULL,
            position INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS exercise_templates (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            muscle TEXT NOT NULL,
            sets INTEGER NOT NULL,
            weight REAL NOT NULL,
            start_weight REAL NOT NULL,
            position INTEGER NOT NULL,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS exercises (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            muscle TEXT NOT NULL,
            sets INTEGER NOT NULL,
            weight REAL NOT NULL,
            start_weight REAL NOT NULL,
            day INTEGER NOT NULL,
            done INTEGER NOT NULL DEFAULT 0,
            position INTEGER NOT NULL,
            template_id TEXT,
            week_id TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS workout_weeks (
            id TEXT PRIMARY KEY,
            starts_on TEXT NOT NULL,
            closed_at TEXT,
            created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS day_habits (
            week_id TEXT NOT NULL,
            day INTEGER NOT NULL,
            walked INTEGER NOT NULL DEFAULT 0,
            overate INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (week_id, day)
        );
        ",
    )
    .map_err(|error| format!("Не удалось создать расписание тренировок: {error}"))?;
    ensure_column(conn, "muscle_targets", "position", "ALTER TABLE muscle_targets ADD COLUMN position INTEGER NOT NULL DEFAULT 0")?;
    ensure_column(conn, "exercises", "template_id", "ALTER TABLE exercises ADD COLUMN template_id TEXT")?;
    ensure_column(conn, "exercises", "week_id", "ALTER TABLE exercises ADD COLUMN week_id TEXT")?;
    migrate_legacy_muscles(conn)?;
    seed_default_muscles(conn)?;
    backfill_templates(conn)?;
    Ok(())
}

pub fn load(conn: &Connection) -> Result<WorkoutBoard, String> {
    sync_open_week(conn)?;
    let open_id = open_week(conn)?.map(|(id, _)| id).unwrap_or_default();
    let mut targets = conn
        .prepare("SELECT muscle, weekly_sets, position FROM muscle_targets ORDER BY position ASC, muscle ASC")
        .map_err(|error| error.to_string())?;
    let mut muscles = targets
        .query_map([], |row| {
            Ok(MuscleProgress {
                muscle: row.get(0)?,
                weekly_sets: row.get(1)?,
                done_sets: 0,
                total_sets: 0,
            })
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    drop(targets);

    let mut templates_query = conn
        .prepare(
            "SELECT id, name, muscle, sets, weight, start_weight, position
             FROM exercise_templates ORDER BY position ASC, id ASC",
        )
        .map_err(|error| error.to_string())?;
    let templates = templates_query
        .query_map([], |row| {
            Ok(ExerciseTemplate {
                id: row.get(0)?,
                name: row.get(1)?,
                muscle: row.get(2)?,
                sets: row.get(3)?,
                weight: row.get(4)?,
                start_weight: row.get(5)?,
                position: row.get(6)?,
            })
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    drop(templates_query);

    let mut statement = conn
        .prepare(
            "SELECT id, name, muscle, sets, weight, start_weight, day, done, position, week_id
             FROM exercises ORDER BY day ASC, position ASC, id ASC",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                Exercise {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    muscle: row.get(2)?,
                    sets: row.get(3)?,
                    weight: row.get(4)?,
                    start_weight: row.get(5)?,
                    day: row.get(6)?,
                    done: row.get::<_, i64>(7)? != 0,
                    position: row.get(8)?,
                },
                row.get::<_, Option<String>>(9)?,
            ))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    drop(statement);

    let mut exercises = Vec::new();
    let mut archived: HashMap<String, Vec<Exercise>> = HashMap::new();
    for (exercise, week_id) in rows {
        if week_id.as_deref() == Some(open_id.as_str()) {
            exercises.push(exercise);
        } else if let Some(week_id) = week_id {
            archived.entry(week_id).or_default().push(exercise);
        }
    }

    let mut weeks_query = conn
        .prepare(
            "SELECT id, starts_on FROM workout_weeks
             WHERE closed_at IS NOT NULL
             ORDER BY starts_on DESC, closed_at DESC",
        )
        .map_err(|error| error.to_string())?;
    let closed_weeks = weeks_query
        .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    drop(weeks_query);
    let mut past_weeks = Vec::new();
    for (id, starts_on) in closed_weeks {
        let exercises = archived.remove(&id).unwrap_or_default();
        let (walked_days, overate_days) = habit_counts(conn, &id)?;
        if exercises.is_empty() && walked_days == 0 && overate_days == 0 {
            continue;
        }
        past_weeks.push(PastWeek {
            id,
            starts_on,
            exercises,
            walked_days,
            overate_days,
        });
    }
    let habits = load_habits(conn, &open_id)?;

    for exercise in &exercises {
        if !muscles.iter().any(|muscle| muscle.muscle == exercise.muscle) {
            muscles.push(MuscleProgress {
                muscle: exercise.muscle.clone(),
                weekly_sets: 0,
                done_sets: 0,
                total_sets: 0,
            });
        }
    }
    for template in &templates {
        if !muscles.iter().any(|muscle| muscle.muscle == template.muscle) {
            muscles.push(MuscleProgress {
                muscle: template.muscle.clone(),
                weekly_sets: 0,
                done_sets: 0,
                total_sets: 0,
            });
        }
    }
    let totals = lifetime_done_sets(conn)?;
    for muscle in &mut muscles {
        muscle.done_sets = exercises
            .iter()
            .filter(|exercise| exercise.done && exercise.muscle == muscle.muscle)
            .map(|exercise| exercise.sets)
            .sum();
        muscle.total_sets = totals.get(&muscle.muscle).copied().unwrap_or(0);
    }
    Ok(WorkoutBoard {
        muscles,
        templates,
        exercises,
        past_weeks,
        habits,
    })
}

pub fn create_muscle(conn: &Connection, name: &str) -> Result<(), String> {
    let name = normalize_muscle(name)?;
    if muscle_exists(conn, &name)? {
        return Err("Такая группа мышц уже есть".into());
    }
    let position = next_muscle_position(conn)?;
    conn.execute(
        "INSERT INTO muscle_targets (muscle, weekly_sets, position) VALUES (?1, 0, ?2)",
        params![name, position],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

pub fn delete_muscle(conn: &Connection, name: &str) -> Result<(), String> {
    let name = normalize_muscle(name)?;
    let used: i64 = conn
        .query_row(
            "SELECT
                (SELECT COUNT(*) FROM exercises WHERE muscle = ?1) +
                (SELECT COUNT(*) FROM exercise_templates WHERE muscle = ?1)",
            params![name],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    if used > 0 {
        return Err("Сначала уберите шаблоны и упражнения этой группы".into());
    }
    let deleted = conn
        .execute("DELETE FROM muscle_targets WHERE muscle = ?1", params![name])
        .map_err(|error| error.to_string())?;
    if deleted == 0 {
        return Err("Группа мышц не найдена".into());
    }
    Ok(())
}

pub fn set_muscle_target(conn: &Connection, muscle: &str, weekly_sets: i64) -> Result<(), String> {
    let muscle = require_muscle(conn, muscle)?;
    let weekly_sets = normalize_weekly_sets(weekly_sets)?;
    conn.execute(
        "UPDATE muscle_targets SET weekly_sets = ?1 WHERE muscle = ?2",
        params![weekly_sets, muscle],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

pub fn create_template(conn: &Connection, name: &str, muscle: &str, sets: i64, weight: &str) -> Result<(), String> {
    let name = normalize_exercise_name(name)?;
    let muscle = require_muscle(conn, muscle)?;
    let sets = normalize_sets(sets)?;
    let weight = normalize_weight(weight)?;
    let position = next_template_position(conn)?;
    let timestamp = now();
    conn.execute(
        "INSERT INTO exercise_templates
            (id, name, muscle, sets, weight, start_weight, position, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6, ?7, ?7)",
        params![Uuid::new_v4().to_string(), name, muscle, sets, weight, position, timestamp],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

pub fn update_template(conn: &Connection, id: &str, name: &str, muscle: &str, sets: i64, weight: &str) -> Result<(), String> {
    let name = normalize_exercise_name(name)?;
    let muscle = require_muscle(conn, muscle)?;
    let sets = normalize_sets(sets)?;
    let weight = normalize_weight(weight)?;
    let updated = conn
        .execute(
            "UPDATE exercise_templates
             SET name = ?1, muscle = ?2, sets = ?3, weight = ?4, updated_at = ?5
             WHERE id = ?6",
            params![name, muscle, sets, weight, now(), id],
        )
        .map_err(|error| error.to_string())?;
    if updated == 0 {
        return Err("Шаблон не найден".into());
    }
    Ok(())
}

pub fn delete_template(conn: &Connection, id: &str) -> Result<(), String> {
    let deleted = conn
        .execute("DELETE FROM exercise_templates WHERE id = ?1", params![id])
        .map_err(|error| error.to_string())?;
    if deleted == 0 {
        return Err("Шаблон не найден".into());
    }
    conn.execute("UPDATE exercises SET template_id = NULL WHERE template_id = ?1", params![id])
        .map_err(|error| error.to_string())?;
    Ok(())
}

pub fn schedule_template(conn: &Connection, id: &str, day: i64) -> Result<(), String> {
    let day = normalize_day(day)?;
    let source: Option<(String, String, i64, f64, f64)> = conn
        .query_row(
            "SELECT name, muscle, sets, weight, start_weight FROM exercise_templates WHERE id = ?1",
            params![id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    let Some((name, muscle, sets, weight, start_weight)) = source else {
        return Err("Шаблон не найден".into());
    };
    sync_open_week(conn)?;
    let Some((week_id, _)) = open_week(conn)? else {
        return Err("Не удалось открыть неделю".into());
    };
    let position = next_position(conn, day, &week_id)?;
    let timestamp = now();
    conn.execute(
        "INSERT INTO exercises
            (id, name, muscle, sets, weight, start_weight, day, done, position, template_id, week_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, ?9, ?10, ?11, ?11)",
        params![
            Uuid::new_v4().to_string(),
            name,
            muscle,
            sets,
            weight,
            start_weight,
            day,
            position,
            id,
            week_id,
            timestamp
        ],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

pub fn set_day_habit(conn: &Connection, day: i64, kind: &str, done: bool) -> Result<(), String> {
    let day = normalize_day(day)?;
    if kind != "walked" && kind != "overate" {
        return Err("Неизвестная отметка".into());
    }
    sync_open_week(conn)?;
    let Some((week_id, _)) = open_week(conn)? else {
        return Err("Не удалось открыть неделю".into());
    };
    conn.execute(
        "INSERT INTO day_habits (week_id, day, walked, overate) VALUES (?1, ?2, 0, 0)
         ON CONFLICT(week_id, day) DO NOTHING",
        params![week_id, day],
    )
    .map_err(|error| error.to_string())?;
    let sql = if kind == "walked" {
        "UPDATE day_habits SET walked = ?1 WHERE week_id = ?2 AND day = ?3"
    } else {
        "UPDATE day_habits SET overate = ?1 WHERE week_id = ?2 AND day = ?3"
    };
    conn.execute(sql, params![i64::from(done), week_id, day])
        .map_err(|error| error.to_string())?;
    Ok(())
}

pub fn move_exercise(conn: &Connection, id: &str, day: i64) -> Result<(), String> {
    let day = normalize_day(day)?;
    sync_open_week(conn)?;
    let Some((week_id, _)) = open_week(conn)? else {
        return Err("Не удалось открыть неделю".into());
    };
    let current: Option<(i64, Option<String>)> = conn
        .query_row(
            "SELECT day, week_id FROM exercises WHERE id = ?1",
            params![id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    let Some((current_day, exercise_week)) = current else {
        return Err("Упражнение не найдено".into());
    };
    if exercise_week.as_deref() != Some(week_id.as_str()) {
        return Err("Нельзя перенести упражнение из закрытой недели".into());
    }
    if current_day == day {
        return Ok(());
    }
    let position = next_position(conn, day, &week_id)?;
    conn.execute(
        "UPDATE exercises SET day = ?1, position = ?2, updated_at = ?3 WHERE id = ?4",
        params![day, position, now(), id],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

pub fn set_exercise_done(conn: &Connection, id: &str, done: bool) -> Result<(), String> {
    let updated = conn
        .execute(
            "UPDATE exercises SET done = ?1, updated_at = ?2 WHERE id = ?3",
            params![i64::from(done), now(), id],
        )
        .map_err(|error| error.to_string())?;
    if updated == 0 {
        return Err("Упражнение не найдено".into());
    }
    Ok(())
}

pub fn delete_exercise(conn: &Connection, id: &str) -> Result<(), String> {
    let deleted = conn
        .execute("DELETE FROM exercises WHERE id = ?1", params![id])
        .map_err(|error| error.to_string())?;
    if deleted == 0 {
        return Err("Упражнение не найдено".into());
    }
    Ok(())
}

pub fn reset_week(conn: &Connection) -> Result<(), String> {
    let monday = date_string(current_monday());
    if open_week(conn)?.is_none() {
        let id = insert_week(conn, &monday)?;
        attach_orphan_exercises(conn, &id)?;
    } else if let Some((id, _)) = open_week(conn)? {
        attach_orphan_exercises(conn, &id)?;
    }
    close_open_week(conn, &monday)
}

fn seed_default_muscles(conn: &Connection) -> Result<(), String> {
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM muscle_targets", [], |row| row.get(0))
        .map_err(|error| error.to_string())?;
    if count > 0 {
        return Ok(());
    }
    for (index, muscle) in DEFAULT_MUSCLES.iter().enumerate() {
        conn.execute(
            "INSERT INTO muscle_targets (muscle, weekly_sets, position) VALUES (?1, 0, ?2)",
            params![muscle, index as i64],
        )
        .map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn migrate_legacy_muscles(conn: &Connection) -> Result<(), String> {
    for (from, to) in LEGACY_MUSCLES {
        let from_sets: Option<i64> = conn
            .query_row("SELECT weekly_sets FROM muscle_targets WHERE muscle = ?1", params![from], |row| row.get(0))
            .optional()
            .map_err(|error| error.to_string())?;
        let Some(from_sets) = from_sets else {
            rename_muscle_refs(conn, from, to)?;
            continue;
        };
        let to_sets: Option<i64> = conn
            .query_row("SELECT weekly_sets FROM muscle_targets WHERE muscle = ?1", params![to], |row| row.get(0))
            .optional()
            .map_err(|error| error.to_string())?;
        if let Some(to_sets) = to_sets {
            conn.execute(
                "UPDATE muscle_targets SET weekly_sets = ?1 WHERE muscle = ?2",
                params![from_sets.max(to_sets), to],
            )
            .map_err(|error| error.to_string())?;
            conn.execute("DELETE FROM muscle_targets WHERE muscle = ?1", params![from])
                .map_err(|error| error.to_string())?;
        } else {
            conn.execute("UPDATE muscle_targets SET muscle = ?1 WHERE muscle = ?2", params![to, from])
                .map_err(|error| error.to_string())?;
        }
        rename_muscle_refs(conn, from, to)?;
    }
    Ok(())
}

fn rename_muscle_refs(conn: &Connection, from: &str, to: &str) -> Result<(), String> {
    conn.execute("UPDATE exercises SET muscle = ?1 WHERE muscle = ?2", params![to, from])
        .map_err(|error| error.to_string())?;
    conn.execute("UPDATE exercise_templates SET muscle = ?1 WHERE muscle = ?2", params![to, from])
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn backfill_templates(conn: &Connection) -> Result<(), String> {
    let mut statement = conn
        .prepare(
            "SELECT id, name, muscle, sets, weight, start_weight
             FROM exercises WHERE template_id IS NULL ORDER BY created_at ASC, id ASC",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, f64>(4)?,
                row.get::<_, f64>(5)?,
            ))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    drop(statement);

    for (id, name, muscle, sets, weight, start_weight) in rows {
        if !muscle_exists(conn, &muscle)? {
            let position = next_muscle_position(conn)?;
            conn.execute(
                "INSERT INTO muscle_targets (muscle, weekly_sets, position) VALUES (?1, 0, ?2)",
                params![muscle, position],
            )
            .map_err(|error| error.to_string())?;
        }
        let template_id: Option<String> = conn
            .query_row(
                "SELECT id FROM exercise_templates WHERE name = ?1 AND muscle = ?2 ORDER BY position ASC LIMIT 1",
                params![name, muscle],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| error.to_string())?;
        let template_id = if let Some(template_id) = template_id {
            conn.execute(
                "UPDATE exercise_templates
                 SET sets = ?1,
                     weight = ?2,
                     start_weight = MIN(start_weight, ?3),
                     updated_at = ?4
                 WHERE id = ?5",
                params![sets, weight, start_weight, now(), template_id],
            )
            .map_err(|error| error.to_string())?;
            template_id
        } else {
            let template_id = Uuid::new_v4().to_string();
            let position = next_template_position(conn)?;
            let timestamp = now();
            conn.execute(
                "INSERT INTO exercise_templates
                    (id, name, muscle, sets, weight, start_weight, position, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
                params![template_id, name, muscle, sets, weight, start_weight, position, timestamp],
            )
            .map_err(|error| error.to_string())?;
            template_id
        };
        conn.execute("UPDATE exercises SET template_id = ?1 WHERE id = ?2", params![template_id, id])
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn require_muscle(conn: &Connection, muscle: &str) -> Result<String, String> {
    let muscle = normalize_muscle(muscle)?;
    if muscle_exists(conn, &muscle)? {
        Ok(muscle)
    } else {
        Err("Сначала добавьте группу мышц".into())
    }
}

fn muscle_exists(conn: &Connection, muscle: &str) -> Result<bool, String> {
    conn.query_row(
        "SELECT COUNT(*) FROM muscle_targets WHERE muscle = ?1",
        params![muscle],
        |row| row.get::<_, i64>(0),
    )
    .map(|count| count > 0)
    .map_err(|error| error.to_string())
}

fn ensure_column(conn: &Connection, table: &str, column: &str, statement: &str) -> Result<(), String> {
    let mut info = conn
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(|error| error.to_string())?;
    let names = info
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    if !names.iter().any(|name| name == column) {
        conn.execute(statement, []).map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn next_muscle_position(conn: &Connection) -> Result<i64, String> {
    conn.query_row("SELECT COALESCE(MAX(position), -1) + 1 FROM muscle_targets", [], |row| row.get(0))
        .map_err(|error| error.to_string())
}

fn next_template_position(conn: &Connection) -> Result<i64, String> {
    conn.query_row(
        "SELECT COALESCE(MAX(position), -1) + 1 FROM exercise_templates",
        [],
        |row| row.get(0),
    )
    .map_err(|error| error.to_string())
}

fn next_position(conn: &Connection, day: i64, week_id: &str) -> Result<i64, String> {
    conn.query_row(
        "SELECT COALESCE(MAX(position), -1) + 1 FROM exercises WHERE day = ?1 AND week_id = ?2",
        params![day, week_id],
        |row| row.get(0),
    )
    .map_err(|error| error.to_string())
}

fn sync_open_week(conn: &Connection) -> Result<(), String> {
    let monday = date_string(current_monday());
    match open_week(conn)? {
        Some((id, starts_on)) if starts_on < monday => {
            attach_orphan_exercises(conn, &id)?;
            close_open_week(conn, &monday)?;
        }
        Some((id, _)) => attach_orphan_exercises(conn, &id)?,
        None => {
            let id = insert_week(conn, &monday)?;
            attach_orphan_exercises(conn, &id)?;
        }
    }
    Ok(())
}

fn close_open_week(conn: &Connection, next_starts_on: &str) -> Result<(), String> {
    let Some((week_id, _)) = open_week(conn)? else {
        insert_week(conn, next_starts_on)?;
        return Ok(());
    };
    let count: i64 = conn
        .query_row(
            "SELECT
                (SELECT COUNT(*) FROM exercises WHERE week_id = ?1) +
                (SELECT COUNT(*) FROM day_habits WHERE week_id = ?1 AND (walked != 0 OR overate != 0))",
            params![week_id],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    if count == 0 {
        conn.execute(
            "UPDATE workout_weeks SET starts_on = ?1 WHERE id = ?2",
            params![next_starts_on, week_id],
        )
        .map_err(|error| error.to_string())?;
        return Ok(());
    }

    let transaction = conn.unchecked_transaction().map_err(|error| error.to_string())?;
    transaction
        .execute(
            "UPDATE workout_weeks SET closed_at = ?1 WHERE id = ?2",
            params![now(), week_id],
        )
        .map_err(|error| error.to_string())?;
    let new_id = insert_week(&transaction, next_starts_on)?;
    copy_plan(&transaction, &week_id, &new_id)?;
    transaction.commit().map_err(|error| error.to_string())?;
    Ok(())
}

fn copy_plan(conn: &Connection, from_week: &str, to_week: &str) -> Result<(), String> {
    let mut statement = conn
        .prepare(
            "SELECT name, muscle, sets, weight, start_weight, day, position, template_id
             FROM exercises WHERE week_id = ?1 ORDER BY day ASC, position ASC, id ASC",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params![from_week], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, f64>(3)?,
                row.get::<_, f64>(4)?,
                row.get::<_, i64>(5)?,
                row.get::<_, i64>(6)?,
                row.get::<_, Option<String>>(7)?,
            ))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    drop(statement);
    let timestamp = now();
    for (name, muscle, sets, weight, start_weight, day, position, template_id) in rows {
        conn.execute(
            "INSERT INTO exercises
                (id, name, muscle, sets, weight, start_weight, day, done, position, template_id, week_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, ?9, ?10, ?11, ?11)",
            params![
                Uuid::new_v4().to_string(),
                name,
                muscle,
                sets,
                weight,
                start_weight,
                day,
                position,
                template_id,
                to_week,
                timestamp
            ],
        )
        .map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn attach_orphan_exercises(conn: &Connection, week_id: &str) -> Result<(), String> {
    conn.execute(
        "UPDATE exercises SET week_id = ?1 WHERE week_id IS NULL",
        params![week_id],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

fn open_week(conn: &Connection) -> Result<Option<(String, String)>, String> {
    conn.query_row(
        "SELECT id, starts_on FROM workout_weeks WHERE closed_at IS NULL ORDER BY created_at DESC LIMIT 1",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .optional()
    .map_err(|error| error.to_string())
}

fn insert_week(conn: &Connection, starts_on: &str) -> Result<String, String> {
    let id = Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO workout_weeks (id, starts_on, closed_at, created_at) VALUES (?1, ?2, NULL, ?3)",
        params![id, starts_on, now()],
    )
    .map_err(|error| error.to_string())?;
    Ok(id)
}

fn load_habits(conn: &Connection, week_id: &str) -> Result<Vec<DayHabit>, String> {
    let mut walked = [false; 7];
    let mut overate = [false; 7];
    if !week_id.is_empty() {
        let mut statement = conn
            .prepare("SELECT day, walked, overate FROM day_habits WHERE week_id = ?1")
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map(params![week_id], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, i64>(2)?))
            })
            .map_err(|error| error.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?;
        for (day, walked_value, overate_value) in rows {
            if (0..7).contains(&day) {
                walked[day as usize] = walked_value != 0;
                overate[day as usize] = overate_value != 0;
            }
        }
    }
    Ok((0..7)
        .map(|day| DayHabit {
            day,
            walked: walked[day as usize],
            overate: overate[day as usize],
        })
        .collect())
}

fn lifetime_done_sets(conn: &Connection) -> Result<HashMap<String, i64>, String> {
    let mut statement = conn
        .prepare("SELECT muscle, COALESCE(SUM(sets), 0) FROM exercises WHERE done != 0 GROUP BY muscle")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)))
        .map_err(|error| error.to_string())?;
    let mut totals = HashMap::new();
    for row in rows {
        let (muscle, sets) = row.map_err(|error| error.to_string())?;
        totals.insert(muscle, sets);
    }
    Ok(totals)
}

fn habit_counts(conn: &Connection, week_id: &str) -> Result<(i64, i64), String> {
    conn.query_row(
        "SELECT COALESCE(SUM(walked), 0), COALESCE(SUM(overate), 0) FROM day_habits WHERE week_id = ?1",
        params![week_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .map_err(|error| error.to_string())
}

fn current_monday() -> NaiveDate {
    let today = Local::now().date_naive();
    today - Duration::days(i64::from(today.weekday().num_days_from_monday()))
}

fn date_string(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_memory;

    #[test]
    fn schedules_a_copy_and_keeps_weight_progress_on_the_template() {
        let conn = open_memory();
        create_muscle(&conn, "Предплечья").unwrap();
        assert!(create_muscle(&conn, "Предплечья").is_err());
        set_muscle_target(&conn, "Грудь", 12).unwrap();
        create_template(&conn, "Жим лёжа", "Грудь", 4, "60").unwrap();
        create_template(&conn, "Разводка", "Грудь", 3, "16").unwrap();
        let board = load(&conn).unwrap();
        assert!(board.muscles.iter().all(|muscle| muscle.total_sets == 0));
        assert!(board.exercises.is_empty());
        let press = board.templates.iter().find(|template| template.name == "Жим лёжа").unwrap();
        assert_eq!(press.start_weight, 60.0);
        update_template(&conn, &press.id, "Жим лёжа", "Грудь", 4, "70").unwrap();
        schedule_template(&conn, &press.id, 0).unwrap();

        let board = load(&conn).unwrap();
        move_exercise(&conn, &board.exercises[0].id, 2).unwrap();
        let moved = load(&conn).unwrap();
        assert_eq!(moved.exercises[0].day, 2);
        move_exercise(&conn, &moved.exercises[0].id, 0).unwrap();

        let board = load(&conn).unwrap();
        let press = board.templates.iter().find(|template| template.name == "Жим лёжа").unwrap();
        assert_eq!(press.weight, 70.0);
        assert_eq!(press.start_weight, 60.0);
        assert_eq!(board.exercises.len(), 1);
        assert_eq!(board.exercises[0].name, "Жим лёжа");
        assert_eq!(board.exercises[0].weight, 70.0);
        assert_eq!(board.exercises[0].start_weight, 60.0);
        assert!(!board.exercises[0].done);
        set_exercise_done(&conn, &board.exercises[0].id, true).unwrap();

        let board = load(&conn).unwrap();
        let chest = board.muscles.iter().find(|muscle| muscle.muscle == "Грудь").unwrap();
        assert_eq!(chest.weekly_sets, 12);
        assert_eq!(chest.done_sets, 4);
        assert_eq!(chest.total_sets, 4);
        assert!(board.muscles.iter().any(|muscle| muscle.muscle == "Предплечья"));

        update_template(&conn, &press.id, "Жим лёжа", "Грудь", 5, "80").unwrap();
        schedule_template(&conn, &press.id, 0).unwrap();
        let board = load(&conn).unwrap();
        let copies: Vec<_> = board.exercises.iter().filter(|exercise| exercise.name == "Жим лёжа").collect();
        assert_eq!(copies.len(), 2);
        assert_eq!(copies[0].sets, 4);
        assert_eq!(copies[0].weight, 70.0);
        assert!(!copies[1].done);
        assert_eq!(copies[1].sets, 5);
        assert_eq!(copies[1].weight, 80.0);
        assert_eq!(copies[1].start_weight, 60.0);
        assert_eq!(board.muscles.iter().find(|muscle| muscle.muscle == "Грудь").unwrap().total_sets, 4);

        set_day_habit(&conn, 0, "walked", true).unwrap();
        set_day_habit(&conn, 1, "walked", true).unwrap();
        set_day_habit(&conn, 3, "overate", true).unwrap();
        let board = load(&conn).unwrap();
        assert_eq!(board.habits.iter().filter(|habit| habit.walked).count(), 2);
        assert_eq!(board.habits.iter().filter(|habit| habit.overate).count(), 1);

        delete_muscle(&conn, "Икры").unwrap();
        ensure(&conn).unwrap();
        let board = load(&conn).unwrap();
        assert!(board.muscles.iter().all(|muscle| muscle.muscle != "Икры"));
        assert!(delete_muscle(&conn, "Грудь").is_err());

        reset_week(&conn).unwrap();
        let board = load(&conn).unwrap();
        let chest = board.muscles.iter().find(|muscle| muscle.muscle == "Грудь").unwrap();
        assert_eq!(chest.done_sets, 0);
        assert_eq!(chest.total_sets, 4);
        assert_eq!(board.exercises.len(), 2);
        assert!(board.exercises.iter().all(|exercise| !exercise.done));
        assert_eq!(board.past_weeks.len(), 1);
        let saved = &board.past_weeks[0].exercises;
        assert_eq!(saved.len(), 2);
        assert!(saved.iter().any(|exercise| exercise.done && exercise.weight == 70.0));
        assert!(saved.iter().any(|exercise| !exercise.done && exercise.weight == 80.0));
        assert_eq!(board.past_weeks[0].walked_days, 2);
        assert_eq!(board.past_weeks[0].overate_days, 1);
        assert!(board.habits.iter().all(|habit| !habit.walked && !habit.overate));

        let previous = date_string(current_monday() - Duration::days(7));
        conn.execute(
            "UPDATE workout_weeks SET starts_on = ?1 WHERE closed_at IS NULL",
            params![previous],
        )
        .unwrap();
        let board = load(&conn).unwrap();
        assert_eq!(board.past_weeks.len(), 2);
        assert_eq!(board.past_weeks[0].starts_on, date_string(current_monday()));
        assert!(board.past_weeks[0].exercises.iter().any(|exercise| exercise.done));
        assert_eq!(board.past_weeks[1].starts_on, previous);
        assert!(board.past_weeks[1].exercises.iter().all(|exercise| !exercise.done));
        assert!(board.exercises.iter().all(|exercise| !exercise.done));
    }

    #[test]
    fn turns_an_existing_exercise_into_a_template() {
        let conn = open_memory();
        conn.execute(
            "INSERT INTO muscle_targets (muscle, weekly_sets, position) VALUES ('chest', 8, 20)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exercises
                (id, name, muscle, sets, weight, start_weight, day, done, position, created_at, updated_at)
             VALUES ('old', 'Жим лёжа', 'chest', 4, 60, 50, 0, 1, 0, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
            [],
        )
        .unwrap();
        ensure(&conn).unwrap();

        let board = load(&conn).unwrap();
        let chest = board.muscles.iter().find(|muscle| muscle.muscle == "Грудь").unwrap();
        assert_eq!(chest.weekly_sets, 8);
        assert_eq!(chest.done_sets, 4);
        assert_eq!(chest.total_sets, 4);
        assert!(board.muscles.iter().all(|muscle| muscle.muscle != "chest"));
        assert_eq!(board.exercises[0].name, "Жим лёжа");
        assert_eq!(board.exercises[0].muscle, "Грудь");
        let template = board.templates.iter().find(|template| template.name == "Жим лёжа").unwrap();
        assert_eq!(template.muscle, "Грудь");
        assert_eq!(template.start_weight, 50.0);
        assert_eq!(template.weight, 60.0);
    }
}

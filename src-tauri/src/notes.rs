use std::collections::HashSet;

use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use crate::model::{Note, NoteBlock, NoteBlockKind, NoteSummary};

pub fn ensure(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS notes (
            id TEXT PRIMARY KEY,
            project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            title TEXT NOT NULL,
            body TEXT NOT NULL,
            position INTEGER NOT NULL,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS notes_project_idx ON notes(project_id);
        ",
    )
    .map_err(|error| format!("Не удалось создать заметки: {error}"))
}

pub fn summaries(conn: &Connection, project_id: &str) -> Result<Vec<NoteSummary>, String> {
    let mut statement = conn
        .prepare(
            "SELECT id, title, updated_at FROM notes
             WHERE project_id = ?1 ORDER BY position ASC, created_at ASC",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params![project_id], |row| {
            Ok(NoteSummary {
                id: row.get(0)?,
                title: row.get(1)?,
                updated_at: row.get(2)?,
            })
        })
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())
}

pub fn ids_for_project(conn: &Connection, project_id: &str) -> Result<Vec<String>, String> {
    let mut statement = conn
        .prepare("SELECT id FROM notes WHERE project_id = ?1")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params![project_id], |row| row.get(0))
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())
}

pub fn create(conn: &Connection, project_id: &str) -> Result<String, String> {
    let exists: i64 = conn
        .query_row("SELECT COUNT(*) FROM projects WHERE id = ?1", params![project_id], |row| row.get(0))
        .map_err(|error| error.to_string())?;
    if exists == 0 {
        return Err("Проект не найден".into());
    }
    let id = Uuid::new_v4().to_string();
    let position: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(position), -1) + 1 FROM notes WHERE project_id = ?1",
            params![project_id],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    let blocks = vec![NoteBlock {
        id: Uuid::new_v4().to_string(),
        kind: NoteBlockKind::Text,
        text: String::new(),
        language: None,
    }];
    let body = serde_json::to_string(&blocks).map_err(|error| error.to_string())?;
    let timestamp = crate::db::now();
    conn.execute(
        "INSERT INTO notes (id, project_id, title, body, position, created_at, updated_at)
         VALUES (?1, ?2, 'Заметка', ?3, ?4, ?5, ?5)",
        params![id, project_id, body, position, timestamp],
    )
    .map_err(|error| error.to_string())?;
    Ok(id)
}

pub fn get(conn: &Connection, id: &str) -> Result<Note, String> {
    let row = conn
        .query_row(
            "SELECT notes.id, notes.project_id, projects.name, notes.title, notes.body, notes.updated_at
             FROM notes JOIN projects ON projects.id = notes.project_id
             WHERE notes.id = ?1",
            params![id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                ))
            },
        )
        .optional()
        .map_err(|error| error.to_string())?;
    let Some((id, project_id, project_name, title, body, updated_at)) = row else {
        return Err("Заметка не найдена".into());
    };
    let blocks = serde_json::from_str(&body).map_err(|_| "Не удалось прочитать заметку".to_string())?;
    Ok(Note {
        id,
        project_id,
        project_name,
        title,
        blocks,
        updated_at,
    })
}

pub fn update(conn: &Connection, id: &str, title: &str, blocks: &[NoteBlock]) -> Result<(), String> {
    let title = normalize_title(title)?;
    let blocks = normalize_blocks(blocks)?;
    let body = serde_json::to_string(&blocks).map_err(|error| error.to_string())?;
    let updated = conn
        .execute(
            "UPDATE notes SET title = ?1, body = ?2, updated_at = ?3 WHERE id = ?4",
            params![title, body, crate::db::now(), id],
        )
        .map_err(|error| error.to_string())?;
    if updated == 0 {
        return Err("Заметка не найдена".into());
    }
    Ok(())
}

pub fn delete(conn: &Connection, id: &str) -> Result<(), String> {
    let deleted = conn
        .execute("DELETE FROM notes WHERE id = ?1", params![id])
        .map_err(|error| error.to_string())?;
    if deleted == 0 {
        return Err("Заметка не найдена".into());
    }
    Ok(())
}

fn normalize_title(input: &str) -> Result<String, String> {
    let title = input.trim();
    let title = if title.is_empty() { "Заметка" } else { title };
    if title.chars().count() > 120 {
        return Err("Название заметки слишком длинное".into());
    }
    Ok(title.to_string())
}

fn normalize_blocks(blocks: &[NoteBlock]) -> Result<Vec<NoteBlock>, String> {
    if blocks.len() > 100 {
        return Err("Слишком много блоков".into());
    }
    let mut seen = HashSet::new();
    let mut clean = Vec::with_capacity(blocks.len());
    for block in blocks {
        let id = block.id.trim();
        if id.is_empty() || id.chars().count() > 40 || !seen.insert(id.to_string()) {
            return Err("Некорректный блок заметки".into());
        }
        let text = block.text.replace("\r\n", "\n");
        if text.chars().count() > 50_000 {
            return Err("Блок слишком длинный".into());
        }
        let language = match block.kind {
            NoteBlockKind::Text => None,
            NoteBlockKind::Code => normalize_language(block.language.as_deref())?,
        };
        clean.push(NoteBlock {
            id: id.to_string(),
            kind: block.kind.clone(),
            text,
            language,
        });
    }
    Ok(clean)
}

fn normalize_language(input: Option<&str>) -> Result<Option<String>, String> {
    let Some(input) = input.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if input.chars().count() > 32 || input.chars().any(|ch| ch.is_control()) {
        return Err("Некорректный язык блока кода".into());
    }
    Ok(Some(input.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{self, open_memory};

    #[test]
    fn stores_text_and_code_and_removes_the_note_with_the_project() {
        let conn = open_memory();
        db::create_project(&conn, "glcore").unwrap();
        let project_id = db::load_state(&conn).unwrap().projects[0].id.clone();
        let id = create(&conn, &project_id).unwrap();
        let note = get(&conn, &id).unwrap();
        assert_eq!(note.title, "Заметка");
        assert_eq!(note.project_name, "glcore");
        assert_eq!(note.blocks.len(), 1);

        update(
            &conn,
            &id,
            "  ",
            &[NoteBlock {
                id: "a".into(),
                kind: NoteBlockKind::Text,
                text: "черновик".into(),
                language: None,
            }],
        )
        .unwrap();
        assert_eq!(get(&conn, &id).unwrap().title, "Заметка");

        update(
            &conn,
            &id,
            "Оплата",
            &[
                NoteBlock {
                    id: "a".into(),
                    kind: NoteBlockKind::Text,
                    text: "привет".into(),
                    language: Some("ignored".into()),
                },
                NoteBlock {
                    id: "b".into(),
                    kind: NoteBlockKind::Code,
                    text: "select 1".into(),
                    language: Some(" sql ".into()),
                },
            ],
        )
        .unwrap();
        let note = get(&conn, &id).unwrap();
        assert_eq!(note.title, "Оплата");
        assert_eq!(note.blocks[0].language, None);
        assert_eq!(note.blocks[1].language.as_deref(), Some("sql"));
        assert_eq!(db::load_state(&conn).unwrap().projects[0].notes[0].title, "Оплата");
        assert!(update(
            &conn,
            &id,
            "Оплата",
            &[
                NoteBlock {
                    id: "a".into(),
                    kind: NoteBlockKind::Text,
                    text: String::new(),
                    language: None,
                },
                NoteBlock {
                    id: "a".into(),
                    kind: NoteBlockKind::Code,
                    text: String::new(),
                    language: None,
                },
            ],
        )
        .is_err());

        db::delete_project(&conn, &project_id).unwrap();
        assert!(get(&conn, &id).is_err());
        assert!(db::load_state(&conn).unwrap().projects.is_empty());
    }
}

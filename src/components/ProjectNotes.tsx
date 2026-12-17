import type { NoteSummary } from "../types";

interface Props {
  notes: NoteSummary[];
  onCreate: () => void;
  onOpen: (id: string) => void;
}

export function ProjectNotes({ notes, onCreate, onOpen }: Props) {
  const items = notes ?? [];
  return (
    <details className="notes-fold">
      <summary>Заметки{items.length > 0 ? ` · ${items.length}` : ""}</summary>
      {items.length === 0 ? <p className="note-empty">Текстовые заметки и блоки кода открываются отдельным окном.</p> : null}
      <ul>
        {items.map((note) => (
          <li key={note.id}>
            <button type="button" className="text-link" onClick={() => onOpen(note.id)}>
              {note.title}
            </button>
          </li>
        ))}
      </ul>
      <button type="button" className="quiet" onClick={onCreate}>
        + Заметка
      </button>
    </details>
  );
}

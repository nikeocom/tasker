import { useEffect, useRef, useState } from "react";
import { deleteNote, getNote, updateNote } from "../api";
import { errorText, type NoteBlock } from "../types";

interface Props {
  id: string;
}

function blockId(): string {
  if (typeof crypto !== "undefined" && "randomUUID" in crypto) return crypto.randomUUID();
  return `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`;
}

export function NoteEditor({ id }: Props) {
  const [projectName, setProjectName] = useState("");
  const [title, setTitle] = useState("");
  const [blocks, setBlocks] = useState<NoteBlock[]>([]);
  const [ready, setReady] = useState(false);
  const [status, setStatus] = useState("");
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const saved = useRef("");
  const failed = useRef("");
  const saving = useRef(false);
  const latest = useRef({ title: "", blocks: [] as NoteBlock[], snapshot: "" });
  const snapshot = JSON.stringify({ title, blocks });
  latest.current = { title, blocks, snapshot };

  useEffect(() => {
    let alive = true;
    void getNote(id)
      .then((note) => {
        if (!alive) return;
        const nextTitle = note.title;
        const nextBlocks = note.blocks ?? [];
        saved.current = JSON.stringify({ title: nextTitle, blocks: nextBlocks });
        setProjectName(note.projectName);
        setTitle(nextTitle);
        setBlocks(nextBlocks);
        setReady(true);
      })
      .catch((reason: unknown) => {
        if (alive) setLoadError(errorText(reason));
      });
    return () => {
      alive = false;
    };
  }, [id]);

  useEffect(() => {
    if (!ready || snapshot === saved.current) return;
    const handle = window.setTimeout(() => {
      void flush();
    }, 400);
    return () => window.clearTimeout(handle);
  }, [ready, snapshot]);

  async function flush() {
    if (saving.current) return;
    saving.current = true;
    setStatus("Сохранение…");
    try {
      while (latest.current.snapshot !== saved.current) {
        const current = latest.current;
        await updateNote(id, current.title, current.blocks);
        if (latest.current.snapshot === current.snapshot) {
          saved.current = current.snapshot;
          failed.current = "";
        }
      }
      setStatus("Сохранено");
    } catch (reason) {
      failed.current = latest.current.snapshot;
      setStatus(errorText(reason));
    } finally {
      saving.current = false;
      if (latest.current.snapshot !== saved.current && latest.current.snapshot !== failed.current) void flush();
    }
  }

  function updateBlock(blockId: string, patch: Partial<NoteBlock>) {
    setBlocks((current) => current.map((block) => (block.id === blockId ? { ...block, ...patch } : block)));
  }

  function addBlock(kind: NoteBlock["kind"]) {
    setBlocks((current) => [...current, { id: blockId(), kind, text: "", language: kind === "code" ? "" : null }]);
  }

  async function remove() {
    try {
      await deleteNote(id);
    } catch {
      // Closing the window drops the response. The note is already gone.
    }
  }

  if (loadError) {
    return <p className="banner">{loadError}</p>;
  }

  return (
    <div className="note-app">
      <div className="note-head">
        <div style={{ flex: 1, minWidth: 0 }}>
          <input
            className="note-title"
            value={title}
            onChange={(event) => setTitle(event.target.value)}
            aria-label="Название заметки"
            maxLength={120}
            placeholder="Заметка"
          />
          {projectName ? <p className="note-project">{projectName}</p> : null}
        </div>
        {confirmDelete ? (
          <span className="confirm-delete">
            <span>Удалить заметку?</span>
            <button type="button" className="quiet danger" onClick={() => void remove()}>
              Удалить
            </button>
            <button type="button" className="quiet" onClick={() => setConfirmDelete(false)}>
              Отмена
            </button>
          </span>
        ) : (
          <button type="button" className="quiet danger" onClick={() => setConfirmDelete(true)}>
            Удалить
          </button>
        )}
      </div>
      <p className="note-status">{status}</p>
      <div className="note-blocks">
        {blocks.length === 0 ? <p className="note-empty">Добавьте текст или блок кода.</p> : null}
        {blocks.map((block) => (
          <div key={block.id} className={block.kind === "code" ? "note-block code" : "note-block"}>
            <div className="note-block-bar">
              {block.kind === "code" ? (
                <input
                  className="note-lang"
                  value={block.language ?? ""}
                  onChange={(event) => updateBlock(block.id, { language: event.target.value })}
                  placeholder="язык"
                  aria-label="Язык блока кода"
                  maxLength={32}
                  spellCheck={false}
                />
              ) : (
                <span>Текст</span>
              )}
              <button type="button" className="quiet tiny" aria-label="Удалить блок" onClick={() => setBlocks((current) => current.filter((item) => item.id !== block.id))}>
                ×
              </button>
            </div>
            <textarea
              value={block.text}
              onChange={(event) => updateBlock(block.id, { text: event.target.value })}
              placeholder={block.kind === "code" ? "Код" : "Текст"}
              spellCheck={block.kind !== "code"}
              aria-label={block.kind === "code" ? "Блок кода" : "Текстовый блок"}
            />
          </div>
        ))}
      </div>
      <div className="note-tools">
        <button type="button" onClick={() => addBlock("text")}>
          Текст
        </button>
        <button type="button" onClick={() => addBlock("code")}>
          Код
        </button>
      </div>
    </div>
  );
}

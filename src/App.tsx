import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { createColumn, createProject, createTask, deleteColumn, deleteProject, deleteTask, getState, openUrl, setProjectRepo, setTaskColumn, setTaskLinks, setView } from "./api";
import { CompactView } from "./components/CompactView";
import { FullView } from "./components/FullView";
import { ProjectComposer } from "./components/ProjectComposer";
import { errorText, type AppState } from "./types";

export function App() {
  const [state, setState] = useState<AppState | null>(null);
  const [error, setError] = useState<string | null>(null);
  const revision = useRef(0);

  const accept = useCallback((next: AppState) => {
    if (next.revision < revision.current) return;
    revision.current = next.revision;
    setState(next);
  }, []);

  useEffect(() => {
    let alive = true;
    let unlisten: (() => void) | undefined;
    void listen<AppState>("state-changed", (event) => {
      if (alive) accept(event.payload);
    }).then((stop) => {
      if (!alive) stop();
      else unlisten = stop;
    });
    void getState()
      .then((next) => {
        if (alive) accept(next);
      })
      .catch((reason: unknown) => {
        if (alive) setError(errorText(reason));
      });
    return () => {
      alive = false;
      unlisten?.();
    };
  }, [accept]);

  async function run(action: () => Promise<AppState>) {
    try {
      accept(await action());
      setError(null);
    } catch (reason) {
      setError(errorText(reason));
    }
  }

  async function saveLinks(id: string, taskUrl: string, mrUrl: string) {
    try {
      accept(await setTaskLinks(id, taskUrl, mrUrl));
      setError(null);
    } catch (reason) {
      setError(errorText(reason));
      throw reason;
    }
  }

  async function addColumn(projectId: string, name: string) {
    try {
      accept(await createColumn(projectId, name));
      setError(null);
    } catch (reason) {
      setError(errorText(reason));
      throw reason;
    }
  }

  async function openExternal(url: string) {
    try {
      await openUrl(url);
      setError(null);
    } catch (reason) {
      setError(errorText(reason));
    }
  }

  const view = state?.view ?? "compact";

  return (
    <div className={view === "full" ? "app full-mode" : "app"}>
      <header className="top">
        <div>
          <h1>Tasker</h1>
          <p>На ревью: {state?.reviewCount ?? "—"}</p>
        </div>
        <div className="switch" role="group" aria-label="Вид">
          <button type="button" aria-pressed={view === "compact"} onClick={() => void run(() => setView("compact"))}>
            Сокращённо
          </button>
          <button type="button" aria-pressed={view === "full"} onClick={() => void run(() => setView("full"))}>
            Полностью
          </button>
        </div>
      </header>

      {error ? <p className="banner">{error}</p> : null}

      <ProjectComposer onCreate={(name) => run(() => createProject(name))} />

      <main>
        {state == null ? (
          <p className="empty">Загрузка…</p>
        ) : view === "compact" ? (
          <CompactView projects={state.projects} onOpenUrl={(url) => openExternal(url)} />
        ) : (
          <FullView
            projects={state.projects}
            onCreateTask={(projectId, number, title) => run(() => createTask(projectId, number, title))}
            onCreateColumn={(projectId, name) => addColumn(projectId, name)}
            onDeleteColumn={(id) => run(() => deleteColumn(id))}
            onMoveTask={(id, columnId) => run(() => setTaskColumn(id, columnId))}
            onSaveLinks={(id, taskUrl, mrUrl) => saveLinks(id, taskUrl, mrUrl)}
            onOpenUrl={(url) => openExternal(url)}
            onDeleteTask={(id) => run(() => deleteTask(id))}
            onDeleteProject={(id) => run(() => deleteProject(id))}
            onSaveRepo={(id, repoPath, watchBranch) => run(() => setProjectRepo(id, repoPath, watchBranch))}
          />
        )}
      </main>
    </div>
  );
}

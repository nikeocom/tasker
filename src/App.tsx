import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  createColumn,
  createMuscle,
  createNote,
  createProject,
  createTask,
  createTemplate,
  deleteColumn,
  deleteExercise,
  deleteMuscle,
  deleteProject,
  deleteTask,
  deleteTemplate,
  getState,
  openNote,
  openUrl,
  moveExercise,
  resetWorkoutWeek,
  scheduleTemplate,
  setDayHabit,
  setExerciseDone,
  setMuscleTarget,
  setProjectRepo,
  setSection,
  setTaskColumn,
  setTaskLinks,
  setView,
  updateTemplate,
} from "./api";
import { CompactView } from "./components/CompactView";
import { FullView } from "./components/FullView";
import { NoteEditor } from "./components/NoteEditor";
import { ProjectComposer } from "./components/ProjectComposer";
import { WorkoutView } from "./components/WorkoutView";
import { errorText, type AppState } from "./types";

function openedNoteId(): string | null {
  try {
    const label = getCurrentWindow().label;
    return label.startsWith("note-") ? label.slice("note-".length) : null;
  } catch {
    return null;
  }
}

export function App() {
  const noteId = openedNoteId();
  if (noteId) return <NoteEditor id={noteId} />;
  return <MainApp />;
}

function MainApp() {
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

  async function saveLinks(id: string, taskUrl: string, mrUrls: string[]) {
    try {
      accept(await setTaskLinks(id, taskUrl, mrUrls));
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

  async function addMuscle(name: string) {
    try {
      accept(await createMuscle(name));
      setError(null);
    } catch (reason) {
      setError(errorText(reason));
      throw reason;
    }
  }

  async function addTemplate(name: string, muscle: string, sets: number, weight: string) {
    try {
      accept(await createTemplate(name, muscle, sets, weight));
      setError(null);
    } catch (reason) {
      setError(errorText(reason));
      throw reason;
    }
  }

  async function addNote(projectId: string) {
    await run(() => createNote(projectId));
  }

  async function showNote(id: string) {
    try {
      await openNote(id);
      setError(null);
    } catch (reason) {
      setError(errorText(reason));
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
  const section = state?.section ?? "tasks";

  return (
    <div className={section === "workouts" || view === "full" ? "app full-mode" : "app"}>
      <header className="top">
        <div>
          <h1>Tasker</h1>
          {section === "tasks" ? <p>На ревью: {state?.reviewCount ?? "—"}</p> : null}
        </div>
        <div className="switches">
          <div className="switch" role="group" aria-label="Раздел">
            <button type="button" aria-pressed={section === "tasks"} onClick={() => void run(() => setSection("tasks"))}>
              Задачи
            </button>
            <button type="button" aria-pressed={section === "workouts"} onClick={() => void run(() => setSection("workouts"))}>
              Тренировки
            </button>
          </div>
          {section === "tasks" ? (
            <div className="switch" role="group" aria-label="Вид">
              <button type="button" aria-pressed={view === "compact"} onClick={() => void run(() => setView("compact"))}>
                Сокращённо
              </button>
              <button type="button" aria-pressed={view === "full"} onClick={() => void run(() => setView("full"))}>
                Полностью
              </button>
            </div>
          ) : null}
        </div>
      </header>

      {error ? <p className="banner">{error}</p> : null}

      {section === "tasks" ? <ProjectComposer onCreate={(name) => run(() => createProject(name))} /> : null}

      <main>
        {state == null ? (
          <p className="empty">Загрузка…</p>
        ) : section === "workouts" ? (
          <WorkoutView
            workout={state.workout}
            onTarget={(muscle, weeklySets) => run(() => setMuscleTarget(muscle, weeklySets))}
            onCreateMuscle={addMuscle}
            onDeleteMuscle={(name) => run(() => deleteMuscle(name))}
            onCreateTemplate={addTemplate}
            onUpdateTemplate={(id, name, muscle, sets, weight) => run(() => updateTemplate(id, name, muscle, sets, weight))}
            onDeleteTemplate={(id) => run(() => deleteTemplate(id))}
            onSchedule={(id, day) => run(() => scheduleTemplate(id, day))}
            onMove={(id, day) => run(() => moveExercise(id, day))}
            onHabit={(day, kind, done) => run(() => setDayHabit(day, kind, done))}
            onDone={(id, done) => run(() => setExerciseDone(id, done))}
            onDelete={(id) => run(() => deleteExercise(id))}
            onResetWeek={() => run(resetWorkoutWeek)}
          />
        ) : view === "compact" ? (
          <CompactView projects={state.projects} onOpenUrl={(url) => openExternal(url)} onCreateNote={addNote} onOpenNote={showNote} />
        ) : (
          <FullView
            projects={state.projects}
            onCreateTask={(projectId, number, title) => run(() => createTask(projectId, number, title))}
            onCreateColumn={(projectId, name) => addColumn(projectId, name)}
            onDeleteColumn={(id) => run(() => deleteColumn(id))}
            onMoveTask={(id, columnId) => run(() => setTaskColumn(id, columnId))}
            onSaveLinks={(id, taskUrl, mrUrls) => saveLinks(id, taskUrl, mrUrls)}
            onOpenUrl={(url) => openExternal(url)}
            onDeleteTask={(id) => run(() => deleteTask(id))}
            onDeleteProject={(id) => run(() => deleteProject(id))}
            onSaveRepo={(id, repoPath, watchBranch) => run(() => setProjectRepo(id, repoPath, watchBranch))}
            onCreateNote={addNote}
            onOpenNote={showNote}
          />
        )}
      </main>
    </div>
  );
}

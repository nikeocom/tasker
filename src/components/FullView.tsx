import { FormEvent, useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { COLUMNS, errorText, type Project, type Task, type TaskStatus } from "../types";

interface Props {
  projects: Project[];
  onCreateTask: (projectId: string, number: string, title: string) => Promise<void>;
  onStatus: (taskId: string, status: TaskStatus) => Promise<void>;
  onSaveLinks: (taskId: string, taskUrl: string, mrUrl: string) => Promise<void>;
  onOpenUrl: (url: string) => Promise<void>;
  onDeleteTask: (taskId: string) => Promise<void>;
  onDeleteProject: (projectId: string) => Promise<void>;
  onSaveRepo: (projectId: string, repoPath: string, watchBranch: string) => Promise<void>;
}

export function FullView(props: Props) {
  if (props.projects.length === 0) {
    return <p className="empty">Полный вид покажет четыре колонки, как только появится первый проект.</p>;
  }

  return (
    <div className="full">
      {props.projects.map((project) => (
        <ProjectCard
          key={project.id}
          project={project}
          onCreateTask={props.onCreateTask}
          onStatus={props.onStatus}
          onSaveLinks={props.onSaveLinks}
          onOpenUrl={props.onOpenUrl}
          onDeleteTask={props.onDeleteTask}
          onDeleteProject={props.onDeleteProject}
          onSaveRepo={props.onSaveRepo}
        />
      ))}
    </div>
  );
}

function ProjectCard({
  project,
  onCreateTask,
  onStatus,
  onSaveLinks,
  onOpenUrl,
  onDeleteTask,
  onDeleteProject,
  onSaveRepo,
}: { project: Project } & Omit<Props, "projects">) {
  const [number, setNumber] = useState("");
  const [title, setTitle] = useState("");
  const [repoPath, setRepoPath] = useState(project.repoPath ?? "");
  const [branch, setBranch] = useState(project.watchBranch || "dev");
  useEffect(() => {
    setBranch(project.watchBranch || "dev");
  }, [project.watchBranch]);
  const [pending, setPending] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [localError, setLocalError] = useState<string | null>(null);
  const merged = project.tasks.filter((task) => task.status === "merged");

  async function addTask(event: FormEvent) {
    event.preventDefault();
    if (pending || number.trim() === "" || title.trim() === "") return;
    setPending(true);
    try {
      await onCreateTask(project.id, number, title);
      setNumber("");
      setTitle("");
    } finally {
      setPending(false);
    }
  }

  async function browse() {
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: "Папка репозитория",
        defaultPath: repoPath || undefined,
      });
      if (typeof selected === "string") {
        setRepoPath(selected);
        setLocalError(null);
      }
    } catch (error) {
      setLocalError(errorText(error));
    }
  }

  return (
    <section className="project">
      <header>
        <h2>
          <i className="swatch" style={{ background: project.color }} />
          {project.name}
        </h2>
        {confirmDelete ? (
          <span className="confirm-delete">
            <span>Удалить проект?</span>
            <button type="button" className="quiet danger" onClick={() => void onDeleteProject(project.id)}>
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
      </header>

      <form
        className="repo"
        onSubmit={(event) => {
          event.preventDefault();
          void onSaveRepo(project.id, repoPath, branch);
        }}
      >
        <input
          value={repoPath}
          onChange={(event) => setRepoPath(event.target.value)}
          placeholder="Путь к репозиторию"
          aria-label={`Репозиторий ${project.name}`}
          spellCheck={false}
        />
        <button type="button" className="quiet" onClick={() => void browse()}>
          Обзор
        </button>
        <input
          className="branch"
          value={branch}
          onChange={(event) => setBranch(event.target.value)}
          aria-label={`Ветка ${project.name}`}
          spellCheck={false}
        />
        <button type="submit">Следить</button>
      </form>
      {localError || project.gitError ? <p className="git-error">{localError || project.gitError}</p> : null}

      <form className="task-composer" onSubmit={addTask}>
        <input
          value={number}
          onChange={(event) => setNumber(event.target.value)}
          placeholder="Номер"
          aria-label={`Номер задачи в ${project.name}`}
          inputMode="numeric"
          className="number"
        />
        <input
          value={title}
          onChange={(event) => setTitle(event.target.value)}
          placeholder="Название задачи"
          aria-label={`Название задачи в ${project.name}`}
          maxLength={200}
        />
        <button type="submit" disabled={pending || number.trim() === "" || title.trim() === ""}>
          Добавить
        </button>
      </form>

      <div className="board">
        {COLUMNS.map((column) => {
          const tasks = project.tasks.filter((task) => task.status === column.id);
          return (
            <div key={column.id} className={column.id === "review" ? "column review" : "column"}>
              <div className="column-head">
                <span>{column.label}</span>
                <b>{tasks.length}</b>
              </div>
              {tasks.map((task) => (
                <TaskCard
                  key={task.id}
                  task={task}
                  onStatus={onStatus}
                  onSaveLinks={onSaveLinks}
                  onOpenUrl={onOpenUrl}
                  onDelete={onDeleteTask}
                />
              ))}
            </div>
          );
        })}
      </div>

      <details className="merged">
        <summary>Влитые · {merged.length}</summary>
        {merged.length === 0 ? <p>Сюда попадают задачи, чей номер уже есть в начале коммита на ветке.</p> : null}
        <ul>
          {merged.map((task) => (
            <li key={task.id}>
              <span className="task-number">{task.number}</span>
              <span className="task-title">{task.title}</span>
              <TaskLinks task={task} onSaveLinks={onSaveLinks} onOpenUrl={onOpenUrl} />
              {task.mergedSubject ? <span className="subject">{task.mergedSubject}</span> : null}
              <button type="button" className="quiet" onClick={() => void onStatus(task.id, "testing")}>
                Вернуть на тестирование
              </button>
            </li>
          ))}
        </ul>
      </details>
    </section>
  );
}

function TaskCard({
  task,
  onStatus,
  onSaveLinks,
  onOpenUrl,
  onDelete,
}: {
  task: Task;
  onStatus: (taskId: string, status: TaskStatus) => Promise<void>;
  onSaveLinks: (taskId: string, taskUrl: string, mrUrl: string) => Promise<void>;
  onOpenUrl: (url: string) => Promise<void>;
  onDelete: (taskId: string) => Promise<void>;
}) {
  return (
    <article className="task">
      <div className="task-line">
        <span className="task-number">{task.number}</span>
        <span className="task-title">{task.title}</span>
      </div>
      <TaskLinks task={task} onSaveLinks={onSaveLinks} onOpenUrl={onOpenUrl} />
      <div className="task-actions">
        <select
          aria-label={`Статус задачи ${task.number}`}
          value={task.status}
          onChange={(event) => void onStatus(task.id, event.target.value as TaskStatus)}
        >
          {COLUMNS.map((column) => (
            <option key={column.id} value={column.id}>
              {column.label}
            </option>
          ))}
        </select>
        <button type="button" className="quiet danger" onClick={() => void onDelete(task.id)}>
          Удалить
        </button>
      </div>
    </article>
  );
}

function TaskLinks({
  task,
  onSaveLinks,
  onOpenUrl,
}: {
  task: Task;
  onSaveLinks: (taskId: string, taskUrl: string, mrUrl: string) => Promise<void>;
  onOpenUrl: (url: string) => Promise<void>;
}) {
  const [editing, setEditing] = useState(false);
  const [taskUrl, setTaskUrl] = useState(task.taskUrl ?? "");
  const [mrUrl, setMrUrl] = useState(task.mrUrl ?? "");
  const [pending, setPending] = useState(false);

  useEffect(() => {
    setTaskUrl(task.taskUrl ?? "");
    setMrUrl(task.mrUrl ?? "");
  }, [task.taskUrl, task.mrUrl]);

  function cancel() {
    setTaskUrl(task.taskUrl ?? "");
    setMrUrl(task.mrUrl ?? "");
    setEditing(false);
  }

  async function save(event: FormEvent) {
    event.preventDefault();
    if (pending) return;
    setPending(true);
    try {
      await onSaveLinks(task.id, taskUrl, mrUrl);
      setEditing(false);
    } catch {
      // The banner already shows the reason, and the draft stays open.
    } finally {
      setPending(false);
    }
  }

  if (editing) {
    return (
      <form className="link-editor" onSubmit={(event) => void save(event)}>
        <input
          value={taskUrl}
          onChange={(event) => setTaskUrl(event.target.value)}
          placeholder="Ссылка на задачу"
          aria-label={`Ссылка на задачу ${task.number}`}
          spellCheck={false}
          autoFocus
        />
        <input
          value={mrUrl}
          onChange={(event) => setMrUrl(event.target.value)}
          placeholder="Ссылка на MR"
          aria-label={`Ссылка на MR ${task.number}`}
          spellCheck={false}
        />
        <span className="link-actions">
          <button type="submit" disabled={pending}>
            Сохранить
          </button>
          <button type="button" className="quiet" onClick={cancel}>
            Отмена
          </button>
        </span>
      </form>
    );
  }

  const hasLink = task.taskUrl != null || task.mrUrl != null;
  return (
    <div className="task-links">
      {task.taskUrl ? (
        <button type="button" className="text-link" onClick={() => void onOpenUrl(task.taskUrl!)}>
          Задача
        </button>
      ) : null}
      {task.mrUrl ? (
        <button type="button" className="text-link" onClick={() => void onOpenUrl(task.mrUrl!)}>
          MR
        </button>
      ) : null}
      <button type="button" className="quiet tiny" onClick={() => setEditing(true)}>
        {hasLink ? "Изменить" : "+ ссылки"}
      </button>
    </div>
  );
}

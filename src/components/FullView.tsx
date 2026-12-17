import { FormEvent, useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { useLinkMenu } from "./LinkMenu";
import { ProjectNotes } from "./ProjectNotes";
import { errorText, type Column, type Project, type Task } from "../types";

interface Props {
  projects: Project[];
  onCreateTask: (projectId: string, number: string, title: string) => Promise<void>;
  onCreateColumn: (projectId: string, name: string) => Promise<void>;
  onDeleteColumn: (columnId: string) => Promise<void>;
  onMoveTask: (taskId: string, columnId: string) => Promise<void>;
  onSaveLinks: (taskId: string, taskUrl: string, mrUrls: string[]) => Promise<void>;
  onOpenUrl: (url: string) => Promise<void>;
  onDeleteTask: (taskId: string) => Promise<void>;
  onDeleteProject: (projectId: string) => Promise<void>;
  onSaveRepo: (projectId: string, repoPath: string, watchBranch: string) => Promise<void>;
  onCreateNote: (projectId: string) => Promise<void>;
  onOpenNote: (id: string) => Promise<void>;
}

export function FullView(props: Props) {
  if (props.projects.length === 0) {
    return <p className="empty">Полный вид покажет колонки проекта, как только появится первый проект.</p>;
  }

  return (
    <div className="full">
      {props.projects.map((project) => (
        <ProjectCard
          key={project.id}
          project={project}
          onCreateTask={props.onCreateTask}
          onCreateColumn={props.onCreateColumn}
          onDeleteColumn={props.onDeleteColumn}
          onMoveTask={props.onMoveTask}
          onSaveLinks={props.onSaveLinks}
          onOpenUrl={props.onOpenUrl}
          onDeleteTask={props.onDeleteTask}
          onDeleteProject={props.onDeleteProject}
          onSaveRepo={props.onSaveRepo}
          onCreateNote={props.onCreateNote}
          onOpenNote={props.onOpenNote}
        />
      ))}
    </div>
  );
}

function ProjectCard({
  project,
  onCreateTask,
  onCreateColumn,
  onDeleteColumn,
  onMoveTask,
  onSaveLinks,
  onOpenUrl,
  onDeleteTask,
  onDeleteProject,
  onSaveRepo,
  onCreateNote,
  onOpenNote,
}: { project: Project } & Omit<Props, "projects">) {
  const [number, setNumber] = useState("");
  const [title, setTitle] = useState("");
  const [columnName, setColumnName] = useState("");
  const [columnPending, setColumnPending] = useState(false);
  const [confirmColumn, setConfirmColumn] = useState<string | null>(null);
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

  async function addColumn(event: FormEvent) {
    event.preventDefault();
    if (columnPending || columnName.trim() === "") return;
    setColumnPending(true);
    try {
      await onCreateColumn(project.id, columnName);
      setColumnName("");
      setConfirmColumn(null);
    } catch {
      // The banner already shows the reason, and the draft stays open.
    } finally {
      setColumnPending(false);
    }
  }

  const landing = project.columns.find((column) => column.isTesting) ?? project.columns[0];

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

      <ProjectNotes notes={project.notes ?? []} onCreate={() => void onCreateNote(project.id)} onOpen={(id) => void onOpenNote(id)} />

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

      <form className="column-composer" onSubmit={(event) => void addColumn(event)}>
        <input
          value={columnName}
          onChange={(event) => setColumnName(event.target.value)}
          placeholder="Новая колонка"
          aria-label={`Новая колонка в ${project.name}`}
          maxLength={40}
        />
        <button type="submit" disabled={columnPending || columnName.trim() === ""}>
          Колонка
        </button>
      </form>

      <div className="board">
        {project.columns.map((column) => {
          const tasks = project.tasks.filter((task) => task.columnId === column.id);
          const confirming = confirmColumn === column.id;
          const fallback = fallbackColumn(project.columns, column.id);
          return (
            <div key={column.id} className={column.isReview ? "column review" : "column"}>
              <div className="column-head">
                <span className="column-name">{column.name}</span>
                <b>{tasks.length}</b>
              </div>
              {project.columns.length > 1 ? (
                confirming ? (
                  <div className="column-confirm">
                    {tasks.length > 0 && fallback ? <span>Задачи перейдут в «{fallback.name}»</span> : null}
                    {column.isReview ? <span>Цифра в трее больше не учтёт эту колонку</span> : null}
                    <span className="confirm-delete">
                      <button type="button" className="quiet danger" onClick={() => void onDeleteColumn(column.id)}>
                        Удалить
                      </button>
                      <button type="button" className="quiet" onClick={() => setConfirmColumn(null)}>
                        Отмена
                      </button>
                    </span>
                  </div>
                ) : (
                  <button type="button" className="quiet danger tiny" onClick={() => setConfirmColumn(column.id)}>
                    Удалить колонку
                  </button>
                )
              ) : null}
              {tasks.map((task) => (
                <TaskCard
                  key={task.id}
                  task={task}
                  columns={project.columns}
                  onMove={onMoveTask}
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
              {landing ? (
                <button type="button" className="quiet" onClick={() => void onMoveTask(task.id, landing.id)}>
                  Вернуть в «{landing.name}»
                </button>
              ) : null}
            </li>
          ))}
        </ul>
      </details>
    </section>
  );
}

function fallbackColumn(columns: Column[], id: string): Column | undefined {
  const ordered = [...columns].sort((a, b) => a.position - b.position || a.id.localeCompare(b.id));
  const index = ordered.findIndex((column) => column.id === id);
  if (index < 0 || ordered.length < 2) return undefined;
  return ordered[index - 1] ?? ordered[index + 1];
}

function TaskCard({
  task,
  columns,
  onMove,
  onSaveLinks,
  onOpenUrl,
  onDelete,
}: {
  task: Task;
  columns: Column[];
  onMove: (taskId: string, columnId: string) => Promise<void>;
  onSaveLinks: (taskId: string, taskUrl: string, mrUrls: string[]) => Promise<void>;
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
          aria-label={`Колонка задачи ${task.number}`}
          value={task.columnId ?? ""}
          onChange={(event) => void onMove(task.id, event.target.value)}
        >
          {columns.map((column) => (
            <option key={column.id} value={column.id}>
              {column.name}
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
  onSaveLinks: (taskId: string, taskUrl: string, mrUrls: string[]) => Promise<void>;
  onOpenUrl: (url: string) => Promise<void>;
}) {
  const savedMrUrls = task.mrUrls ?? [];
  const { onLinkContextMenu, menu } = useLinkMenu();
  const [editing, setEditing] = useState(false);
  const [taskUrl, setTaskUrl] = useState(task.taskUrl ?? "");
  const [mrUrls, setMrUrls] = useState<string[]>(savedMrUrls.length > 0 ? savedMrUrls : [""]);
  const [pending, setPending] = useState(false);

  function beginEdit() {
    setTaskUrl(task.taskUrl ?? "");
    setMrUrls(savedMrUrls.length > 0 ? [...savedMrUrls] : [""]);
    setEditing(true);
  }

  function changeMr(index: number, value: string) {
    setMrUrls((current) => current.map((url, item) => (item === index ? value : url)));
  }

  function removeMr(index: number) {
    setMrUrls((current) => {
      const next = current.filter((_, item) => item !== index);
      return next.length === 0 ? [""] : next;
    });
  }

  async function save(event: FormEvent) {
    event.preventDefault();
    if (pending) return;
    setPending(true);
    try {
      await onSaveLinks(task.id, taskUrl, mrUrls);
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
        {mrUrls.map((url, index) => (
          <div className="mr-row" key={index}>
            <input
              value={url}
              onChange={(event) => changeMr(index, event.target.value)}
              placeholder="Ссылка на MR"
              aria-label={`Ссылка на MR ${index + 1} задачи ${task.number}`}
              spellCheck={false}
            />
            {mrUrls.length > 1 || url.trim() !== "" ? (
              <button type="button" className="quiet tiny" aria-label={`Убрать MR ${index + 1}`} onClick={() => removeMr(index)}>
                ×
              </button>
            ) : null}
          </div>
        ))}
        {mrUrls.length < 20 ? (
          <button type="button" className="quiet tiny" onClick={() => setMrUrls((current) => [...current, ""])}>
            + MR
          </button>
        ) : null}
        <span className="link-actions">
          <button type="submit" disabled={pending}>
            Сохранить
          </button>
          <button type="button" className="quiet" onClick={() => setEditing(false)}>
            Отмена
          </button>
        </span>
      </form>
    );
  }

  const hasLink = task.taskUrl != null || savedMrUrls.length > 0;
  return (
    <div className="task-links">
      {task.taskUrl ? (
        <button
          type="button"
          className="text-link"
          onClick={() => void onOpenUrl(task.taskUrl!)}
          onContextMenu={(event) => onLinkContextMenu(event, task.taskUrl!)}
        >
          Задача
        </button>
      ) : null}
      {savedMrUrls.map((url, index) => (
        <button
          key={url}
          type="button"
          className="text-link"
          onClick={() => void onOpenUrl(url)}
          onContextMenu={(event) => onLinkContextMenu(event, url)}
        >
          {savedMrUrls.length === 1 ? "MR" : `MR ${index + 1}`}
        </button>
      ))}
      <button type="button" className="quiet tiny" onClick={beginEdit}>
        {hasLink ? "Изменить" : "+ ссылки"}
      </button>
      {menu}
    </div>
  );
}

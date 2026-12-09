import { COLUMNS, type Project, type Task } from "../types";

interface Props {
  projects: Project[];
  onOpenUrl: (url: string) => Promise<void>;
}

export function CompactView({ projects, onOpenUrl }: Props) {
  if (projects.length === 0) {
    return <p className="empty">Пока нет проектов. Название сверху — и у проекта появится свой цвет.</p>;
  }

  return (
    <div className="compact">
      <div className="compact-head">
        <span>Проект</span>
        {COLUMNS.map((column) => (
          <span key={column.id} title={column.label}>
            {column.short}
          </span>
        ))}
      </div>
      <ul>
        {projects.map((project) => {
          const tasks = project.tasks.filter((task) => task.status !== "merged");
          return (
            <li key={project.id}>
              <div className="compact-row">
                <span className="project-name">
                  <i className="swatch" style={{ background: project.color }} />
                  <span>{project.name}</span>
                </span>
                {COLUMNS.map((column) => (
                  <span
                    key={column.id}
                    className={column.id === "review" ? "count review" : "count"}
                    title={column.label}
                  >
                    {project.counts[column.count]}
                  </span>
                ))}
              </div>
              {tasks.length > 0 ? (
                <div className="compact-chips">
                  {tasks.map((task) => (
                    <TaskChip key={task.id} task={task} onOpenUrl={onOpenUrl} />
                  ))}
                </div>
              ) : null}
            </li>
          );
        })}
      </ul>
    </div>
  );
}

function TaskChip({ task, onOpenUrl }: { task: Task; onOpenUrl: (url: string) => Promise<void> }) {
  const url = task.taskUrl ?? task.mrUrl;
  const className = task.status === "review" ? "compact-chip review" : "compact-chip";
  if (!url) {
    return (
      <span className={className} title={task.title}>
        {task.number}
      </span>
    );
  }
  const viaMr = task.taskUrl == null;
  return (
    <button
      type="button"
      className={className}
      title={viaMr ? `${task.title}. Открыть MR` : task.title}
      aria-label={viaMr ? `MR ${task.number}` : `Задача ${task.number}`}
      onClick={() => void onOpenUrl(url)}
    >
      {task.number}
    </button>
  );
}

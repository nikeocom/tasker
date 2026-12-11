import type { Column, Project, Task } from "../types";

const COLUMN_TONES = ["todo", "progress", "violet", "pink", "teal", "orange"] as const;

function columnTone(column: Column): string {
  if (column.isReview) return "review";
  if (column.isTesting) return "testing";
  return COLUMN_TONES[column.position % COLUMN_TONES.length];
}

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
      <ul>
        {projects.map((project) => {
          const columnsById = new Map(project.columns.map((column) => [column.id, column]));
          const tasks = project.tasks
            .filter((task) => task.status !== "merged" && task.columnId != null && columnsById.has(task.columnId))
            .sort((left, right) => {
              const leftColumn = columnsById.get(left.columnId!)!;
              const rightColumn = columnsById.get(right.columnId!)!;
              return leftColumn.position - rightColumn.position || left.number - right.number;
            });
          return (
            <li key={project.id}>
              <span className="project-name">
                <i className="swatch" style={{ background: project.color }} />
                <span>{project.name}</span>
              </span>
              <div className="compact-counts">
                {project.columns.map((column) => (
                  <span key={column.id} className={`compact-count tone-${columnTone(column)}`}>
                    <i className="tone-dot" />
                    <span>{column.name}</span>
                    <b>{column.count}</b>
                  </span>
                ))}
              </div>
              {tasks.length > 0 ? (
                <div className="compact-chips">
                  {tasks.map((task) => {
                    const column = columnsById.get(task.columnId!)!;
                    return (
                      <TaskChip
                        key={task.id}
                        task={task}
                        tone={columnTone(column)}
                        columnName={column.name}
                        onOpenUrl={onOpenUrl}
                      />
                    );
                  })}
                </div>
              ) : null}
            </li>
          );
        })}
      </ul>
    </div>
  );
}

function TaskChip({
  task,
  tone,
  columnName,
  onOpenUrl,
}: {
  task: Task;
  tone: string;
  columnName: string;
  onOpenUrl: (url: string) => Promise<void>;
}) {
  const url = task.taskUrl ?? task.mrUrl;
  const className = `compact-chip tone-${tone}`;
  const title = `${columnName}: ${task.title}`;
  if (!url) {
    return (
      <span className={className} title={title}>
        {task.number}
      </span>
    );
  }
  const viaMr = task.taskUrl == null;
  return (
    <button
      type="button"
      className={className}
      title={viaMr ? `${title}. Открыть MR` : title}
      aria-label={viaMr ? `MR ${task.number}` : `Задача ${task.number}`}
      onClick={() => void onOpenUrl(url)}
    >
      {task.number}
    </button>
  );
}

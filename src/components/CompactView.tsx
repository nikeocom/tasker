import type { MouseEvent } from "react";
import { ProjectNotes } from "./ProjectNotes";
import { useLinkMenu } from "./LinkMenu";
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
  onCreateNote: (projectId: string) => Promise<void>;
  onOpenNote: (id: string) => Promise<void>;
}

export function CompactView({ projects, onOpenUrl, onCreateNote, onOpenNote }: Props) {
  const { onLinkContextMenu, menu } = useLinkMenu();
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
                        onLinkContextMenu={onLinkContextMenu}
                      />
                    );
                  })}
                </div>
              ) : null}
              <ProjectNotes notes={project.notes ?? []} onCreate={() => void onCreateNote(project.id)} onOpen={(id) => void onOpenNote(id)} />
            </li>
          );
        })}
      </ul>
      {menu}
    </div>
  );
}

function TaskChip({
  task,
  tone,
  columnName,
  onOpenUrl,
  onLinkContextMenu,
}: {
  task: Task;
  tone: string;
  columnName: string;
  onOpenUrl: (url: string) => Promise<void>;
  onLinkContextMenu: (event: MouseEvent, url: string) => void;
}) {
  const url = task.taskUrl ?? task.mrUrls?.[0];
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
      onContextMenu={(event) => onLinkContextMenu(event, url)}
    >
      {task.number}
    </button>
  );
}

import { COLUMNS, type Project } from "../types";

interface Props {
  projects: Project[];
}

export function CompactView({ projects }: Props) {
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
        {projects.map((project) => (
          <li key={project.id}>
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
          </li>
        ))}
      </ul>
    </div>
  );
}

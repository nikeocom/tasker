export type TaskStatus = "todo" | "in_progress" | "review" | "testing" | "merged";

export type ViewMode = "compact" | "full";

export interface StatusCounts {
  todo: number;
  inProgress: number;
  review: number;
  testing: number;
  merged: number;
}

export interface Task {
  id: string;
  projectId: string;
  number: number;
  title: string;
  status: TaskStatus;
  taskUrl: string | null;
  mrUrl: string | null;
  mergedCommit: string | null;
  mergedSubject: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface Project {
  id: string;
  name: string;
  color: string;
  repoPath: string | null;
  watchBranch: string;
  gitError: string | null;
  createdAt: string;
  updatedAt: string;
  counts: StatusCounts;
  tasks: Task[];
}

export interface AppState {
  view: ViewMode;
  projects: Project[];
  reviewCount: number;
  revision: number;
}

export const COLUMNS: { id: Exclude<TaskStatus, "merged">; label: string; short: string; count: keyof StatusCounts }[] = [
  { id: "todo", label: "Надо сделать", short: "Сделать", count: "todo" },
  { id: "in_progress", label: "В работе", short: "В работе", count: "inProgress" },
  { id: "review", label: "На ревью", short: "Ревью", count: "review" },
  { id: "testing", label: "На тестировании", short: "Тест", count: "testing" },
];

export function errorText(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error && error.message) return error.message;
  return "Не получилось";
}

export type TaskStatus = "active" | "merged";

export type ViewMode = "compact" | "full";

export interface Column {
  id: string;
  name: string;
  position: number;
  isReview: boolean;
  isTesting: boolean;
  count: number;
}

export interface Task {
  id: string;
  projectId: string;
  number: number;
  title: string;
  status: TaskStatus;
  columnId: string | null;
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
  columns: Column[];
  tasks: Task[];
}

export interface AppState {
  view: ViewMode;
  projects: Project[];
  reviewCount: number;
  revision: number;
}

export function errorText(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error && error.message) return error.message;
  return "Не получилось";
}

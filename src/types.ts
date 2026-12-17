export type TaskStatus = "active" | "merged";

export type ViewMode = "compact" | "full";

export type Section = "tasks" | "workouts";

export const DAYS: { id: number; label: string }[] = [
  { id: 0, label: "Пн" },
  { id: 1, label: "Вт" },
  { id: 2, label: "Ср" },
  { id: 3, label: "Чт" },
  { id: 4, label: "Пт" },
  { id: 5, label: "Сб" },
  { id: 6, label: "Вс" },
];

export interface MuscleProgress {
  muscle: string;
  weeklySets: number;
  doneSets: number;
  totalSets: number;
}

export interface ExerciseTemplate {
  id: string;
  name: string;
  muscle: string;
  sets: number;
  weight: number;
  startWeight: number;
  position: number;
}

export interface Exercise {
  id: string;
  name: string;
  muscle: string;
  sets: number;
  weight: number;
  startWeight: number;
  day: number;
  done: boolean;
  position: number;
}

export interface DayHabit {
  day: number;
  walked: boolean;
  overate: boolean;
}

export interface PastWeek {
  id: string;
  startsOn: string;
  exercises: Exercise[];
  walkedDays: number;
  overateDays: number;
}

export interface WorkoutBoard {
  muscles: MuscleProgress[];
  templates: ExerciseTemplate[];
  exercises: Exercise[];
  pastWeeks: PastWeek[];
  habits: DayHabit[];
}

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
  mrUrls: string[];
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
  notes: NoteSummary[];
}

export interface NoteSummary {
  id: string;
  title: string;
  updatedAt: string;
}

export interface NoteBlock {
  id: string;
  kind: "text" | "code";
  text: string;
  language?: string | null;
}

export interface Note {
  id: string;
  projectId: string;
  projectName: string;
  title: string;
  blocks: NoteBlock[];
  updatedAt: string;
}

export interface AppState {
  view: ViewMode;
  section: Section;
  projects: Project[];
  reviewCount: number;
  workout: WorkoutBoard;
  revision: number;
}

export function errorText(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error && error.message) return error.message;
  return "Не получилось";
}

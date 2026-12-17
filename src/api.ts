import { invoke } from "@tauri-apps/api/core";
import type { AppState, Note, NoteBlock } from "./types";

export function getState(): Promise<AppState> {
  return invoke("get_state");
}

export function createProject(name: string): Promise<AppState> {
  return invoke("create_project", { name });
}

export function deleteProject(id: string): Promise<AppState> {
  return invoke("delete_project", { id });
}

export function setProjectRepo(id: string, repoPath: string, watchBranch: string): Promise<AppState> {
  return invoke("set_project_repo", { id, repoPath, watchBranch });
}

export function createTask(projectId: string, number: string, title: string): Promise<AppState> {
  return invoke("create_task", { projectId, number, title });
}

export function createColumn(projectId: string, name: string): Promise<AppState> {
  return invoke("create_column", { projectId, name });
}

export function deleteColumn(id: string): Promise<AppState> {
  return invoke("delete_column", { id });
}

export function setTaskColumn(id: string, columnId: string): Promise<AppState> {
  return invoke("set_task_column", { id, columnId });
}

export function setTaskLinks(id: string, taskUrl: string, mrUrls: string[]): Promise<AppState> {
  return invoke("set_task_links", { id, taskUrl, mrUrls });
}

export function openUrl(url: string): Promise<void> {
  return invoke("open_url", { url });
}

export function deleteTask(id: string): Promise<AppState> {
  return invoke("delete_task", { id });
}

export function setView(view: "compact" | "full"): Promise<AppState> {
  return invoke("set_view", { view });
}

export function setSection(section: "tasks" | "workouts"): Promise<AppState> {
  return invoke("set_section", { section });
}

export function setMuscleTarget(muscle: string, weeklySets: number): Promise<AppState> {
  return invoke("set_muscle_target", { muscle, weeklySets });
}

export function createMuscle(name: string): Promise<AppState> {
  return invoke("create_muscle", { name });
}

export function deleteMuscle(name: string): Promise<AppState> {
  return invoke("delete_muscle", { name });
}

export function createTemplate(name: string, muscle: string, sets: number, weight: string): Promise<AppState> {
  return invoke("create_template", { name, muscle, sets, weight });
}

export function updateTemplate(id: string, name: string, muscle: string, sets: number, weight: string): Promise<AppState> {
  return invoke("update_template", { id, name, muscle, sets, weight });
}

export function deleteTemplate(id: string): Promise<AppState> {
  return invoke("delete_template", { id });
}

export function moveExercise(id: string, day: number): Promise<AppState> {
  return invoke("move_exercise", { id, day });
}

export function scheduleTemplate(id: string, day: number): Promise<AppState> {
  return invoke("schedule_template", { id, day });
}

export function setDayHabit(day: number, kind: "walked" | "overate", done: boolean): Promise<AppState> {
  return invoke("set_day_habit", { day, kind, done });
}

export function setExerciseDone(id: string, done: boolean): Promise<AppState> {
  return invoke("set_exercise_done", { id, done });
}

export function deleteExercise(id: string): Promise<AppState> {
  return invoke("delete_exercise", { id });
}

export function resetWorkoutWeek(): Promise<AppState> {
  return invoke("reset_workout_week");
}

export function createNote(projectId: string): Promise<AppState> {
  return invoke("create_note", { projectId });
}

export function openNote(id: string): Promise<void> {
  return invoke("open_note", { id });
}

export function getNote(id: string): Promise<Note> {
  return invoke("get_note", { id });
}

export function updateNote(id: string, title: string, blocks: NoteBlock[]): Promise<AppState> {
  return invoke("update_note", { id, title, blocks });
}

export function deleteNote(id: string): Promise<AppState> {
  return invoke("delete_note", { id });
}

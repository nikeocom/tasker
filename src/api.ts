import { invoke } from "@tauri-apps/api/core";
import type { AppState } from "./types";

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

export function setTaskLinks(id: string, taskUrl: string, mrUrl: string): Promise<AppState> {
  return invoke("set_task_links", { id, taskUrl, mrUrl });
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

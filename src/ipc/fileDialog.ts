import { documentDir, join } from "@tauri-apps/api/path";
import { open, save } from "@tauri-apps/plugin-dialog";
import { isTauriRuntime } from "./client";

export interface FileDialogFilter {
  name: string;
  extensions: string[];
}

export interface FileDialogOptions {
  title?: string;
  defaultPath?: string;
  filters?: FileDialogFilter[];
}

export interface FileDialogProvider {
  open(options: FileDialogOptions): Promise<string | null>;
  save(options: FileDialogOptions): Promise<string | null>;
  resolveDefaultDocumentsFile?: (filename: string) => Promise<string>;
}

export const FALLBACK_DOCUMENTS_DIR = "C:\\Users\\Public\\Documents";

let activeProvider: FileDialogProvider | null = null;

/** Injeta um provedor customizado de diálogos (usado por testes Vitest). */
export function setFileDialogProvider(provider: FileDialogProvider | null): void {
  activeProvider = provider;
}

export function isNativeFileDialogAvailable(): boolean {
  return activeProvider !== null || isTauriRuntime();
}

export async function pickSaveFile(options: FileDialogOptions): Promise<string | null> {
  if (activeProvider) {
    return activeProvider.save(options);
  }
  if (!isTauriRuntime()) {
    return null;
  }
  const selected = await save({
    title: options.title,
    defaultPath: options.defaultPath,
    filters: options.filters,
  });
  return typeof selected === "string" && selected.trim() ? selected : null;
}

export async function pickOpenFile(options: FileDialogOptions): Promise<string | null> {
  if (activeProvider) {
    return activeProvider.open(options);
  }
  if (!isTauriRuntime()) {
    return null;
  }
  const selected = await open({
    title: options.title,
    defaultPath: options.defaultPath,
    filters: options.filters,
    multiple: false,
    directory: false,
  });
  if (typeof selected === "string" && selected.trim()) {
    return selected;
  }
  if (Array.isArray(selected) && typeof selected[0] === "string" && selected[0].trim()) {
    return selected[0];
  }
  return null;
}

export function fallbackDocumentsFilePath(filename: string): string {
  return `${FALLBACK_DOCUMENTS_DIR}\\${filename}`;
}

export async function resolveDefaultDocumentsFile(filename: string): Promise<string> {
  if (activeProvider?.resolveDefaultDocumentsFile) {
    return activeProvider.resolveDefaultDocumentsFile(filename);
  }
  if (!isTauriRuntime()) {
    return fallbackDocumentsFilePath(filename);
  }
  try {
    const dir = await documentDir();
    if (dir && dir.trim()) {
      return await join(dir, filename);
    }
  } catch {
    // Fallback seguro quando o diretório Documentos do SO não está acessível.
  }
  return fallbackDocumentsFilePath(filename);
}

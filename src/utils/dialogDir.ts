import { invoke } from '@tauri-apps/api/core'
import { join } from '@tauri-apps/api/path'

/**
 * Starting folder for the file dialogs: the download folder declared by the
 * system (e.g. ~/Téléchargements), else the home folder. Resolved by the
 * backend; null if neither exists, so the dialog keeps its own default.
 */
export async function defaultDialogDir(): Promise<string | null> {
  try {
    return await invoke<string | null>('default_dialog_dir')
  } catch {
    return null
  }
}

/** `<download folder>/<filename>` for a save dialog, or the bare filename. */
export async function defaultSavePath(filename: string): Promise<string> {
  const dir = await defaultDialogDir()
  return dir ? join(dir, filename) : filename
}

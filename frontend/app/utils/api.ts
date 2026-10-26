import { invoke, isTauri } from '@tauri-apps/api/core'
import type {
  AppError,
  Commit,
  Diff,
  Draft,
  GitRef,
  Preferences,
  Repository,
  Request,
  Status,
} from '../types/bindings'

export const desktop = () => isTauri()
export const defaults: Preferences = {
  density: 'comfortable',
  fontSize: 13,
  diffLayout: 'unified',
  gitPath: 'git',
  shell: '',
  editor: '',
  sidebarWidth: 224,
  detailHeight: 380,
  windowWidth: 1440,
  windowHeight: 940,
  windowMaximized: false,
  hiddenWarnings: [],
}
export interface Bootstrap {
  preferences: Preferences
  recent: string[]
  gitVersion: string | null
  gitWarning: string | null
  gitError: AppError | null
}
export interface Responses {
  bootstrap: Bootstrap
  open: Repository
  close: null
  trust: Repository
  status: Status
  history: Commit[]
  refs: { refs: GitRef[]; remotes: string[] }
  commitDetails: { message: string; files: string[] }
  tree: string[]
  source: { text: string; binary: boolean }
  diff: Diff
  stage: null
  stageHunk: null
  commit: null
  branch: null
  remote: null
  clone: Repository
  identity: null
  savePreferences: Preferences
  draft: Draft
  openExternal: null
}
export function rpc<T extends Request>(
  request: T,
  signal?: AbortSignal,
): Promise<Responses[T['op']]>
export async function rpc(
  request: Request,
  signal?: AbortSignal,
): Promise<Responses[keyof Responses]> {
  if (signal?.aborted)
    throw { code: 'cancelled', message: 'Inspection cancelled.' } satisfies AppError
  if (!desktop()) {
    if (request.op === 'bootstrap')
      return {
        preferences: { ...defaults },
        recent: [],
        gitVersion: null,
        gitWarning: null,
        gitError: null,
      }
    throw {
      code: 'desktop',
      message: 'Open the VijiGit desktop app to access local repositories.',
    } satisfies AppError
  }
  const id = crypto.randomUUID()
  const cancel = () => {
    void invoke('cancel', { id })
  }
  signal?.addEventListener('abort', cancel, { once: true })
  try {
    return await invoke('rpc', { request, id })
  } finally {
    signal?.removeEventListener('abort', cancel)
  }
}
export function appError(value: unknown): AppError {
  if (typeof value === 'object' && value && 'message' in value)
    return { code: 'code' in value ? String(value.code) : 'error', message: String(value.message) }
  return { code: 'error', message: String(value) }
}

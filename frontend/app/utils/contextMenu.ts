export interface ContextAction {
  label: string
  run: () => unknown
  disabled?: boolean
  separator?: boolean
}

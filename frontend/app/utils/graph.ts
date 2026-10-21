import type { Commit } from '../types/bindings'

export const graphColors = ['#68e0cb', '#c7b3ff', '#ffd089', '#8fc4ff', '#ff9eb9', '#a3ed96']
export interface GraphRow {
  lane: number
  width: number
  edges: { from: number; to: number; color: string }[]
  color: string
}
export function layoutGraph(commits: Commit[]): GraphRow[] {
  let lanes: string[] = []
  return commits.map((commit) => {
    let lane = lanes.indexOf(commit.oid)
    if (lane < 0) {
      lane = lanes.length
      lanes.push(commit.oid)
    }
    const before = [...lanes]
    const next = [...lanes]
    next.splice(lane, 1)
    for (const [i, parent] of commit.parents.entries()) {
      if (!next.includes(parent)) next.splice(Math.min(lane + i, next.length), 0, parent)
    }
    const color = graphColors[lane % graphColors.length]!
    const edges = before
      .flatMap((oid, from) => {
        if (oid === commit.oid)
          return commit.parents.map((parent) => ({ from, to: next.indexOf(parent), color }))
        return [{ from, to: next.indexOf(oid), color: graphColors[from % graphColors.length]! }]
      })
      .filter((e) => e.to >= 0)
    lanes = next
    return { lane, width: Math.max(before.length, next.length, 1), edges, color }
  })
}

export interface DiffLine {
  kind: 'add' | 'remove' | 'context' | 'meta'
  text: string
  old: number | null
  next: number | null
}
export function diffLines(text: string): DiffLine[] {
  let old = 0
  let next = 0
  return text.split('\n').map((text) => {
    const header = /^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/.exec(text)
    if (header) {
      old = Number(header[1])
      next = Number(header[2])
      return { kind: 'meta', text, old: null, next: null }
    }
    if (
      text.startsWith('+++') ||
      text.startsWith('---') ||
      !['+', '-', ' '].includes(text[0] ?? '')
    )
      return { kind: 'meta', text, old: null, next: null }
    if (text.startsWith('+')) return { kind: 'add', text: text.slice(1), old: null, next: next++ }
    if (text.startsWith('-')) return { kind: 'remove', text: text.slice(1), old: old++, next: null }
    return { kind: 'context', text: text.slice(1), old: old++, next: next++ }
  })
}

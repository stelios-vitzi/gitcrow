import { describe, it, expect } from 'vitest'
import { layoutGraph, diffLines } from '../app/utils/graph'
import type { Commit } from '../app/types/bindings'
const commit = (oid: string, parents: string[]): Commit => ({
  oid,
  parents,
  subject: '',
  author: '',
  email: '',
  date: '',
  refs: '',
})
describe('history topology', () => {
  it('keeps linear history in one lane', () => {
    const rows = layoutGraph([commit('a', ['b']), commit('b', ['c']), commit('c', [])])
    expect(rows.map((r) => r.lane)).toEqual([0, 0, 0])
    expect(rows[2]!.edges).toEqual([])
  })
  it('connects both merge parents and rejoins the common ancestor', () => {
    const rows = layoutGraph([
      commit('merge', ['a', 'b']),
      commit('a', ['root']),
      commit('b', ['root']),
      commit('root', []),
    ])
    expect(rows[0]!.edges.map((e) => e.to)).toEqual([0, 1])
    expect(rows[2]!.edges.some((e) => e.from === 1 && e.to === 0)).toBe(true)
    expect(rows[3]!.width).toBe(1)
  })
  it('bounds graph work to loaded rows on a large history', () => {
    const rows = layoutGraph(
      Array.from({ length: 50000 }, (_, i) =>
        commit(String(i), i === 49999 ? [] : [String(i + 1)]),
      ),
    )
    expect(rows).toHaveLength(50000)
    expect(rows.every((r) => r.width === 1)).toBe(true)
  })
})
describe('diff display', () => {
  it('tracks independent old/new line numbers and preserves whitespace', () => {
    const rows = diffLines('@@ -8,2 +8,3 @@\n unchanged\n-old\n+new\n+  indented')
    expect(rows[2]).toEqual({ kind: 'remove', text: 'old', old: 9, next: null })
    expect(rows[4]).toEqual({ kind: 'add', text: '  indented', old: null, next: 10 })
  })
  it('does not treat file headers as added source', () => {
    expect(diffLines('+++ b/file')[0]!.kind).toBe('meta')
  })
})

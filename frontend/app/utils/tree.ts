export interface TreeEntry {
  path: string
  key: string
  current?: boolean
}
export interface PathNode {
  name: string
  path: string
  children: PathNode[]
  entry?: TreeEntry
}
export function pathTree(entries: TreeEntry[]): PathNode[] {
  const root: PathNode[] = []
  for (const entry of entries) {
    let nodes = root
    let path = ''
    for (const name of entry.path.split('/')) {
      path = path ? `${path}/${name}` : name
      let node = nodes.find((n) => n.name === name)
      if (!node) {
        node = { name, path, children: [] }
        nodes.push(node)
      }
      if (path === entry.path) node.entry = entry
      nodes = node.children
    }
  }
  const sort = (nodes: PathNode[]): PathNode[] =>
    nodes
      .sort(
        (a, b) =>
          Number(!!b.children.length) - Number(!!a.children.length) || a.name.localeCompare(b.name),
      )
      .map((n) => ({ ...n, children: sort(n.children) }))
  return sort(root)
}

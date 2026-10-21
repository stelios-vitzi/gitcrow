const languages: Record<string, string> = {
  ts: 'typescript',
  tsx: 'tsx',
  mts: 'typescript',
  cts: 'typescript',
  js: 'javascript',
  jsx: 'jsx',
  mjs: 'javascript',
  cjs: 'javascript',
  rs: 'rust',
  vue: 'vue',
  json: 'json',
  css: 'css',
  html: 'html',
  md: 'markdown',
  sh: 'bash',
  py: 'python',
  toml: 'toml',
  java: 'java',
  kt: 'kotlin',
  kts: 'kotlin',
  gradle: 'groovy',
  cs: 'csharp',
  go: 'go',
  sql: 'sql',
  yml: 'yaml',
  yaml: 'yaml',
  xml: 'xml',
  c: 'c',
  h: 'c',
  cpp: 'cpp',
  hpp: 'cpp',
  ps1: 'powershell',
}
export function languageForPath(path: string): string {
  const name = path.split('/').pop()?.toLowerCase() ?? ''
  if (name === 'dockerfile') return 'dockerfile'
  return languages[name.split('.').pop() ?? ''] ?? 'text'
}

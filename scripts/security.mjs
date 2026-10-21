import { spawnSync } from 'node:child_process'
import { mkdirSync, writeFileSync } from 'node:fs'
mkdirSync('.cache/security', { recursive: true })
// npm invokes this script with its CLI path. Execute it directly, without a shell.
const npm = process.env.npm_execpath
  ? spawnSync(process.execPath, [process.env.npm_execpath, 'audit', '--json'], { encoding: 'utf8' })
  : spawnSync('npm', ['audit', '--json'], { encoding: 'utf8' })
writeFileSync('.cache/security/npm.json', npm.stdout || '{}')
let failed = npm.status !== 0
try {
  const audit = JSON.parse(npm.stdout)
  console.log('npm vulnerabilities:', audit.metadata?.vulnerabilities)
  for (const [name, finding] of Object.entries(audit.vulnerabilities ?? {}))
    console.log(`  ${name}: ${finding.severity}`)
} catch {
  console.error(npm.stderr || npm.error)
}
const rust = spawnSync('cargo', ['audit', '--deny', 'warnings', '--file', 'src-tauri/Cargo.lock'], {
  stdio: 'inherit',
})
failed ||= rust.status !== 0
const git = spawnSync('git', ['--version'], { encoding: 'utf8' })
const match = /git version (\d+)\.(\d+)\.(\d+)/.exec(git.stdout ?? '')
if (!match) {
  console.error('Git is unavailable or its version could not be verified.')
  failed = true
} else {
  const [, major, minor, patch] = match.map(Number)
  const floors = { 43: 7, 44: 4, 45: 4, 46: 4, 47: 3, 48: 2, 49: 1, 50: 1 }
  const patched = major > 2 || (major === 2 && (minor > 50 || patch >= (floors[minor] ?? Infinity)))
  console.log(git.stdout.trim())
  if (!patched) {
    console.error(
      'Git is below the July 2025 security patch floor. Upgrade Git; see docs/security.md.',
    )
    failed = true
  }
}
process.exitCode = failed ? 1 : 0

import { test, expect, type Page } from '@playwright/test'
async function mockDesktop(
  page: Page,
  trusted = true,
  conflict = false,
  fail = false,
  gitWarning = false,
) {
  await page.addInitScript(
    ({ trusted, conflict, fail, gitWarning }) => {
      const handlers = new Map<number, (payload: unknown) => void>()
      let callbackId = 0
      const events = new Map<string, number>()
      const requests: unknown[] = []
      const fixture = { holdStages: false, releaseStage: () => {}, diffText: '' }
      let staged = false
      let clean = false
      const repo = {
        id: 'fixture',
        name: 'sea-glass',
        path: '/fixtures/sea-glass',
        trusted,
        bare: false,
      }
      const commit = {
        oid: 'a'.repeat(40),
        parents: ['b'.repeat(40)],
        subject: 'Make the next change clearer',
        author: 'Fixture Author',
        email: 'fixture@example.test',
        date: '2026-10-21T10:00:00Z',
        refs: 'HEAD -> main',
      }
      const preferences = {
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
        ...JSON.parse(localStorage.getItem('fixture-preferences') ?? '{}'),
      }
      const text =
        'diff --git a/app.ts b/app.ts\n--- a/app.ts\n+++ b/app.ts\n@@ -1 +1 @@\n-before\n+after\n'
      const respond = (r: Record<string, unknown>) => {
        requests.push(r)
        switch (r.op) {
          case 'bootstrap':
            return {
              preferences,
              recent: ['/fixtures/sea-glass'],
              gitVersion: 'git version 2.53.0',
              gitWarning: gitWarning
                ? 'Your Git version is below the recommended patch version.'
                : null,
              gitError: null,
            }
          case 'open':
            return repo
          case 'draft':
            return r.draft ?? { subject: '', body: '' }
          case 'status':
            return {
              head: 'a'.repeat(40),
              branch: 'main',
              upstream: 'origin/main',
              ahead: 1,
              behind: 0,
              operation: conflict ? 'Merge in progress' : null,
              files: clean
                ? []
                : [
                    {
                      path: 'app.ts',
                      oldPath: null,
                      index: conflict ? 'U' : staged ? 'M' : '.',
                      worktree: conflict ? 'U' : staged ? '.' : 'M',
                      conflict,
                    },
                  ],
            }
          case 'history':
            return [commit]
          case 'refs':
            return {
              refs: [
                ...[
                  'feature/login',
                  'feature/ui/panel',
                  'bug/staging',
                  'hotfix/crash',
                  'release/1.0',
                  'origin/feature/login',
                ].map((name) => ({
                  name,
                  fullName: (name.startsWith('origin/') ? 'refs/remotes/' : 'refs/heads/') + name,
                  kind: name.startsWith('origin/') ? 'remote' : 'local',
                  current: false,
                  upstream: '',
                  oid: 'a'.repeat(40),
                })),
                {
                  name: 'main',
                  fullName: 'refs/heads/main',
                  kind: 'local',
                  current: true,
                  upstream: 'origin/main',
                  oid: 'a'.repeat(40),
                },
              ],
              remotes: ['origin'],
            }
          case 'commitDetails':
            return { message: commit.subject, files: ['app.ts'] }
          case 'tree':
            return ['app.ts', 'README.md', 'src/components/Panel.vue']
          case 'diff':
            return {
              text: fixture.diffText || text,
              fingerprint: fixture.diffText || 'fixture-fingerprint',
              partial: true,
              binary: false,
              hunks: [{ index: 0, header: '@@ -1 +1 @@', text: '@@ -1 +1 @@\n-before\n+after\n' }],
            }
          case 'source':
            return { text: 'const after = true\n', binary: false }
          case 'trust':
            repo.trusted = Boolean(r.trusted)
            return repo
          case 'savePreferences':
            Object.assign(preferences, r.preferences)
            localStorage.setItem('fixture-preferences', JSON.stringify(preferences))
            return preferences
          case 'stage':
          case 'stageHunk':
            staged = !Boolean(r.unstage ?? r.staged)
            return null
          case 'commit':
            clean = true
            return null
          default:
            return null
        }
      }
      Object.assign(window, {
        isTauri: true,
        __requests: requests,
        __fixture: fixture,
        __TAURI_INTERNALS__: {
          transformCallback: (callback: (payload: unknown) => void) => {
            const id = ++callbackId
            handlers.set(id, callback)
            return id
          },
          unregisterCallback: (id: number) => handlers.delete(id),
          invoke: async (cmd: string, args: Record<string, unknown> = {}) => {
            if (cmd === 'plugin:event|listen') {
              events.set(String(args.event), Number(args.handler))
              return 1
            }
            if (cmd === 'plugin:event|unlisten') return
            if (cmd === 'rpc') {
              const request = args.request as Record<string, unknown>
              if (request.op === 'stage' && fixture.holdStages)
                await new Promise<void>((resolve) => {
                  fixture.releaseStage = resolve
                })
              if (fail && ['stage', 'stageHunk'].includes(String(request.op)))
                throw {
                  code: 'locked',
                  message: 'Fixture index.lock is held by another Git process.',
                }
              return JSON.parse(JSON.stringify(respond(request)))
            }
            if (cmd === 'begin') {
              const result = fail ? null : respond(args.request as Record<string, unknown>)
              const id = 'operation-' + callbackId++
              setTimeout(() => {
                const handler = events.get('operation')
                if (handler)
                  handlers.get(handler)?.({
                    event: 'operation',
                    id: 1,
                    payload: {
                      id,
                      kind: 'complete',
                      result,
                      error: fail
                        ? {
                            code: 'locked',
                            message: 'Fixture index.lock is held by another Git process.',
                          }
                        : null,
                    },
                  })
              }, 20)
              return id
            }
          },
          metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
        },
        __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
      })
    },
    { trusted, conflict, fail, gitWarning },
  )
  await page.goto('/')
  await page.getByRole('button', { name: /sea-glass/ }).click()
  await expect(page.getByRole('button', { name: 'All commits', exact: true })).toBeVisible()
}
test('browser preview has an honest empty state and keyboard-accessible preferences', async ({
  page,
}) => {
  await page.goto('/')
  await expect(page.getByRole('heading', { name: /A little clarity/ })).toBeVisible()
  await expect(
    page.getByRole('main').getByRole('button', { name: 'Open repository', exact: true }),
  ).toBeDisabled()
  await page.getByRole('button', { name: 'Settings', exact: true }).click()
  await expect(page.getByRole('dialog')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('dialog')).not.toBeVisible()
})
test('history, exact source, diff layout and staging use typed IPC', async ({ page }) => {
  await mockDesktop(page)
  await page.getByRole('option').first().click()
  await expect(page.getByRole('heading', { name: 'Make the next change clearer' })).toBeVisible()
  await expect(page.getByText('after', { exact: true })).toBeVisible()
  await page.getByRole('button', { name: 'Source', exact: true }).click()
  await expect(page.locator('.source-view')).toContainText('const after = true')
  await page.getByRole('button', { name: /Local changes/ }).click()
  await page.getByRole('button', { name: 'Diff', exact: true }).click()
  await page.getByRole('button', { name: 'Stage hunk 1' }).click()
  await expect
    .poll(async () =>
      page.evaluate(() =>
        (
          window as unknown as { __requests: { op: string; fingerprint?: string }[] }
        ).__requests.filter((r) => r.op === 'stageHunk'),
      ),
    )
    .toEqual([
      expect.objectContaining({ fingerprint: 'fixture-fingerprint', path: 'app.ts', index: 0 }),
    ])
  await page.getByRole('button', { name: 'Side-by-side diff', exact: true }).click()
  await expect(page.locator('.split-diff')).toBeVisible()
  await page.screenshot({ path: 'test-results/workspace.png', fullPage: true })
})
test('untrusted repositories keep writes disabled until explicit trust', async ({ page }) => {
  await mockDesktop(page, false)
  await expect(page.getByRole('button', { name: 'Fetch', exact: true })).toBeDisabled()
  await page.getByRole('button', { name: 'Notifications', exact: true }).click()
  await page.getByRole('button', { name: 'Trust repository', exact: true }).click()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('button', { name: 'Fetch', exact: true })).toBeEnabled()
})
test('narrow desktop keeps the file viewer and commit form accessible', async ({ page }) => {
  await page.setViewportSize({ width: 800, height: 700 })
  await mockDesktop(page)
  await page.getByRole('button', { name: /Local changes/ }).click()
  await expect(page.getByLabel('Commit message', { exact: true })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Stage hunk 1' })).toBeVisible()
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true)
})

test('palettes switch immediately and persist across reloads', async ({ page }) => {
  await mockDesktop(page)
  await page.getByRole('option').first().click()
  for (const name of ['Graphite', 'Ink', 'Stone']) {
    await page.getByRole('button', { name: `${name} palette` }).click()
    await expect(page.locator('html')).toHaveAttribute('data-palette', name.toLowerCase())
    await expect(page.getByRole('button', { name: `${name} palette` })).toHaveAttribute(
      'aria-pressed',
      'true',
    )
    await page.screenshot({ path: `test-results/palette-${name.toLowerCase()}.png` })
  }
  await page.reload()
  await expect(page.getByRole('button', { name: 'Stone palette' })).toHaveAttribute(
    'aria-pressed',
    'true',
  )
})

test('commit context menu copies the clicked hash and supports keyboard dismissal', async ({
  page,
  context,
}) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write'])
  await mockDesktop(page)
  const row = page.getByRole('option').first()
  await row.click({ button: 'right' })
  const menu = page.getByRole('menu', { name: 'Commit', exact: true })
  await expect(menu).toBeVisible()
  await menu.getByRole('menuitem', { name: 'Copy commit hash', exact: true }).click()
  await expect(menu).not.toBeVisible()
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe('a'.repeat(40))
  await row.focus()
  await page.keyboard.press('Shift+F10')
  await expect(menu.getByRole('menuitem', { name: 'Inspect commit' })).toBeFocused()
  await page.keyboard.press('ArrowDown')
  await expect(menu.getByRole('menuitem', { name: 'Copy commit hash' })).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(menu).not.toBeVisible()
  await expect(row).toBeFocused()
})

test('branch context menu replaces immediate rename and keeps current branch deletion disabled', async ({
  page,
}) => {
  await mockDesktop(page)
  await page.locator('[data-branch="refs/heads/main"]').click({ button: 'right' })
  const menu = page.getByRole('menu', { name: 'main', exact: true })
  await expect(menu.getByRole('menuitem', { name: 'Delete merged branch…' })).toBeDisabled()
  await expect(page.getByRole('dialog')).not.toBeVisible()
  await menu.getByRole('menuitem', { name: 'Rename branch…' }).click()
  await expect(page.getByRole('dialog', { name: 'Branches' })).toBeVisible()
  await expect(page.getByRole('dialog').getByRole('combobox').first()).toHaveValue('rename')
})

test('file context menus stage and unstage the correct file', async ({ page }) => {
  await mockDesktop(page)
  await page.getByRole('button', { name: /Local changes/ }).click()
  await page.locator('.file-row[data-cached="false"]').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Stage file', exact: true }).click()
  const staged = page.locator('.file-row[data-cached="true"]')
  await expect(staged).toBeVisible()
  await staged.click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Unstage file', exact: true }).click()
  await expect(page.locator('.file-row[data-cached="false"]')).toBeVisible()
  const requests = await page.evaluate(() =>
    (window as unknown as { __requests: { op: string }[] }).__requests.filter(
      (r) => r.op === 'stage',
    ),
  )
  expect(requests).toEqual([
    expect.objectContaining({ paths: ['app.ts'], unstage: false }),
    expect.objectContaining({ paths: ['app.ts'], unstage: true }),
  ])
})

test('untrusted context menus expose inspection and disable writes', async ({ page }) => {
  await mockDesktop(page, false)
  await page.getByRole('button', { name: /Local changes/ }).click()
  await page.locator('.file-row').dispatchEvent('contextmenu', { clientX: 300, clientY: 220 })
  await expect(page.getByRole('menuitem', { name: 'Stage file', exact: true })).toBeDisabled()
  await expect(page.getByRole('menuitem', { name: 'View source', exact: true })).toBeEnabled()
})

test('workspace menu stays on screen and dismisses outside', async ({ page }) => {
  await mockDesktop(page)
  await page.mouse.click(1435, 935, { button: 'right' })
  const menu = page.getByRole('menu')
  await expect(menu).toBeVisible()
  await expect(menu.getByRole('menuitem', { name: 'Preferences…' })).toBeVisible()
  const bounds = await menu.boundingBox()
  expect(bounds!.x + bounds!.width).toBeLessThanOrEqual(1440)
  expect(bounds!.y + bounds!.height).toBeLessThanOrEqual(940)
  await page.screenshot({ path: 'test-results/context-workspace.png' })
  await page.mouse.click(700, 300)
  await expect(menu).not.toBeVisible()
})

test('text editing context menu pastes into the draft and works above modal dialogs', async ({
  page,
  context,
}) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write'])
  await mockDesktop(page)
  await page.getByRole('button', { name: /Local changes/ }).click()
  const input = page.getByLabel('Commit message', { exact: true })
  await input.fill('Fix layout')
  await input.evaluate((el: HTMLInputElement) => el.setSelectionRange(4, 10))
  await page.evaluate(() => navigator.clipboard.writeText('menus'))
  await input.dispatchEvent('contextmenu', { clientX: 350, clientY: 680 })
  await page.getByRole('menuitem', { name: 'Paste', exact: true }).click()
  await expect(input).toHaveValue('Fix menus')
  await page.getByRole('button', { name: 'Settings', exact: true }).click()
  await page.getByRole('heading', { name: 'Preferences', exact: true }).click({ button: 'right' })
  await expect(page.getByRole('menu', { name: 'Preferences', exact: true })).toBeVisible()
  await page.getByRole('menuitem', { name: 'Close dialog', exact: true }).click()
  await expect(page.getByRole('dialog')).not.toBeVisible()
})

test('small windows stack panes without clipping primary actions', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await mockDesktop(page)
  await page.getByRole('button', { name: /Local changes/ }).click()
  await expect(page.getByLabel('Commit message', { exact: true })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Stage hunk 1' })).toBeVisible()
  const bounds = await page.locator('.commit-button').boundingBox()
  expect(bounds!.x).toBeGreaterThanOrEqual(0)
  expect(bounds!.x + bounds!.width).toBeLessThanOrEqual(390)
  await page.screenshot({ path: 'test-results/layout-small.png', fullPage: true })
})

test('staged commits send subject/body and clear their draft only after success', async ({
  page,
}) => {
  await mockDesktop(page)
  await page.getByRole('button', { name: /Local changes/ }).click()
  await page.getByRole('button', { name: 'Stage all', exact: true }).click()
  await page.getByLabel('Commit message', { exact: true }).fill('Clarify the next change')
  await page
    .getByLabel('Commit description', { exact: true })
    .fill('Preserve the reason for this change.')
  await expect(page.getByRole('button', { name: /Commit to main/ })).toBeEnabled()
  await page.getByRole('button', { name: /Commit to main/ }).click()
  await expect(page.getByLabel('Commit message', { exact: true })).toHaveValue('')
  expect(
    await page.evaluate(() =>
      (window as unknown as { __requests: Record<string, unknown>[] }).__requests.find(
        (r) => r.op === 'commit',
      ),
    ),
  ).toMatchObject({
    subject: 'Clarify the next change',
    body: 'Preserve the reason for this change.',
  })
})
test('conflicts show recovery guidance and prevent an ordinary commit', async ({ page }) => {
  await mockDesktop(page, true, true)
  await page.getByRole('button', { name: 'Notifications', exact: true }).click()
  await expect(page.getByText(/Merge in progress\. Resolve conflicts/)).toBeVisible()
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: /Local changes/ }).click()
  await expect(page.getByRole('button', { name: /Commit to main/ })).toBeDisabled()
})
test('failed operations preserve the draft and show actionable errors', async ({ page }) => {
  await mockDesktop(page, true, false, true)
  await page.getByRole('button', { name: /Local changes/ }).click()
  await page.getByLabel('Commit message', { exact: true }).fill('Keep this draft')
  await page.getByRole('button', { name: 'Stage all', exact: true }).click()
  await expect(page.getByRole('alert')).toContainText('Fixture index.lock')
  await expect(page.getByLabel('Commit message', { exact: true })).toHaveValue('Keep this draft')
  await page.getByRole('button', { name: 'Dismiss error' }).click()
  await expect(page.getByRole('alert')).not.toBeVisible()
})

for (const action of ['all', 'individual', 'double-click']) {
  test('stage and unstage via ' + action, async ({ page }) => {
    await mockDesktop(page)
    await page.getByRole('button', { name: /Local changes/ }).click()
    const unstaged = page.locator('.file-row[data-cached="false"]')
    const staged = page.locator('.file-row[data-cached="true"]')
    if (action === 'all') await page.getByRole('button', { name: 'Stage all', exact: true }).click()
    else if (action === 'individual')
      await page.getByRole('button', { name: 'Stage app.ts', exact: true }).click()
    else await unstaged.getByRole('button').first().dblclick()
    await expect(staged).toHaveClass(/active/)
    await expect(unstaged).toHaveCount(0)
    await expect(page.getByRole('button', { name: 'Unstage hunk 1' })).toBeVisible()
    if (action === 'all')
      await page.getByRole('button', { name: 'Unstage all', exact: true }).click()
    else if (action === 'individual')
      await page.getByRole('button', { name: 'Unstage app.ts', exact: true }).click()
    else await staged.getByRole('button').first().dblclick()
    await expect(unstaged).toHaveClass(/active/)
    await expect(staged).toHaveCount(0)
    const requests = await page.evaluate(() =>
      (window as unknown as { __requests: { op: string }[] }).__requests.filter(
        (r) => r.op === 'stage',
      ),
    )
    expect(requests).toEqual([
      expect.objectContaining({ paths: ['app.ts'], unstage: false }),
      expect.objectContaining({ paths: ['app.ts'], unstage: true }),
    ])
  })
}

test('commit tabs show snapshot folders and syntax colors in source and both diff layouts', async ({
  page,
}) => {
  await mockDesktop(page)
  await page.getByRole('option').first().click()
  await expect(page.getByRole('tab', { name: 'Changes', exact: true })).toHaveAttribute(
    'aria-selected',
    'true',
  )
  await expect(page.locator('.diff-line.add code span[style]')).toBeVisible()
  await page.getByRole('button', { name: 'Side-by-side diff', exact: true }).click()
  await expect(page.locator('.split-diff .diff-line.add code span[style]')).toBeVisible()
  await page.getByRole('tab', { name: 'Snapshot', exact: true }).click()
  await expect(page.locator('.source-view .shiki')).toBeVisible()
  const file = page.locator('[data-file-path="src/components/Panel.vue"]')
  await expect(file).toBeVisible()
  await file.click()
  await expect(page.locator('.code-toolbar')).toContainText('src/components/Panel.vue')
  await expect(page.locator('.source-view .shiki')).toBeVisible()
  const requests = await page.evaluate(
    () => (window as unknown as { __requests: unknown[] }).__requests,
  )
  expect(requests).toContainEqual(
    expect.objectContaining({
      op: 'source',
      oid: 'a'.repeat(40),
      path: 'src/components/Panel.vue',
    }),
  )
  await page.screenshot({ path: 'test-results/commit-snapshot.png' })
  await page.getByRole('tab', { name: 'Changes', exact: true }).click()
  await expect(file).toHaveCount(0)
  await expect(page.locator('.diff-view')).toBeVisible()
  await page.screenshot({ path: 'test-results/commit-tabs.png' })
})

test('branch namespaces expand and collapse and preserve full branch actions', async ({ page }) => {
  await mockDesktop(page)
  const feature = page
    .locator('.sidebar-section')
    .filter({ has: page.locator('[data-branch="refs/heads/main"]') })
    .locator('details')
    .filter({ has: page.locator('[data-branch="refs/heads/feature/login"]') })
  await expect(feature.locator('summary').first()).toContainText('feature/')
  await feature.locator('summary').first().click()
  await expect(page.locator('[data-branch="refs/heads/feature/login"]')).not.toBeVisible()
  await feature.locator('summary').first().click()
  await page.locator('[data-branch="refs/heads/feature/login"]').click()
  await expect
    .poll(async () =>
      page.evaluate(() =>
        (window as unknown as { __requests: { op: string }[] }).__requests.filter(
          (r) => r.op === 'branch',
        ),
      ),
    )
    .toContainEqual(expect.objectContaining({ action: 'switch', name: 'feature/login' }))
  await expect(page.locator('[data-branch="refs/heads/bug/staging"]')).toBeVisible()
  await expect(page.locator('[data-branch="refs/heads/hotfix/crash"]')).toBeVisible()
  await expect(page.locator('[data-branch="refs/heads/release/1.0"]')).toBeVisible()
  await page.locator('[data-branch="refs/remotes/origin/feature/login"]').click()
  await expect(page.getByRole('dialog').getByRole('textbox').first()).toHaveValue('feature/login')
  await expect(page.getByRole('dialog').getByRole('combobox').last()).toHaveValue(
    'origin/feature/login',
  )
})

test('processing stays in the bottom strip without moving repository actions', async ({ page }) => {
  await mockDesktop(page)
  await page.getByRole('button', { name: /Local changes/ }).click()
  await page.evaluate(() => {
    ;(window as unknown as { __fixture: { holdStages: boolean } }).__fixture.holdStages = true
  })
  const toolbar = await page.getByRole('navigation', { name: 'Repository actions' }).boundingBox()
  await page.getByRole('button', { name: 'Stage all', exact: true }).click()
  await expect(page.locator('.statusbar [role="status"]')).toContainText('Stage files')
  await expect(
    page.locator('.statusbar').getByRole('button', { name: 'Cancel', exact: true }),
  ).toBeVisible()
  await expect(page.locator('.operation-banner')).toHaveCount(0)
  expect(await page.getByRole('navigation', { name: 'Repository actions' }).boundingBox()).toEqual(
    toolbar,
  )
  await page.evaluate(() => {
    ;(window as unknown as { __fixture: { releaseStage: () => void } }).__fixture.releaseStage()
  })
  await expect(page.locator('.file-row[data-cached="true"]')).toBeVisible()
  await expect(page.locator('.statusbar [role="status"]')).toContainText('Up to date')
})

test('background polls keep the code mounted and preserve scroll while detecting edits', async ({
  page,
}) => {
  await page.clock.install()
  await mockDesktop(page)
  await page.getByRole('button', { name: /Local changes/ }).click()
  await expect(page.locator('.diff-line.add code span')).toBeVisible()
  await page.evaluate(() => {
    Object.assign(window, { __originalDiff: document.querySelector('.diff-view') })
    const content = document.querySelector('.code-content')!
    content.scrollLeft = 40
  })
  const count = await page.evaluate(
    () =>
      (window as unknown as { __requests: { op: string }[] }).__requests.filter(
        (r) => r.op === 'diff',
      ).length,
  )
  await page.clock.runFor(4500)
  await expect
    .poll(() =>
      page.evaluate(
        () =>
          (window as unknown as { __requests: { op: string }[] }).__requests.filter(
            (r) => r.op === 'diff',
          ).length,
      ),
    )
    .toBeGreaterThan(count)
  expect(
    await page.evaluate(
      () =>
        (window as unknown as { __originalDiff: Element }).__originalDiff ===
        document.querySelector('.diff-view'),
    ),
  ).toBe(true)
  await expect(page.locator('.code-content .loading-line')).toHaveCount(0)
  await page.evaluate(() => {
    ;(window as unknown as { __fixture: { diffText: string } }).__fixture.diffText =
      'diff --git a/app.ts b/app.ts\n--- a/app.ts\n+++ b/app.ts\n@@ -1 +1 @@\n-before\n+updated outside the app\n'
  })
  await page.clock.runFor(4500)
  await expect(page.locator('.diff-view')).toContainText('updated outside the app')
  expect(
    await page.evaluate(
      () =>
        (window as unknown as { __originalDiff: Element }).__originalDiff ===
        document.querySelector('.diff-view'),
    ),
  ).toBe(true)
})

test('source and diff code use the smaller shared font size', async ({ page }) => {
  await mockDesktop(page)
  await page.getByRole('option').first().click()
  await expect(page.locator('.diff-line.add code')).toHaveCSS('font-size', '11px')
  await page.getByRole('button', { name: 'Source', exact: true }).click()
  await expect(page.locator('.source-view pre')).toHaveCSS('font-size', '11px')
})

test('commit menu creates a branch at the clicked commit', async ({ page }) => {
  await mockDesktop(page)
  await page.getByRole('option').first().click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Create branch here…', exact: true }).click()
  const dialog = page.getByRole('dialog', { name: 'Branches' })
  await expect(dialog.getByLabel('Start commit (blank uses HEAD)')).toHaveValue('a'.repeat(40))
  await dialog.getByLabel('New branch name', { exact: true }).fill('feature/from-history')
  await dialog.getByRole('button', { name: 'Apply', exact: true }).click()
  await expect
    .poll(() =>
      page.evaluate(() =>
        (window as unknown as { __requests: { op: string }[] }).__requests.filter(
          (r) => r.op === 'branch',
        ),
      ),
    )
    .toEqual([
      expect.objectContaining({
        action: 'create',
        name: 'feature/from-history',
        target: 'a'.repeat(40),
      }),
    ])
})

for (const action of ['double-click', 'context menu']) {
  test('check out commit via ' + action, async ({ page }) => {
    await mockDesktop(page)
    const row = page.getByRole('option').first()
    if (action === 'double-click') await row.dblclick()
    else {
      await row.click({ button: 'right' })
      await page
        .getByRole('menuitem', { name: 'Check out commit (detached HEAD)', exact: true })
        .click()
    }
    await expect
      .poll(() =>
        page.evaluate(() =>
          (window as unknown as { __requests: { op: string }[] }).__requests.filter(
            (r) => r.op === 'branch',
          ),
        ),
      )
      .toEqual([expect.objectContaining({ action: 'checkout', name: 'a'.repeat(40), target: '' })])
  })
}

test('commit writes remain disabled in inspection mode, including double-click', async ({
  page,
}) => {
  await mockDesktop(page, false)
  const row = page.getByRole('option').first()
  await row.click({ button: 'right' })
  await expect(
    page.getByRole('menuitem', { name: 'Create branch here…', exact: true }),
  ).toBeDisabled()
  await expect(
    page.getByRole('menuitem', { name: 'Check out commit (detached HEAD)', exact: true }),
  ).toBeDisabled()
  await page.keyboard.press('Escape')
  await row.dblclick()
  await expect(page.getByRole('heading', { name: 'Make the next change clearer' })).toBeVisible()
  expect(
    await page.evaluate(() =>
      (window as unknown as { __requests: { op: string }[] }).__requests.filter(
        (r) => r.op === 'branch',
      ),
    ),
  ).toEqual([])
})

test('warning choices persist across reloads and can be reset in preferences', async ({ page }) => {
  await mockDesktop(page, false, true, false, true)
  await page.getByRole('button', { name: 'Notifications', exact: true }).click()
  await expect(page.locator('.warning-choice')).toHaveCount(3)
  for (const banner of [
    page.locator('[data-notice="git-version"]'),
    page.locator('[data-notice="inspection-mode"]'),
    page.locator('[data-notice="operation:Merge in progress"]'),
  ]) {
    await banner.getByRole('checkbox', { name: "Don't show again" }).click()
  }
  await expect(page.locator('.warning-choice')).toHaveCount(0)
  await expect
    .poll(() =>
      page.evaluate(
        () => JSON.parse(localStorage.getItem('fixture-preferences') ?? '{}').hiddenWarnings,
      ),
    )
    .toHaveLength(3)
  await page.keyboard.press('Escape')
  await page.reload()
  await page.getByRole('button', { name: /sea-glass/ }).click()
  await expect(page.getByRole('button', { name: 'All commits', exact: true })).toBeVisible()
  await expect(page.locator('.warning-choice')).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Fetch', exact: true })).toBeDisabled()
  await page.getByRole('button', { name: 'Settings', exact: true }).click()
  await expect(page.getByRole('button', { name: 'Trust sea-glass', exact: true })).toBeVisible()
  await page
    .getByRole('button', { name: 'Show all warnings again (3 hidden)', exact: true })
    .click()
  await expect(
    page.getByRole('button', { name: 'Show all warnings again (0 hidden)', exact: true }),
  ).toBeDisabled()
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: 'Notifications', exact: true }).click()
  await expect(page.locator('.warning-choice')).toHaveCount(3)
})

test('specific action errors can be hidden persistently', async ({ page }) => {
  await mockDesktop(page, true, false, true)
  await page.getByRole('button', { name: /Local changes/ }).click()
  await page.getByRole('button', { name: 'Stage all', exact: true }).click()
  await expect(page.getByRole('alert')).toContainText('Fixture index.lock')
  await page.locator('.error-dialog').getByRole('checkbox', { name: "Don't show again" }).click()
  await expect(page.getByRole('alert')).toHaveCount(0)
  await expect
    .poll(() =>
      page.evaluate(
        () => JSON.parse(localStorage.getItem('fixture-preferences') ?? '{}').hiddenWarnings,
      ),
    )
    .toHaveLength(1)
  await page.reload()
  await page.getByRole('button', { name: /sea-glass/ }).click()
  await page.getByRole('button', { name: /Local changes/ }).click()
  await page.getByRole('button', { name: 'Stage all', exact: true }).click()
  await expect(page.locator('.statusbar [role="status"]')).toContainText('Up to date')
  await expect(page.getByRole('alert')).toHaveCount(0)
  await page.getByRole('button', { name: 'Settings', exact: true }).click()
  await page
    .getByRole('button', { name: 'Show all warnings again (1 hidden)', exact: true })
    .click()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('alert')).toContainText('Fixture index.lock')
})

test('failed attempts finish before showing a centered error popup and keep the toolbar fixed', async ({
  page,
}) => {
  await mockDesktop(page, true, false, true)
  await page.getByRole('button', { name: /Local changes/ }).click()
  const toolbar = await page.getByRole('navigation', { name: 'Repository actions' }).boundingBox()
  await page.evaluate(() => {
    ;(window as unknown as { __fixture: { holdStages: boolean } }).__fixture.holdStages = true
  })
  await page.getByRole('button', { name: 'Stage all', exact: true }).click()
  await expect(page.locator('.statusbar [role="status"]')).toContainText('Stage files')
  await expect(page.locator('.error-dialog')).toHaveCount(0)
  await page.evaluate(() => {
    ;(window as unknown as { __fixture: { releaseStage: () => void } }).__fixture.releaseStage()
  })
  const popup = page.getByRole('dialog', { name: 'Repository is busy', exact: true })
  await expect(popup).toBeVisible()
  await expect(popup.getByRole('alert')).toContainText('Fixture index.lock')
  await expect(page.locator('.statusbar [role="status"]')).toContainText('Up to date')
  const box = (await popup.boundingBox())!
  const viewport = page.viewportSize()!
  expect(Math.abs(box.x + box.width / 2 - viewport.width / 2)).toBeLessThan(2)
  expect(Math.abs(box.y + box.height / 2 - viewport.height / 2)).toBeLessThan(2)
  expect(await page.getByRole('navigation', { name: 'Repository actions' }).boundingBox()).toEqual(
    toolbar,
  )
  await expect(
    page.locator('.error-banner, .trust-banner, .conflict-banner, .operation-banner'),
  ).toHaveCount(0)
  await page.screenshot({ path: 'test-results/centered-error.png' })
  await page.keyboard.press('Escape')
  await expect(popup).toHaveCount(0)
})

test('process status stays at the window center across viewport sizes', async ({ page }) => {
  await mockDesktop(page)
  await page.getByRole('button', { name: /Local changes/ }).click()
  await page.evaluate(() => {
    ;(window as unknown as { __fixture: { holdStages: boolean } }).__fixture.holdStages = true
  })
  await page.getByRole('button', { name: 'Stage all', exact: true }).click()
  for (const width of [1440, 800, 440]) {
    await page.setViewportSize({ width, height: 940 })
    const label = page.locator('.statusbar [role="status"]')
    await expect(label).toContainText('Stage files')
    const box = (await label.boundingBox())!
    expect(Math.abs(box.x + box.width / 2 - width / 2)).toBeLessThan(2)
  }
  await page.setViewportSize({ width: 1440, height: 940 })
  await page.screenshot({ path: 'test-results/centered-status.png' })
  await page.evaluate(() => {
    ;(window as unknown as { __fixture: { releaseStage: () => void } }).__fixture.releaseStage()
  })
  await expect(page.locator('.statusbar [role="status"]')).toContainText('Up to date')
})

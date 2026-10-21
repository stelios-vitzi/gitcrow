import { createHighlighterCore } from 'shiki/core'
import { createJavaScriptRegexEngine } from 'shiki/engine/javascript'

const highlighter = createHighlighterCore({
  themes: [import('shiki/themes/github-dark.mjs')],
  langs: [
    import('shiki/langs/typescript.mjs'),
    import('shiki/langs/javascript.mjs'),
    import('shiki/langs/rust.mjs'),
    import('shiki/langs/vue.mjs'),
    import('shiki/langs/json.mjs'),
    import('shiki/langs/css.mjs'),
    import('shiki/langs/html.mjs'),
    import('shiki/langs/markdown.mjs'),
    import('shiki/langs/bash.mjs'),
    import('shiki/langs/python.mjs'),
    import('shiki/langs/toml.mjs'),
    import('shiki/langs/java.mjs'),
    import('shiki/langs/kotlin.mjs'),
    import('shiki/langs/groovy.mjs'),
    import('shiki/langs/csharp.mjs'),
    import('shiki/langs/go.mjs'),
    import('shiki/langs/sql.mjs'),
    import('shiki/langs/yaml.mjs'),
  ],
  engine: createJavaScriptRegexEngine(),
})
self.onmessage = async (event: MessageEvent<{ id: number; text: string; lang: string }>) => {
  const { id, text, lang } = event.data
  try {
    const h = await highlighter
    const language = h.getLoadedLanguages().includes(lang) ? lang : 'text'
    self.postMessage({ id, html: h.codeToHtml(text, { lang: language, theme: 'github-dark' }) })
  } catch {
    self.postMessage({ id, html: '' })
  }
}

import { createHighlighterCore } from 'shiki/core'
import { createJavaScriptRegexEngine } from 'shiki/engine/javascript'

const highlighter = createHighlighterCore({
  themes: [import('shiki/themes/github-dark.mjs')],
  langs: [
    import('shiki/langs/typescript.mjs'),
    import('shiki/langs/tsx.mjs'),
    import('shiki/langs/jsx.mjs'),
    import('shiki/langs/xml.mjs'),
    import('shiki/langs/c.mjs'),
    import('shiki/langs/cpp.mjs'),
    import('shiki/langs/powershell.mjs'),
    import('shiki/langs/dockerfile.mjs'),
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
    const options = { lang: language, theme: 'github-dark' }
    const escape = (value: string) =>
      value
        .replace(/&/g, '&amp;')
        .replace(/</g, '&lt;')
        .replace(/>/g, '&gt;')
        .replace(/"/g, '&quot;')
    const lines = h
      .codeToTokens(text, options)
      .tokens.map((line) =>
        line
          .map(
            (token) =>
              '<span style="color:' + token.color + '">' + escape(token.content) + '</span>',
          )
          .join(''),
      )
    self.postMessage({ id, html: h.codeToHtml(text, options), lines })
  } catch {
    self.postMessage({ id, html: '' })
  }
}

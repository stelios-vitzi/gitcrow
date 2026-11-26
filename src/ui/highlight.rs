//! A small, allocation-light lexer: comments, strings, numbers, keywords, and
//! type/variable names. It trades grammar precision for near-zero memory and
//! constant per-line cost, which is what a diff viewer needs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tok {
    Plain,
    Keyword,
    Str,
    Num,
    Comment,
    Var,
}

pub struct Lang {
    line_comments: &'static [&'static str],
    block: Option<(&'static str, &'static str)>,
    quotes: &'static [u8],
    keywords: &'static [&'static str],
    /// `$name`, `@name` or `--name` style variables.
    sigils: &'static [&'static str],
    types: bool,
}

const C_LIKE: &[&str] = &[
    "if",
    "else",
    "for",
    "while",
    "do",
    "return",
    "break",
    "continue",
    "switch",
    "case",
    "default",
    "const",
    "static",
    "struct",
    "enum",
    "union",
    "typedef",
    "void",
    "int",
    "char",
    "float",
    "double",
    "long",
    "short",
    "unsigned",
    "signed",
    "sizeof",
    "goto",
    "extern",
    "inline",
    "class",
    "public",
    "private",
    "protected",
    "virtual",
    "template",
    "typename",
    "namespace",
    "using",
    "new",
    "delete",
    "this",
    "true",
    "false",
    "nullptr",
    "NULL",
    "auto",
    "throw",
    "try",
    "catch",
    "import",
    "package",
    "interface",
    "extends",
    "implements",
    "final",
    "abstract",
    "boolean",
    "byte",
    "null",
    "var",
    "val",
    "fun",
    "object",
    "when",
    "is",
    "in",
    "override",
    "async",
    "await",
    "string",
    "bool",
    "readonly",
    "out",
    "ref",
    "foreach",
    "let",
];
const JS: &[&str] = &[
    "const",
    "let",
    "var",
    "function",
    "return",
    "if",
    "else",
    "for",
    "while",
    "do",
    "break",
    "continue",
    "switch",
    "case",
    "default",
    "import",
    "from",
    "export",
    "as",
    "class",
    "extends",
    "new",
    "this",
    "super",
    "true",
    "false",
    "null",
    "undefined",
    "typeof",
    "instanceof",
    "in",
    "of",
    "async",
    "await",
    "yield",
    "try",
    "catch",
    "finally",
    "throw",
    "interface",
    "type",
    "enum",
    "implements",
    "public",
    "private",
    "protected",
    "readonly",
    "static",
    "declare",
    "keyof",
    "void",
    "never",
    "unknown",
    "any",
    "string",
    "number",
    "boolean",
    "satisfies",
];
const RUST: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn",
    "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "Self",
    "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where", "while", "Some", "None", "Ok",
    "Err",
];
const PY: &[&str] = &[
    "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif", "else", "except",
    "False", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda", "None", "nonlocal", "not", "or",
    "pass", "raise", "return", "True", "try", "while", "with", "yield", "self",
];
const GO: &[&str] = &[
    "break",
    "case",
    "chan",
    "const",
    "continue",
    "default",
    "defer",
    "else",
    "fallthrough",
    "for",
    "func",
    "go",
    "goto",
    "if",
    "import",
    "interface",
    "map",
    "package",
    "range",
    "return",
    "select",
    "struct",
    "switch",
    "type",
    "var",
    "nil",
    "true",
    "false",
];
const SHELL: &[&str] = &[
    "if", "then", "else", "elif", "fi", "for", "while", "do", "done", "case", "esac", "in", "function", "return",
    "export", "local", "echo", "set", "unset", "source", "exit",
];
const SQL: &[&str] = &[
    "select",
    "from",
    "where",
    "insert",
    "into",
    "values",
    "update",
    "set",
    "delete",
    "create",
    "table",
    "drop",
    "alter",
    "index",
    "primary",
    "key",
    "not",
    "null",
    "and",
    "or",
    "join",
    "left",
    "right",
    "inner",
    "on",
    "as",
    "order",
    "by",
    "group",
    "having",
    "limit",
    "default",
    "integer",
    "text",
    "begin",
    "commit",
    "pragma",
    "unique",
    "check",
    "references",
];
const CSS: &[&str] = &[
    "important",
    "inherit",
    "initial",
    "none",
    "auto",
    "solid",
    "transparent",
    "flex",
    "grid",
    "block",
    "inline",
    "absolute",
    "relative",
    "fixed",
    "sticky",
    "hidden",
    "var",
    "calc",
];
const DATA: &[&str] = &["true", "false", "null", "yes", "no", "on", "off"];

static PLAIN: Lang = Lang {
    line_comments: &[],
    block: None,
    quotes: &[],
    keywords: &[],
    sigils: &[],
    types: false,
};

pub fn language(path: &str) -> &'static Lang {
    static RUST_L: Lang = Lang {
        line_comments: &["//"],
        block: Some(("/*", "*/")),
        quotes: b"\"",
        keywords: RUST,
        sigils: &[],
        types: true,
    };
    static JS_L: Lang = Lang {
        line_comments: &["//"],
        block: Some(("/*", "*/")),
        quotes: b"\"'`",
        keywords: JS,
        sigils: &[],
        types: true,
    };
    static C_L: Lang = Lang {
        line_comments: &["//"],
        block: Some(("/*", "*/")),
        quotes: b"\"'",
        keywords: C_LIKE,
        sigils: &[],
        types: true,
    };
    static GO_L: Lang = Lang {
        line_comments: &["//"],
        block: Some(("/*", "*/")),
        quotes: b"\"'`",
        keywords: GO,
        sigils: &[],
        types: true,
    };
    static PY_L: Lang = Lang {
        line_comments: &["#"],
        block: None,
        quotes: b"\"'",
        keywords: PY,
        sigils: &["@"],
        types: true,
    };
    static SH_L: Lang = Lang {
        line_comments: &["#"],
        block: None,
        quotes: b"\"'",
        keywords: SHELL,
        sigils: &["$"],
        types: false,
    };
    static SQL_L: Lang = Lang {
        line_comments: &["--"],
        block: Some(("/*", "*/")),
        quotes: b"'\"",
        keywords: SQL,
        sigils: &[],
        types: false,
    };
    static CSS_L: Lang = Lang {
        line_comments: &[],
        block: Some(("/*", "*/")),
        quotes: b"\"'",
        keywords: CSS,
        sigils: &["--", "$", "@"],
        types: false,
    };
    static DATA_L: Lang = Lang {
        line_comments: &["#"],
        block: None,
        quotes: b"\"'",
        keywords: DATA,
        sigils: &[],
        types: false,
    };
    static MARKUP_L: Lang = Lang {
        line_comments: &[],
        block: Some(("<!--", "-->")),
        quotes: b"\"'",
        keywords: &[],
        sigils: &[],
        types: false,
    };
    let ext = path
        .rsplit('/')
        .next()
        .and_then(|name| name.rsplit_once('.').map(|(_, e)| e))
        .unwrap_or("")
        .to_ascii_lowercase();
    let name = path.rsplit('/').next().unwrap_or("");
    match ext.as_str() {
        "rs" => &RUST_L,
        "js" | "mjs" | "cjs" | "jsx" | "ts" | "tsx" | "mts" | "cts" | "vue" | "svelte" => &JS_L,
        "c" | "h" | "cc" | "cpp" | "cxx" | "hpp" | "hh" | "java" | "kt" | "kts" | "cs" | "swift" | "dart" | "scala"
        | "m" | "mm" | "zig" => &C_L,
        "go" => &GO_L,
        "py" | "pyi" | "rb" => &PY_L,
        "sh" | "bash" | "zsh" | "fish" | "ps1" | "psm1" => &SH_L,
        "sql" => &SQL_L,
        "css" | "scss" | "sass" | "less" => &CSS_L,
        "json" | "jsonc" | "yaml" | "yml" | "toml" | "ini" | "cfg" | "conf" | "env" => &DATA_L,
        "html" | "htm" | "xml" | "svg" | "md" | "markdown" | "xaml" | "csproj" => &MARKUP_L,
        _ if name == "Dockerfile" || name == "Makefile" || name.starts_with(".git") => &SH_L,
        _ => &PLAIN,
    }
}

/// Tokenise one line. `in_block` carries an open block comment across lines.
pub fn scan(lang: &Lang, line: &str, in_block: &mut bool, out: &mut Vec<(usize, usize, Tok)>) {
    out.clear();
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut plain_start = 0;
    let push_plain = |out: &mut Vec<(usize, usize, Tok)>, from: usize, to: usize| {
        if to > from {
            out.push((from, to, Tok::Plain));
        }
    };
    while i < bytes.len() {
        if *in_block {
            let Some((_, close)) = lang.block else {
                *in_block = false;
                continue;
            };
            let end = match line[i..].find(close) {
                Some(p) => {
                    *in_block = false;
                    i + p + close.len()
                }
                None => bytes.len(),
            };
            push_plain(out, plain_start, i);
            out.push((i, end, Tok::Comment));
            i = end;
            plain_start = i;
            continue;
        }
        let rest = &line[i..];
        if let Some((open, close)) = lang.block
            && rest.starts_with(open)
        {
            *in_block = true;
            push_plain(out, plain_start, i);
            let end = line[i + open.len()..]
                .find(close)
                .map(|p| i + open.len() + p + close.len());
            match end {
                Some(e) => {
                    *in_block = false;
                    out.push((i, e, Tok::Comment));
                    i = e;
                }
                None => {
                    out.push((i, bytes.len(), Tok::Comment));
                    i = bytes.len();
                }
            }
            plain_start = i;
            continue;
        }
        if lang.line_comments.iter().any(|c| rest.starts_with(c))
            && !(lang.sigils.contains(&"--") && rest.starts_with("--"))
        {
            push_plain(out, plain_start, i);
            out.push((i, bytes.len(), Tok::Comment));
            return;
        }
        let c = bytes[i];
        if lang.quotes.contains(&c) {
            let mut j = i + 1;
            while j < bytes.len() {
                if bytes[j] == b'\\' {
                    j += 2;
                    continue;
                }
                if bytes[j] == c {
                    j += 1;
                    break;
                }
                j += 1;
            }
            let j = j.min(bytes.len());
            push_plain(out, plain_start, i);
            out.push((i, j, Tok::Str));
            i = j;
            plain_start = i;
            continue;
        }
        if let Some(sigil) = lang.sigils.iter().find(|s| rest.starts_with(**s)) {
            let mut j = i + sigil.len();
            while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || matches!(bytes[j], b'_' | b'-')) {
                j += 1;
            }
            if j > i + sigil.len() {
                push_plain(out, plain_start, i);
                out.push((i, j, Tok::Var));
                i = j;
                plain_start = i;
                continue;
            }
        }
        let boundary = i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
        if boundary && (c.is_ascii_digit() || (c == b'#' && lang.sigils.contains(&"--"))) {
            let mut j = i + 1;
            while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || matches!(bytes[j], b'.' | b'_' | b'%')) {
                j += 1;
            }
            push_plain(out, plain_start, i);
            out.push((i, j, Tok::Num));
            i = j;
            plain_start = i;
            continue;
        }
        if boundary && (c.is_ascii_alphabetic() || c == b'_') {
            let mut j = i + 1;
            while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                j += 1;
            }
            let word = &line[i..j];
            let keyword = lang.keywords.iter().any(|k| {
                if lang.keywords.as_ptr() == SQL.as_ptr() {
                    k.eq_ignore_ascii_case(word)
                } else {
                    *k == word
                }
            });
            let kind = if keyword {
                Some(Tok::Keyword)
            } else if lang.types
                && c.is_ascii_uppercase()
                && word.len() > 1
                && word.bytes().any(|b| b.is_ascii_lowercase())
            {
                Some(Tok::Var)
            } else {
                None
            };
            if let Some(kind) = kind {
                push_plain(out, plain_start, i);
                out.push((i, j, kind));
                plain_start = j;
            }
            i = j;
            continue;
        }
        // Advance by one UTF-8 character.
        i += line[i..].chars().next().map_or(1, char::len_utf8);
    }
    push_plain(out, plain_start, bytes.len());
}

pub fn plain() -> &'static Lang {
    &PLAIN
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tokens_cover_the_line_and_track_block_comments() {
        let lang = language("src/app.ts");
        let mut out = Vec::new();
        let mut block = false;
        let line = "const pageSize = 400 // more";
        scan(lang, line, &mut block, &mut out);
        assert_eq!(out.first().unwrap().2, Tok::Keyword);
        assert!(out.iter().any(|t| t.2 == Tok::Num));
        assert_eq!(out.last().unwrap().2, Tok::Comment);
        assert_eq!(out.last().unwrap().1, line.len());
        scan(lang, "a /* open", &mut block, &mut out);
        assert!(block);
        scan(lang, "still */ b", &mut block, &mut out);
        assert!(!block);
        let css = language("main.css");
        scan(css, "  background: var(--surface-1);", &mut block, &mut out);
        assert!(out.iter().any(|t| t.2 == Tok::Var));
    }
}

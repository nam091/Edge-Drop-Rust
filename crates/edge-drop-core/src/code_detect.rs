//! Fast heuristic syntax and language detection for clipboard text.

use std::sync::OnceLock;

use regex::Regex;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeDetectionResult {
    pub is_code: bool,
    pub language: String,
    pub display_name: String,
}

impl CodeDetectionResult {
    fn text() -> Self {
        Self {
            is_code: false,
            language: "text".into(),
            display_name: "Text".into(),
        }
    }

    fn code(language: &str, display_name: &str) -> Self {
        Self {
            is_code: true,
            language: language.into(),
            display_name: display_name.into(),
        }
    }
}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("valid built-in regex"))
}

fn json_like() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r#"(?s)^\{.*"[a-zA-Z0-9_$-]+"\s*:.*\}$"#)
}

fn looks_like_script() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(
        &RE,
        r#"(?:^|\n)\s*(?:import\s[^\n]*?\bfrom\s+['"]|export\s+(?:default|const|function|class)\b|(?:const|let|var)\s+(?:[\w$]+\s*(?::[^=\n]+)?=[^=]|[{\[])|function\s+[\w$]+\s*\()"#,
    )
}

fn html_doctype() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"(?i)<!DOCTYPE\s+html")
}

fn html_tag() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(
        &RE,
        r"(?i)<(html|head|body|div|span|p|a|svg|script|style|path|button|input|h[1-6]|table|form|ul|li|section|header|footer|template)\b[^>]*>",
    )
}

fn html_any_tag() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"(?i)</?[a-z][a-z0-9-]*\b")
}

fn css_at_rule() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(
        &RE,
        r"@(media|keyframes|import|supports|font-face|container)\b",
    )
}

fn css_pseudo() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r":(root|hover|focus|active|before|after|nth-child)\b")
}

fn css_block() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(
        &RE,
        r"(?:^|\n)\s*([.#]?[a-zA-Z0-9_#-]+(\s*,\s*[.#]?[a-zA-Z0-9_#-]+)*)\s*\{\s*[\n\r]?(?:\s*[a-zA-Z-]+:\s*[^;]+;\s*[\n\r]?)+}",
    )
}

fn css_property() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(
        &RE,
        r"(\b(color|background|padding|margin|display|flex|font-size|border|width|height|opacity|z-index|transform|box-shadow|overflow|position)\s*:\s*[^;]+;)",
    )
}

fn sql() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(
        &RE,
        r"(?i)^\s*(SELECT\s+[\s\S]+?\s+FROM\s+|INSERT\s+INTO\s+|UPDATE\s+[\s\S]+?\s+SET\s+|DELETE\s+FROM\s+|CREATE\s+(TABLE|INDEX|VIEW|DATABASE)\s+|ALTER\s+TABLE\s+|DROP\s+(TABLE|DATABASE)\s+|WITH\s+\w+\s+AS\s*\()",
    )
}

fn bash_shebang() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"^#!/bin/(bash|sh|zsh)")
}

fn bash_command() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(
        &RE,
        r"(?m)^\s*(npm|pnpm|yarn|bun|git|curl|docker|sudo|brew|npx|apt-get|systemctl|cargo|cargo-build|pip|pip3|pytest|vitest)\s+[a-zA-Z0-9_./:-]+",
    )
}

fn bash_builtin() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(
        &RE,
        r"(?m)^\s*(export\s+[A-Z0-9_]+=|chmod\s+\+?[0-9xrw]+|mkdir\s+-p|rm\s+-rf|grep\s+-)",
    )
}

fn py_def() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(
        &RE,
        r"(?m)(?:^|\n)\s*def\s+[a-zA-Z_]\w*\s*\(.*?\)\s*(?:->\s*[^:]+)?\s*:",
    )
}

fn py_class() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"(?m)(?:^|\n)\s*class\s+[a-zA-Z_]\w*(?:\(.*?\))?\s*:")
}

fn py_import() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"(?m)(?:^|\n)\s*from\s+[a-zA-Z_.]+\s+import\s+")
}

fn py_main() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(
        &RE,
        r#"(?m)(?:^|\n)\s*if\s+__name__\s*==\s*['"]__main__['"]\s*:"#,
    )
}

fn py_elif() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"(?m)(?:^|\n)\s*elif\s+[^:]+:")
}

fn py_print() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"\bprint\(.*?\)")
}

fn py_keywords() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"\b(self|elif|import|None|True|False)\b")
}

fn rust_fn() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(
        &RE,
        r"\bfn\s+[a-zA-Z_]\w*\s*\(.*?\)\s*(?:->\s*[^\{]+)?\s*\{",
    )
}

fn rust_keywords() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(
        &RE,
        r"(\blet\s+mut\s+|\bimpl\s+[A-Z]\w*|\bpub\s+struct\s+[A-Z]\w*|\buse\s+std::|\bmatch\s+\w+\s*\{|println!\()",
    )
}

fn go_package() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"\bpackage\s+[a-zA-Z_]\w*")
}

fn go_func() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(
        &RE,
        r"\bfunc\s+(?:\([a-zA-Z0-9_* ]+\)\s+)?[a-zA-Z_]\w*\(.*?\)",
    )
}

fn go_misc() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"\b(import\s*\(\s*[\r\n]+|fmt\.Print|go\s+func\(\))")
}

fn cpp_include() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"#include\s+<[a-zA-Z0-9_.]+>")
}

fn cpp_std() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(
        &RE,
        r"\bstd::(cout|cin|vector|string|make_unique|make_shared)\b",
    )
}

fn cpp_main() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"\bint\s+main\s*\([^)]*\)\s*\{")
}

fn cs_using() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"\busing\s+System(\.[A-Za-z0-9_]+)*;")
}

fn cs_namespace() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"\bnamespace\s+[A-Za-z0-9_.]+\s*\{")
}

fn cs_type() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(
        &RE,
        r"\b(public|private|protected)\s+(class|interface|enum|struct|async\s+Task)\s+[A-Za-z0-9_]+",
    )
}

fn ts_types() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(
        &RE,
        r":\s*(string|number|boolean|any|void|unknown|never|Record<|Array<|Promise<|React\.[A-Za-z]+)\b",
    )
}

fn ts_decl() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(
        &RE,
        r"\b(interface\s+[A-Z]\w*|type\s+[A-Z]\w*\s*=|as\s+const\b|<[A-Z]\w*>\s*\()",
    )
}

fn jsx_tag() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(
        &RE,
        r"<[A-Z][a-zA-Z0-9]*\b[^>]*(/?>|>[\s\S]*?</[A-Z][a-zA-Z0-9]*>)",
    )
}

fn jsx_fragment() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"<>\s*[\s\S]*?</>")
}

fn jsx_classname() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"\bclassName=")
}

fn jsx_lower_tag() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r#"(^|[^'"`/\w])<[a-z][a-z0-9-]*\b[^<>]*>"#)
}

fn js_keywords() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(
        &RE,
        r#"\b(import\s+.*?from\s+['"]|export\s+(default\s+|const\s+|function\s+|class\s+)|const\s+[a-zA-Z0-9_$]+(\s*:\s*[^=]+)?\s*=|let\s+[a-zA-Z0-9_$]+(\s*:\s*[^=]+)?\s*=|function\s+[a-zA-Z0-9_$]+\s*\(|console\.(log|error|warn|info)|async\s+function|await\s+[a-zA-Z0-9_$]+|=>\s*[\{\(])"#,
    )
}

fn gen_brackets() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"[{}\[\]();]")
}

fn gen_operators() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"===|!==|=>|&&|\|\||\+\+|--|\+=|-=|\*=|\/=|::|->")
}

fn gen_indent() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"(?m)^\s{2,}|\t")
}

fn gen_keywords() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(
        &RE,
        r"\b(return|if|else|for|while|switch|case|break|try|catch|throw|new|typeof|instanceof)\b",
    )
}

fn gen_literals() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"\b(true|false|null|undefined|NaN)\b")
}

fn gen_comments() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    re(&RE, r"(\/\/|#|\/\*|\*\/)")
}

/// Detect whether `raw` is a code snippet and infer its language.
pub fn detect_code(raw: &str) -> CodeDetectionResult {
    let text = raw.trim();
    if text.chars().count() < 4 {
        return CodeDetectionResult::text();
    }

    // 1. JSON
    if (text.starts_with('{') && text.ends_with('}'))
        || (text.starts_with('[') && text.ends_with(']'))
    {
        if serde_json::from_str::<serde_json::Value>(text).is_ok() {
            if text.contains(':') || text.contains('\n') || text.chars().count() > 20 {
                return CodeDetectionResult::code("json", "JSON");
            }
        } else if json_like().is_match(text) {
            return CodeDetectionResult::code("json", "JSON");
        }
    }

    let looks_script = !text.starts_with('<') && looks_like_script().is_match(text);

    // 2. HTML / XML / SVG
    if !looks_script
        && (html_doctype().is_match(text)
            || html_tag().is_match(text)
            || (text.starts_with('<') && text.ends_with('>') && html_any_tag().is_match(text)))
    {
        return CodeDetectionResult::code("html", "HTML");
    }

    // 3. CSS / SCSS
    if (css_at_rule().is_match(text)
        || css_pseudo().is_match(text)
        || css_block().is_match(text)
        || css_property().is_match(text))
        && text.contains('{')
        && text.contains('}')
        && text.contains(':')
    {
        return CodeDetectionResult::code("css", "CSS");
    }

    // 4. SQL
    if sql().is_match(text) {
        return CodeDetectionResult::code("sql", "SQL");
    }

    // 5. Bash / shell
    if bash_shebang().is_match(text)
        || bash_command().is_match(text)
        || bash_builtin().is_match(text)
    {
        return CodeDetectionResult::code("bash", "Bash");
    }

    // 6. Python
    if py_def().is_match(text)
        || py_class().is_match(text)
        || py_import().is_match(text)
        || py_main().is_match(text)
        || py_elif().is_match(text)
        || (py_print().is_match(text) && py_keywords().is_match(text))
    {
        return CodeDetectionResult::code("python", "Python");
    }

    // 7. Rust
    if rust_fn().is_match(text) || rust_keywords().is_match(text) {
        return CodeDetectionResult::code("rust", "Rust");
    }

    // 8. Go
    if go_package().is_match(text) || go_func().is_match(text) || go_misc().is_match(text) {
        return CodeDetectionResult::code("go", "Go");
    }

    // 9. C / C++ / C#
    if cpp_include().is_match(text) || cpp_std().is_match(text) || cpp_main().is_match(text) {
        return CodeDetectionResult::code("cpp", "C++");
    }
    if cs_using().is_match(text) || cs_namespace().is_match(text) || cs_type().is_match(text) {
        return CodeDetectionResult::code("csharp", "C#");
    }

    // 10. TypeScript / TSX / JavaScript / JSX
    let has_ts_types = ts_types().is_match(text) || ts_decl().is_match(text);
    let has_jsx = jsx_tag().is_match(text)
        || jsx_fragment().is_match(text)
        || jsx_classname().is_match(text)
        || (looks_script && jsx_lower_tag().is_match(text));
    let has_js_keywords = js_keywords().is_match(text);

    if has_js_keywords || has_jsx || has_ts_types || looks_script {
        if has_jsx {
            return if has_ts_types {
                CodeDetectionResult::code("tsx", "TSX")
            } else {
                CodeDetectionResult::code("jsx", "JSX")
            };
        }
        if has_ts_types {
            return CodeDetectionResult::code("typescript", "TypeScript");
        }
        return CodeDetectionResult::code("javascript", "JavaScript");
    }

    // 11. General code heuristics
    if text.lines().count() >= 2 {
        let mut score = 0;
        if gen_brackets().is_match(text) {
            score += 2;
        }
        if gen_operators().is_match(text) {
            score += 2;
        }
        if gen_indent().is_match(text) {
            score += 2;
        }
        if gen_keywords().is_match(text) {
            score += 3;
        }
        if gen_literals().is_match(text) {
            score += 1;
        }
        if gen_comments().is_match(text) {
            score += 1;
        }
        if score >= 5 {
            return CodeDetectionResult::code("javascript", "Code");
        }
    }

    CodeDetectionResult::text()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_is_not_code() {
        assert!(!detect_code("hello world, just a sentence").is_code);
        assert!(!detect_code("abc").is_code);
        assert!(!detect_code("").is_code);
    }

    #[test]
    fn detects_languages() {
        assert_eq!(
            detect_code(r#"{"name": "edge", "count": 3}"#).language,
            "json"
        );
        assert_eq!(
            detect_code("SELECT id, name FROM users WHERE id = 1").language,
            "sql"
        );
        assert_eq!(
            detect_code("def greet(name):\n    return name").language,
            "python"
        );
        assert_eq!(
            detect_code("fn main() {\n    println!(\"hi\");\n}").language,
            "rust"
        );
        assert_eq!(detect_code("package main\nfunc main() {}").language, "go");
        assert_eq!(
            detect_code("#include <stdio.h>\nint main() { return 0; }").language,
            "cpp"
        );
        assert_eq!(
            detect_code("const x = 5;\nconsole.log(x);").language,
            "javascript"
        );
        assert_eq!(
            detect_code("interface User {\n  name: string;\n}").language,
            "typescript"
        );
        assert_eq!(
            detect_code("<div class=\"card\">Hello</div>").language,
            "html"
        );
        assert_eq!(
            detect_code(".card {\n  color: red;\n  padding: 4px;\n}").language,
            "css"
        );
        assert_eq!(detect_code("git status && npm run build").language, "bash");
    }
}

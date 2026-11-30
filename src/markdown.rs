//! Markdown maison : rendu « en direct » dans l'éditeur et export HTML.
//!
//! Le module produit deux choses :
//! * `styled_runs()` : des plages de caractères stylées, utilisées par AppKit
//!   pour colorer le texte pendant la frappe (titres, gras, code, liens…) ;
//! * `to_html()` : un export HTML autonome (CSS embarqué, thème clair/sombre).
//!
//! Tout est en indices de *caractères* ; la conversion vers les indices UTF-16
//! attendus par `NSRange` est faite par `utf16_offsets()`.

/// Au-delà de cette taille (en caractères), la coloration en direct est désactivée
/// pour préserver la réactivité de la frappe.
pub const LIVE_STYLE_LIMIT: usize = 400_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RunStyle {
    /// 0 = corps de texte, 1..=6 = niveau de titre.
    pub heading: u8,
    pub bold: bool,
    pub italic: bool,
    pub mono: bool,
    pub quote: bool,
    /// Caractère de syntaxe (`#`, `**`, backtick, puce, `>`…) à afficher en retrait.
    pub marker: bool,
    pub link: bool,
    pub url: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Run {
    pub start: usize,
    pub end: usize,
    pub style: RunStyle,
}

impl Run {
    #[allow(dead_code)]
    pub fn len(&self) -> usize {
        self.end.saturating_sub(self.start)
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Table de correspondance indice de caractère → indice UTF-16.
/// Le vecteur a `chars + 1` entrées.
pub fn utf16_offsets(text: &str) -> Vec<usize> {
    let mut out = Vec::with_capacity(text.chars().count() + 1);
    let mut utf16 = 0usize;
    out.push(0);
    for c in text.chars() {
        utf16 += c.len_utf16();
        out.push(utf16);
    }
    out
}

/// Plages stylées, non chevauchantes, couvrant tout le texte.
pub fn styled_runs(text: &str) -> Vec<Run> {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return Vec::new();
    }
    let mut styles = vec![RunStyle::default(); chars.len()];

    let mut in_fence = false;
    let mut line_start = 0usize;
    while line_start <= chars.len() {
        let line_end = chars[line_start..]
            .iter()
            .position(|&c| c == '\n')
            .map(|off| line_start + off)
            .unwrap_or(chars.len());

        style_line(&chars, line_start, line_end, &mut in_fence, &mut styles);

        if line_end >= chars.len() {
            break;
        }
        line_start = line_end + 1;
    }

    coalesce(&styles)
}

fn coalesce(styles: &[RunStyle]) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    let mut start = 0usize;
    for i in 1..=styles.len() {
        let changed = i == styles.len() || styles[i] != styles[start];
        if changed {
            runs.push(Run {
                start,
                end: i,
                style: styles[start],
            });
            start = i;
        }
    }
    runs
}

fn style_line(
    chars: &[char],
    start: usize,
    end: usize,
    in_fence: &mut bool,
    styles: &mut [RunStyle],
) {
    let line = &chars[start..end];
    let trimmed: String = line.iter().collect::<String>();
    let trimmed = trimmed.trim_end();
    let indent = line.len() - line.iter().rev().skip_while(|c| **c == ' ').count();

    // Blocs de code ```
    if trimmed.trim_start().starts_with("```") {
        for style in &mut styles[start..end] {
            style.mono = true;
            style.marker = true;
        }
        *in_fence = !*in_fence;
        return;
    }
    if *in_fence {
        for style in &mut styles[start..end] {
            style.mono = true;
        }
        return;
    }

    // Règle horizontale
    let body = trimmed.trim();
    if body.chars().count() >= 3 {
        let c0 = body.chars().next().unwrap();
        if matches!(c0, '-' | '*' | '_') && body.chars().all(|c| c == c0) {
            for style in &mut styles[start..end] {
                style.marker = true;
            }
            return;
        }
    }

    let mut cursor = indent;

    // Citation
    while cursor < line.len() && line[cursor] == '>' {
        styles[start + cursor].marker = true;
        styles[start + cursor].quote = true;
        cursor += 1;
        if cursor < line.len() && line[cursor] == ' ' {
            styles[start + cursor].marker = true;
            styles[start + cursor].quote = true;
            cursor += 1;
        }
    }
    if cursor > indent {
        for style in &mut styles[start + cursor..end] {
            style.quote = true;
        }
    }

    // Titres ATX
    let mut heading = 0u8;
    let mut hash_count = 0usize;
    let mut probe = cursor;
    while probe < line.len() && line[probe] == '#' && hash_count < 7 {
        hash_count += 1;
        probe += 1;
    }
    if hash_count >= 1 && hash_count <= 6 && (probe >= line.len() || line[probe] == ' ') {
        heading = hash_count as u8;
        let prefix_end = if probe < line.len() { probe + 1 } else { probe };
        for idx in cursor..prefix_end.min(end) {
            styles[start + idx].marker = true;
            styles[start + idx].heading = heading;
        }
        cursor = prefix_end.min(end);
    }
    if heading > 0 {
        for style in &mut styles[start + cursor..end] {
            style.heading = heading;
        }
    }

    // Puces et numéros de liste
    let mut probe = cursor;
    while probe < line.len() && line[probe] == ' ' {
        probe += 1;
    }
    let marker_end = list_marker_end(line, probe).map(|e| (probe, e));
    if let Some((from, to)) = marker_end {
        for idx in from..to {
            styles[start + idx].marker = true;
        }
        cursor = to;
    }

    // Mise en forme en ligne sur le reste de la ligne
    inline_style(chars, start + cursor.min(line.len()), end, styles);
}

fn list_marker_end(line: &[char], probe: usize) -> Option<usize> {
    if probe >= line.len() {
        return None;
    }
    match line[probe] {
        '-' | '*' | '+' => {
            if probe + 1 < line.len() && line[probe + 1] == ' ' {
                Some(probe + 2)
            } else {
                None
            }
        }
        c if c.is_ascii_digit() => {
            let mut i = probe;
            while i < line.len() && line[i].is_ascii_digit() {
                i += 1;
            }
            if i < line.len()
                && (line[i] == '.' || line[i] == ')')
                && i + 1 < line.len()
                && line[i + 1] == ' '
            {
                Some(i + 2)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '\''
}

fn find_char(from: usize, to: usize, target: char, chars: &[char]) -> Option<usize> {
    (from..to).find(|&i| chars[i] == target)
}

fn find_pair(from: usize, to: usize, chars: &[char], a: char, b: char) -> Option<usize> {
    (from..to.saturating_sub(1)).find(|&i| chars[i] == a && chars[i + 1] == b)
}

/// Cherche le délimiteur de fermeture d'une emphase simple (`*` ou `_`).
fn find_emphasis_close(chars: &[char], from: usize, end: usize, delimiter: char) -> Option<usize> {
    let mut j = from;
    while j < end {
        if chars[j] == delimiter {
            let prev_same = chars[j - 1] == delimiter;
            let next_same = j + 1 < end && chars[j + 1] == delimiter;
            let tight_left = !chars[j - 1].is_whitespace();
            let boundary_ok = if delimiter == '_' {
                j + 1 >= end || !is_word_char(chars[j + 1])
            } else {
                true
            };
            if !prev_same && !next_same && tight_left && boundary_ok {
                return Some(j);
            }
        }
        j += 1;
    }
    None
}

fn inline_style(chars: &[char], start: usize, end: usize, styles: &mut [RunStyle]) {
    let mut i = start;
    while i < end {
        let c = chars[i];
        match c {
            '\\' => {
                // Échappement : on saute le caractère suivant.
                i += 2;
            }
            '`' => {
                if let Some(close) = find_char(i + 1, end, '`', chars) {
                    if close > i + 1 {
                        for style in &mut styles[i + 1..close] {
                            style.mono = true;
                        }
                        styles[i].marker = true;
                        styles[close].marker = true;
                        i = close + 1;
                        continue;
                    }
                }
                i += 1;
            }
            '*' | '_' => {
                let doubled = i + 1 < end && chars[i + 1] == c;
                if c == '_' && i > 0 && is_word_char(chars[i - 1]) {
                    // `snake_case` : pas d'emphase.
                    i += 1;
                    continue;
                }
                if doubled {
                    let close = find_pair(i + 2, end, chars, c, c);
                    if let Some(close) = close {
                        if close > i + 2 {
                            for style in &mut styles[i + 2..close] {
                                style.bold = true;
                            }
                            styles[i].marker = true;
                            styles[i + 1].marker = true;
                            styles[close].marker = true;
                            styles[close + 1].marker = true;
                            i = close + 2;
                            continue;
                        }
                    }
                    i += 2;
                } else {
                    // Italique simple : contenu non vide, sans espace aux bornes.
                    let close = if i + 1 < end && !chars[i + 1].is_whitespace() {
                        find_emphasis_close(chars, i + 1, end, c)
                    } else {
                        None
                    };
                    if let Some(close) = close {
                        for style in &mut styles[i + 1..close] {
                            style.italic = true;
                        }
                        styles[i].marker = true;
                        styles[close].marker = true;
                        i = close + 1;
                        continue;
                    }
                    i += 1;
                }
            }
            '[' => {
                if let Some(rb) = find_char(i + 1, end, ']', chars) {
                    if rb + 1 < end && chars[rb + 1] == '(' {
                        if let Some(rp) = find_char(rb + 2, end, ')', chars) {
                            if rb > i + 1 {
                                for style in &mut styles[i + 1..rb] {
                                    style.link = true;
                                }
                            }
                            if rp > rb + 2 {
                                for style in &mut styles[rb + 2..rp] {
                                    style.url = true;
                                }
                            }
                            styles[i].marker = true;
                            styles[rb].marker = true;
                            styles[rb + 1].marker = true;
                            styles[rp].marker = true;
                            i = rp + 1;
                            continue;
                        }
                    }
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
}

// ---------------------------------------------------------------------------
// Export HTML
// ---------------------------------------------------------------------------

fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// Rend une ligne (ou un fragment) de Markdown en HTML en ligne.
pub fn inline_html(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 16);
    let mut i = 0usize;
    let n = chars.len();
    while i < n {
        let c = chars[i];
        match c {
            '\\' if i + 1 < n => {
                out.push_str(&escape_html(&chars[i + 1].to_string()));
                i += 2;
            }
            '`' => {
                if let Some(close) = find_char(i + 1, n, '`', &chars) {
                    let inner: String = chars[i + 1..close].iter().collect();
                    out.push_str("<code>");
                    out.push_str(&escape_html(&inner));
                    out.push_str("</code>");
                    i = close + 1;
                } else {
                    out.push('`');
                    i += 1;
                }
            }
            '*' | '_' => {
                let doubled = i + 1 < n && chars[i + 1] == c;
                if c == '_' && i > 0 && is_word_char(chars[i - 1]) {
                    out.push(c);
                    i += 1;
                    continue;
                }
                if doubled {
                    match find_pair(i + 2, n, &chars, c, c) {
                        Some(close) if close > i + 2 => {
                            let inner: String = chars[i + 2..close].iter().collect();
                            out.push_str("<strong>");
                            out.push_str(&inline_html(&inner));
                            out.push_str("</strong>");
                            i = close + 2;
                        }
                        _ => {
                            out.push(c);
                            out.push(c);
                            i += 2;
                        }
                    }
                } else {
                    let close = if i + 1 < n && !chars[i + 1].is_whitespace() {
                        find_emphasis_close(&chars, i + 1, n, c)
                    } else {
                        None
                    };
                    match close {
                        Some(close) if close > i + 1 => {
                            let inner: String = chars[i + 1..close].iter().collect();
                            out.push_str("<em>");
                            out.push_str(&inline_html(&inner));
                            out.push_str("</em>");
                            i = close + 1;
                        }
                        _ => {
                            out.push(c);
                            i += 1;
                        }
                    }
                }
            }
            '[' => {
                let link = find_char(i + 1, n, ']', &chars).and_then(|rb| {
                    if rb + 1 < n && chars[rb + 1] == '(' {
                        find_char(rb + 2, n, ')', &chars).map(|rp| (rb, rp))
                    } else {
                        None
                    }
                });
                match link {
                    Some((rb, rp)) => {
                        let label: String = chars[i + 1..rb].iter().collect();
                        let href: String = chars[rb + 2..rp].iter().collect();
                        out.push_str(&format!(
                            "<a href=\"{}\">{}</a>",
                            escape_html(href.trim()),
                            inline_html(&label)
                        ));
                        i = rp + 1;
                    }
                    None => {
                        out.push('[');
                        i += 1;
                    }
                }
            }
            _ => {
                out.push_str(&escape_html(&c.to_string()));
                i += 1;
            }
        }
    }
    out
}

/// Convertit un document Markdown complet en page HTML autonome.
pub fn to_html(markdown: &str, title: &str) -> String {
    let body = render_blocks(markdown);
    let title = escape_html(title);
    format!(
        "<!doctype html>\n<html lang=\"fr\">\n<head>\n<meta charset=\"utf-8\">\n\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
<meta name=\"generator\" content=\"Quill\">\n\
<title>{title}</title>\n<style>\n{HTML_STYLE}\n</style>\n</head>\n<body>\n\
<main>\n{body}</main>\n</body>\n</html>\n"
    )
}

/// Rend le corps d'un document Markdown (sans l'enveloppe HTML).
pub fn render_blocks(markdown: &str) -> String {
    let mut body = String::new();
    let lines: Vec<&str> = markdown.lines().collect();
    let mut i = 0usize;

    while i < lines.len() {
        let raw = lines[i];
        let trimmed = raw.trim_start();

        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // Bloc de code délimité
        if trimmed.starts_with("```") {
            let language = trimmed.trim_start_matches("```").trim();
            i += 1;
            let mut code = String::new();
            while i < lines.len() && !lines[i].trim_start().starts_with("```") {
                code.push_str(lines[i]);
                code.push('\n');
                i += 1;
            }
            i += 1; // ligne de fermeture
            let class = if language.is_empty() {
                String::new()
            } else {
                format!(" class=\"language-{}\"", escape_html(language))
            };
            body.push_str(&format!(
                "<pre><code{class}>{}</code></pre>\n",
                escape_html(&code)
            ));
            continue;
        }

        // Titres
        let hashes = trimmed.chars().take_while(|&c| c == '#').count();
        if (1..=6).contains(&hashes) && trimmed.chars().nth(hashes).map_or(true, |c| c == ' ') {
            let text = trimmed[hashes..].trim();
            body.push_str(&format!("<h{hashes}>{}</h{hashes}>\n", inline_html(text)));
            i += 1;
            continue;
        }

        // Règle horizontale
        let rule_char = trimmed.chars().next().unwrap_or(' ');
        if trimmed.chars().count() >= 3
            && matches!(rule_char, '-' | '*' | '_')
            && trimmed.chars().all(|c| c == rule_char)
        {
            body.push_str("<hr>\n");
            i += 1;
            continue;
        }

        // Citation (les lignes `>` consécutives forment un seul bloc)
        if trimmed.starts_with('>') {
            let mut inner = String::new();
            while i < lines.len() {
                let l = lines[i].trim_start();
                if !l.starts_with('>') {
                    break;
                }
                inner.push_str(l.trim_start_matches('>').trim_start());
                inner.push('\n');
                i += 1;
            }
            body.push_str("<blockquote>\n");
            body.push_str(render_blocks(&inner).trim_end());
            body.push_str("\n</blockquote>\n");
            continue;
        }

        // Listes
        if let Some((ordered, _)) = list_item(raw) {
            body.push_str(if ordered { "<ol>\n" } else { "<ul>\n" });
            while i < lines.len() {
                match list_item(lines[i]) {
                    Some((k, content_start)) if k == ordered => {
                        let text = lines[i][content_start..].trim();
                        body.push_str(&format!("  <li>{}</li>\n", inline_html(text)));
                        i += 1;
                    }
                    _ => break,
                }
            }
            body.push_str(if ordered { "</ol>\n" } else { "</ul>\n" });
            continue;
        }

        // Paragraphe : les lignes successives sont recollées.
        let mut paragraph = String::new();
        while i < lines.len() {
            let l = lines[i];
            if l.trim().is_empty() {
                break;
            }
            let t = l.trim_start();
            if t.starts_with("```") || t.starts_with('>') || list_item(l).is_some() {
                break;
            }
            let hashes = t.chars().take_while(|&c| c == '#').count();
            if (1..=6).contains(&hashes) && t.chars().nth(hashes).map_or(true, |c| c == ' ') {
                break;
            }
            if !paragraph.is_empty() {
                paragraph.push(' ');
            }
            paragraph.push_str(t.trim_end());
            i += 1;
        }
        body.push_str(&format!("<p>{}</p>\n", inline_html(&paragraph)));
    }

    body
}

/// Renvoie `Some((ordonnee, index_contenu))` si la ligne ouvre un élément de liste.
fn list_item(line: &str) -> Option<(bool, usize)> {
    let indent = line.len() - line.trim_start().len();
    let rest = &line[indent..];
    if let Some(after) = rest
        .strip_prefix("- ")
        .or_else(|| rest.strip_prefix("* "))
        .or_else(|| rest.strip_prefix("+ "))
    {
        let _ = after;
        return Some((false, indent + 2));
    }
    let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 {
        let after = &rest[digits..];
        if after.starts_with(". ") || after.starts_with(") ") {
            return Some((true, indent + digits + 2));
        }
    }
    None
}

const HTML_STYLE: &str = r#"
:root {
  color-scheme: light dark;
  --text: #1d1d1f;
  --muted: #6e6e73;
  --bg: #fdfdfc;
  --accent: #0a6cff;
  --code-bg: #f2f2f4;
  --rule: #e3e3e6;
}
@media (prefers-color-scheme: dark) {
  :root {
    --text: #e8e8ea;
    --muted: #9a9aa1;
    --bg: #161618;
    --accent: #5aa9ff;
    --code-bg: #242429;
    --rule: #2f2f35;
  }
}
* { box-sizing: border-box; }
body {
  margin: 0;
  background: var(--bg);
  color: var(--text);
  font-family: "New York", "Iowan Old Style", Charter, Georgia, serif;
  font-size: 19px;
  line-height: 1.62;
  -webkit-font-smoothing: antialiased;
}
main { max-width: 44rem; margin: 0 auto; padding: 4rem 1.5rem 6rem; }
h1, h2, h3, h4, h5, h6 {
  font-family: -apple-system, "SF Pro Text", "Helvetica Neue", sans-serif;
  line-height: 1.25;
  margin: 2.4em 0 0.6em;
  letter-spacing: -0.012em;
}
h1 { font-size: 2.1em; margin-top: 0.6em; }
h2 { font-size: 1.6em; }
h3 { font-size: 1.3em; }
h4, h5, h6 { font-size: 1.1em; }
p { margin: 0 0 1.15em; }
a { color: var(--accent); text-decoration-thickness: 1px; text-underline-offset: 2px; }
code {
  font-family: "SF Mono", Menlo, monospace;
  font-size: 0.86em;
  background: var(--code-bg);
  padding: 0.12em 0.34em;
  border-radius: 5px;
}
pre {
  background: var(--code-bg);
  padding: 1em 1.2em;
  border-radius: 10px;
  overflow-x: auto;
}
pre code { background: none; padding: 0; font-size: 0.85em; }
blockquote {
  margin: 0 0 1.15em;
  padding: 0.1em 0 0.1em 1.1em;
  border-left: 3px solid var(--rule);
  color: var(--muted);
  font-style: italic;
}
ul, ol { margin: 0 0 1.15em; padding-left: 1.4em; }
li { margin: 0.25em 0; }
hr { border: none; border-top: 1px solid var(--rule); margin: 2.6em 0; }
img { max-width: 100%; }
"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn styles_at(text: &str) -> Vec<(String, RunStyle)> {
        styled_runs(text)
            .into_iter()
            .map(|r| {
                let s: String = text.chars().skip(r.start).take(r.len()).collect();
                (s, r.style)
            })
            .collect()
    }

    #[test]
    fn empty_text_has_no_runs() {
        assert!(styled_runs("").is_empty());
    }

    #[test]
    fn runs_cover_every_character() {
        let text = "# Titre\n\ntexte *italique* et `code`\n\n> citation\n";
        let runs = styled_runs(text);
        let total: usize = runs.iter().map(|r| r.len()).sum();
        assert_eq!(total, text.chars().count());
        let mut cursor = 0;
        for run in runs {
            assert_eq!(run.start, cursor);
            cursor = run.end;
        }
    }

    #[test]
    fn headings_are_detected() {
        let runs = styles_at("## Sous-titre\n");
        let heading: String = runs
            .iter()
            .filter(|(_, s)| s.heading == 2)
            .map(|(t, _)| t.as_str())
            .collect();
        assert_eq!(heading, "## Sous-titre");
        assert!(runs[0].1.marker);
    }

    #[test]
    fn bold_and_italic() {
        let runs = styles_at("du **gras** et de l'*italique*");
        assert!(runs.iter().any(|(t, s)| t == "gras" && s.bold));
        assert!(runs.iter().any(|(t, s)| t == "italique" && s.italic));
        // Les délimiteurs sont signalés comme marqueurs de syntaxe.
        assert!(runs.iter().any(|(t, s)| t == "**" && s.marker));
    }

    #[test]
    fn snake_case_is_not_italic() {
        let runs = styles_at("variable snake_case_name ici");
        assert!(runs.iter().all(|(_, s)| !s.italic));
    }

    #[test]
    fn inline_code() {
        let runs = styles_at("appelle `quill --version` ici");
        assert!(runs.iter().any(|(t, s)| t == "quill --version" && s.mono));
    }

    #[test]
    fn links() {
        let runs = styles_at("voir [le site](https://exemple.fr) maintenant");
        assert!(runs.iter().any(|(t, s)| t == "le site" && s.link));
        assert!(runs.iter().any(|(t, s)| t == "https://exemple.fr" && s.url));
    }

    #[test]
    fn quotes_lists_and_rules() {
        let runs = styles_at("> citation\n- puce\n---\n");
        assert!(runs.iter().any(|(t, s)| t.contains("citation") && s.quote));
        assert!(runs.iter().any(|(t, s)| t == "- " && s.marker));
        assert!(runs.iter().any(|(t, s)| t == "---" && s.marker));
    }

    #[test]
    fn fenced_code_block_is_mono() {
        let runs = styles_at("```\nlet x = 1;\n```\n");
        assert!(runs.iter().any(|(t, s)| t == "let x = 1;" && s.mono));
        assert!(runs.iter().any(|(t, s)| t == "```" && s.mono && s.marker));
    }

    #[test]
    fn utf16_offsets_handle_astral_characters() {
        let text = "a😊é";
        assert_eq!(utf16_offsets(text), vec![0, 1, 3, 4]);
    }

    #[test]
    fn html_headings_and_paragraphs() {
        let html = to_html("# Titre\n\nUn paragraphe\nsur deux lignes.", "doc");
        assert!(html.contains("<h1>Titre</h1>"));
        assert!(html.contains("<p>Un paragraphe sur deux lignes.</p>"));
        assert!(html.contains("<title>doc</title>"));
    }

    #[test]
    fn html_escapes() {
        let html = to_html("a < b & c > d", "x & y");
        assert!(html.contains("a &lt; b &amp; c &gt; d"));
        assert!(html.contains("<title>x &amp; y</title>"));
    }

    #[test]
    fn html_lists_code_and_links() {
        let html = to_html(
            "- un\n- deux\n\n1. premier\n2. second\n\n```rust\nfn main() {}\n```\n\n[lien](https://a.fr)",
            "d",
        );
        assert!(html.contains("<ul>\n  <li>un</li>\n  <li>deux</li>\n</ul>"));
        assert!(html.contains("<ol>\n  <li>premier</li>\n  <li>second</li>\n</ol>"));
        assert!(html.contains("<pre><code class=\"language-rust\">fn main() {}\n</code></pre>"));
        assert!(html.contains("<a href=\"https://a.fr\">lien</a>"));
    }

    #[test]
    fn html_blockquote_and_rule() {
        let html = to_html("> une citation\n\n---\n", "d");
        assert!(html.contains("<blockquote>"));
        assert!(html.contains("une citation"));
        assert!(html.contains("<hr>"));
    }

    #[test]
    fn html_inline_formatting() {
        assert_eq!(inline_html("**gras**"), "<strong>gras</strong>");
        assert_eq!(inline_html("*ital*"), "<em>ital</em>");
        assert_eq!(inline_html("`code`"), "<code>code</code>");
        assert_eq!(inline_html("[a](b)"), "<a href=\"b\">a</a>");
        assert_eq!(inline_html("2 * 3"), "2 * 3");
    }

    #[test]
    fn html_document_is_self_contained() {
        let html = to_html("bonjour", "Salut");
        assert!(html.starts_with("<!doctype html>"));
        assert!(html.contains("<style>"));
        assert!(html.contains("</html>"));
    }
}

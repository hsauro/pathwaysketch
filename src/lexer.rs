//! Splits one source line into tokens.

use crate::ast::Pos;
use crate::Diag;

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Id(String),
    /// Source text and value.
    Num(String, f64),
    Str(String),
    Color(String),
    /// Punctuation and operators.
    Sym(&'static str),
    /// Everything after a `;` that is outside braces: a rate law, passed through.
    Rest(String),
}

// Longer symbols come before their prefixes.
const SYMBOLS: [&str; 16] =
    ["->", "=>", "-|", "-o", "(", ")", "[", "]", "{", "}", ":", ",", "+", "$", "=", ";"];

fn id_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn id_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Length in chars of the number at the start of `s`, or 0.
fn number_len(s: &[char]) -> usize {
    let digits = |mut i: usize| {
        while i < s.len() && s[i].is_ascii_digit() {
            i += 1;
        }
        i
    };
    let start = usize::from(s.first() == Some(&'-'));
    let mut i = digits(start);
    let mut count = i - start;
    if s.get(i) == Some(&'.') {
        let j = digits(i + 1);
        count += j - i - 1;
        i = j;
    }
    if count == 0 {
        return 0;
    }
    if matches!(s.get(i), Some('e' | 'E')) {
        let sign = usize::from(matches!(s.get(i + 1), Some('+' | '-')));
        let j = digits(i + 1 + sign);
        if j > i + 1 + sign {
            i = j;
        }
    }
    i
}

/// Remove a trailing `//` comment, ignoring `//` inside strings.
fn strip_comment(chars: &[char]) -> &[char] {
    let mut in_str = false;
    for i in 0..chars.len() {
        match chars[i] {
            '"' => in_str = !in_str,
            '/' if !in_str && chars.get(i + 1) == Some(&'/') => return &chars[..i],
            _ => {}
        }
    }
    chars
}

pub fn lex_line(text: &str, line: usize) -> Result<Vec<(Tok, Pos)>, Diag> {
    let all: Vec<char> = text.chars().collect();
    let s = strip_comment(&all);
    let mut out = Vec::new();
    let mut i = 0;
    let mut braces = 0;
    while i < s.len() {
        let c = s[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        let pos = Pos { line, col: i + 1 };
        if id_start(c) {
            let start = i;
            while i < s.len() && id_char(s[i]) {
                i += 1;
            }
            out.push((Tok::Id(s[start..i].iter().collect()), pos));
            continue;
        }
        let n = number_len(&s[i..]);
        if n > 0 {
            let t: String = s[i..i + n].iter().collect();
            let v: f64 = t.parse().map_err(|_| Diag::new(pos, format!("bad number '{t}'")))?;
            if !v.is_finite() {
                return Err(Diag::new(pos, format!("number '{t}' is too large")));
            }
            out.push((Tok::Num(t, v), pos));
            i += n;
            continue;
        }
        if c == '"' {
            match s[i + 1..].iter().position(|&c| c == '"') {
                Some(n) => {
                    out.push((Tok::Str(s[i + 1..i + 1 + n].iter().collect()), pos));
                    i += n + 2;
                }
                None => return Err(Diag::new(pos, "missing closing quote")),
            }
            continue;
        }
        if c == '#' {
            let hex: String = s[i + 1..].iter().take_while(|c| id_char(**c)).collect();
            if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
                let msg = "a color is '#' followed by 6 hex digits, e.g. #DCEBFA (comments start with //)";
                return Err(Diag::new(pos, msg));
            }
            out.push((Tok::Color(format!("#{hex}")), pos));
            i += 7;
            continue;
        }
        let found = SYMBOLS.iter().find(|sym| sym.chars().enumerate().all(|(k, ch)| s.get(i + k) == Some(&ch)));
        let Some(&sym) = found else {
            return Err(Diag::new(pos, format!("unexpected character '{c}'")));
        };
        i += sym.len();
        match sym {
            "-o" if s.get(i).is_some_and(|c| id_char(*c)) => {
                return Err(Diag::new(pos, "put a space after '-o'"));
            }
            "{" => braces += 1,
            "}" => braces -= 1,
            // After `name =` the rest of the line is an expression, passed through.
            "=" if braces <= 0 && out.len() == 1 && matches!(out[0].0, Tok::Id(_)) => {
                out.push((Tok::Sym(sym), pos));
                let rest: String = s[i..].iter().collect();
                let value = rest.trim().trim_end_matches(';').trim().to_string();
                if value.is_empty() {
                    return Err(Diag::new(Pos { line, col: s.len() + 1 }, "expected a value after '='"));
                }
                if value.contains(';') {
                    return Err(Diag::new(pos, "write one assignment per line"));
                }
                out.push((Tok::Rest(value), Pos { line, col: i + 1 }));
                return Ok(out);
            }
            ";" if braces <= 0 => {
                let rest: String = s[i..].iter().collect();
                out.push((Tok::Rest(rest.trim().trim_end_matches(';').trim().to_string()), pos));
                return Ok(out);
            }
            _ => {}
        }
        out.push((Tok::Sym(sym), pos));
    }
    Ok(out)
}

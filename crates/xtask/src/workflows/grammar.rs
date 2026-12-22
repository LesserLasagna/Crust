//! Structured YAML flow-mapping and GitHub Actions expression grammar helpers
//! for `xtask::workflows`.

/// Required `pull_request` activity types for automated code review.
pub(super) const REQUIRED_REVIEW_ACTIONS: [&str; 4] =
    ["opened", "ready_for_review", "reopened", "synchronize"];

fn has_unescaped_single_quote(inner: &str) -> bool {
    let bytes = inner.as_bytes();
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b == b'\'' {
            if bytes.get(i + 1) == Some(&b'\'') {
                i += 2;
                continue;
            }
            return true;
        }
        i += 1;
    }
    false
}

fn has_unescaped_double_quote(inner: &str) -> bool {
    let bytes = inner.as_bytes();
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b == b'\\' {
            i += 2;
            continue;
        }
        if b == b'"' {
            return true;
        }
        i += 1;
    }
    false
}

pub(super) fn unquote(name: &str) -> &str {
    let trimmed = name.trim();
    if let Some(inner) = trimmed
        .strip_prefix('\'')
        .and_then(|s| s.strip_suffix('\''))
        && !has_unescaped_single_quote(inner)
    {
        return inner;
    }
    if let Some(inner) = trimmed.strip_prefix('"').and_then(|s| s.strip_suffix('"'))
        && !has_unescaped_double_quote(inner)
    {
        return inner;
    }
    trimmed
}

/// Splits a YAML flow sequence (`[a, b]`) into unquoted, non-empty items while
/// respecting single- and double-quoted strings.
pub(super) fn flow_items(chunk: &str) -> Vec<&str> {
    let trimmed = chunk.trim();
    let without_open = trimmed.strip_prefix('[').unwrap_or(trimmed);
    let inner = without_open.strip_suffix(']').unwrap_or(without_open);
    split_flow_top_level(inner)
        .unwrap_or_default()
        .into_iter()
        .map(unquote)
        .filter(|item| !item.is_empty())
        .collect()
}

/// Advances `i` past the current byte when inside a single- or double-quoted
/// YAML flow string, returning `true` if the byte was consumed as quoted text.
fn advance_in_quotes(
    bytes: &[u8],
    i: &mut usize,
    in_single: &mut bool,
    in_double: &mut bool,
) -> bool {
    let Some(&b) = bytes.get(*i) else {
        return false;
    };
    if *in_single {
        if b == b'\'' {
            if bytes.get(*i + 1) == Some(&b'\'') {
                *i += 2;
                return true;
            }
            *in_single = false;
        }
        *i += 1;
        return true;
    }
    if *in_double {
        if b == b'\\' {
            *i += 2;
            return true;
        }
        if b == b'"' {
            *in_double = false;
        }
        *i += 1;
        return true;
    }
    false
}

/// Splits a YAML flow fragment on top-level commas outside quotes and nested
/// `[]` / `{}` delimiters. Returns `None` on unbalanced quotes or delimiters.
fn split_flow_top_level(input: &str) -> Option<Vec<&str>> {
    let bytes = input.as_bytes();
    let mut parts = Vec::new();
    let mut start = 0;
    let mut i = 0;
    let mut in_single = false;
    let mut in_double = false;
    let mut bracket_depth: usize = 0;
    let mut brace_depth: usize = 0;
    while let Some(&b) = bytes.get(i) {
        if advance_in_quotes(bytes, &mut i, &mut in_single, &mut in_double) {
            continue;
        }
        match b {
            b'\'' => in_single = true,
            b'"' => in_double = true,
            b'[' => bracket_depth += 1,
            b']' => bracket_depth = bracket_depth.checked_sub(1)?,
            b'{' => brace_depth += 1,
            b'}' => brace_depth = brace_depth.checked_sub(1)?,
            b',' if bracket_depth == 0 && brace_depth == 0 => {
                parts.push(input.get(start..i)?.trim());
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if in_single || in_double || bracket_depth != 0 || brace_depth != 0 {
        return None;
    }
    parts.push(input.get(start..)?.trim());
    Some(parts)
}

/// Splits a single YAML flow-mapping entry (`key: value`) at the first
/// top-level colon outside quotes.
fn split_flow_entry(entry: &str) -> Option<(&str, &str)> {
    let bytes = entry.as_bytes();
    let mut i = 0;
    let mut in_single = false;
    let mut in_double = false;
    while let Some(&b) = bytes.get(i) {
        if advance_in_quotes(bytes, &mut i, &mut in_single, &mut in_double) {
            continue;
        }
        match b {
            b'\'' => in_single = true,
            b'"' => in_double = true,
            b':' => {
                let key = unquote(entry.get(..i)?);
                let value = entry.get(i + 1..)?.trim();
                return (!key.is_empty()).then_some((key, value));
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Parses a YAML inline flow mapping (`{k1: v1, k2: [a, b]}`) into unquoted
/// keys and raw trimmed value slices.
pub(super) fn parse_flow_mapping(text: &str) -> Option<Vec<(&str, &str)>> {
    let inner = text.trim().strip_prefix('{')?.strip_suffix('}')?;
    let mut pairs = Vec::new();
    for entry in split_flow_top_level(inner)? {
        if entry.is_empty() {
            continue;
        }
        pairs.push(split_flow_entry(entry)?);
    }
    Some(pairs)
}

/// Strips an optional leading YAML block-scalar indicator (`|`, `>`, `|-`, `>-`,
/// `|+`, `>+`) and an optional single outer `${{ ... }}` wrapper.
fn strip_expr_wrappers(condition: &str) -> &str {
    let mut expr = condition.trim();
    if let Some(first) = expr.as_bytes().first()
        && matches!(first, b'|' | b'>')
    {
        let mut idx = 1;
        while let Some(b) = expr.as_bytes().get(idx)
            && matches!(b, b'-' | b'+')
        {
            idx += 1;
        }
        if expr.as_bytes().get(idx).is_none_or(u8::is_ascii_whitespace) {
            expr = expr.get(idx..).unwrap_or("").trim();
        }
    }
    if let Some(inner) = expr.strip_prefix("${{").and_then(|s| s.strip_suffix("}}"))
        && !inner.contains("}}")
    {
        expr = inner.trim();
    }
    expr
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    LParen,
    RParen,
    Or,
    And,
    Bang,
    Eq,
    Ne,
    Rel,
    Str(String),
    Ident(String),
    Other(char),
}

const fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-' | b'*')
}

fn lex_single_quoted(input: &str, start: usize) -> Option<(String, usize)> {
    let bytes = input.as_bytes();
    let mut i = start + 1;
    let mut value = String::new();
    while let Some(&b) = bytes.get(i) {
        if b == b'\'' {
            if bytes.get(i + 1) == Some(&b'\'') {
                value.push('\'');
                i += 2;
                continue;
            }
            return Some((value, i + 1));
        }
        let ch = input.get(i..)?.chars().next()?;
        value.push(ch);
        i += ch.len_utf8();
    }
    None
}

fn lex_double_quoted(input: &str, start: usize) -> Option<(String, usize)> {
    let bytes = input.as_bytes();
    let mut i = start + 1;
    let mut value = String::new();
    while let Some(&b) = bytes.get(i) {
        if b == b'\\' {
            let escaped = input.get(i + 1..)?.chars().next()?;
            value.push(escaped);
            i += 1 + escaped.len_utf8();
            continue;
        }
        if b == b'"' {
            return Some((value, i + 1));
        }
        let ch = input.get(i..)?.chars().next()?;
        value.push(ch);
        i += ch.len_utf8();
    }
    None
}

fn lex_expr(input: &str) -> Option<Vec<Token>> {
    let bytes = input.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        match b {
            b'(' => {
                tokens.push(Token::LParen);
                i += 1;
            }
            b')' => {
                tokens.push(Token::RParen);
                i += 1;
            }
            b'|' if bytes.get(i + 1) == Some(&b'|') => {
                tokens.push(Token::Or);
                i += 2;
            }
            b'&' if bytes.get(i + 1) == Some(&b'&') => {
                tokens.push(Token::And);
                i += 2;
            }
            b'=' if bytes.get(i + 1) == Some(&b'=') => {
                tokens.push(Token::Eq);
                i += 2;
            }
            b'!' if bytes.get(i + 1) == Some(&b'=') => {
                tokens.push(Token::Ne);
                i += 2;
            }
            b'!' => {
                tokens.push(Token::Bang);
                i += 1;
            }
            b'<' | b'>' => {
                tokens.push(Token::Rel);
                i += if bytes.get(i + 1) == Some(&b'=') {
                    2
                } else {
                    1
                };
            }
            b'\'' => {
                let (value, next_i) = lex_single_quoted(input, i)?;
                tokens.push(Token::Str(value));
                i = next_i;
            }
            b'"' => {
                let (value, next_i) = lex_double_quoted(input, i)?;
                tokens.push(Token::Str(value));
                i = next_i;
            }
            c if is_ident_byte(c) => {
                let start = i;
                while bytes.get(i).copied().is_some_and(is_ident_byte) {
                    i += 1;
                }
                tokens.push(Token::Ident(input.get(start..i)?.to_owned()));
            }
            _ => {
                let ch = input.get(i..)?.chars().next()?;
                tokens.push(Token::Other(ch));
                i += ch.len_utf8();
            }
        }
    }
    Some(tokens)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CmpOp {
    Eq,
    Ne,
}

#[derive(Debug, Clone)]
enum Expr {
    Bool(bool),
    Str(String),
    Prop(String),
    Unknown,
    Not(Box<Self>),
    And(Box<Self>, Box<Self>),
    Or(Box<Self>, Box<Self>),
    Cmp {
        lhs: Box<Self>,
        op: CmpOp,
        rhs: Box<Self>,
    },
}

struct ExprParser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> ExprParser<'a> {
    const fn new(tokens: &'a [Token]) -> Self {
        Self { tokens, pos: 0 }
    }

    fn peek(&self) -> Option<&'a Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<&'a Token> {
        let token = self.tokens.get(self.pos)?;
        self.pos += 1;
        Some(token)
    }

    fn consume_balanced(&mut self, open: &Token, close: &Token) -> Option<()> {
        if self.next() != Some(open) {
            return None;
        }
        let mut depth: usize = 1;
        while let Some(tok) = self.next() {
            if tok == open {
                depth += 1;
            } else if tok == close {
                depth -= 1;
                if depth == 0 {
                    return Some(());
                }
            }
        }
        None
    }

    fn consume_postfix(&mut self, mut expr: Expr) -> Option<Expr> {
        loop {
            match self.peek() {
                Some(Token::LParen) => {
                    self.consume_balanced(&Token::LParen, &Token::RParen)?;
                    expr = Expr::Unknown;
                }
                Some(Token::Other('[')) => {
                    self.consume_balanced(&Token::Other('['), &Token::Other(']'))?;
                    expr = Expr::Unknown;
                }
                Some(Token::Ident(suffix)) if suffix.starts_with('.') => {
                    self.next();
                    expr = Expr::Unknown;
                }
                _ => return Some(expr),
            }
        }
    }

    fn parse_or(&mut self) -> Option<Expr> {
        let mut lhs = self.parse_and()?;
        while self.peek() == Some(&Token::Or) {
            self.next();
            let rhs = self.parse_and()?;
            lhs = Expr::Or(Box::new(lhs), Box::new(rhs));
        }
        Some(lhs)
    }

    fn parse_and(&mut self) -> Option<Expr> {
        let mut lhs = self.parse_eq()?;
        while self.peek() == Some(&Token::And) {
            self.next();
            let rhs = self.parse_eq()?;
            lhs = Expr::And(Box::new(lhs), Box::new(rhs));
        }
        Some(lhs)
    }

    fn parse_eq(&mut self) -> Option<Expr> {
        let mut lhs = self.parse_rel()?;
        loop {
            let op = match self.peek() {
                Some(Token::Eq) => CmpOp::Eq,
                Some(Token::Ne) => CmpOp::Ne,
                _ => return Some(lhs),
            };
            self.next();
            let rhs = self.parse_rel()?;
            lhs = Expr::Cmp {
                lhs: Box::new(lhs),
                op,
                rhs: Box::new(rhs),
            };
        }
    }

    fn parse_rel(&mut self) -> Option<Expr> {
        let mut lhs = self.parse_unary()?;
        while self.peek() == Some(&Token::Rel) {
            self.next();
            let _rhs = self.parse_unary()?;
            lhs = Expr::Unknown;
        }
        Some(lhs)
    }

    fn parse_unary(&mut self) -> Option<Expr> {
        if self.peek() == Some(&Token::Bang) {
            self.next();
            let inner = self.parse_unary()?;
            return Some(Expr::Not(Box::new(inner)));
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Option<Expr> {
        let expr = match self.next()? {
            Token::LParen => {
                let inner = self.parse_or()?;
                if self.next() != Some(&Token::RParen) {
                    return None;
                }
                inner
            }
            Token::Str(value) => Expr::Str(value.clone()),
            Token::Ident(word) => {
                if self.peek() == Some(&Token::LParen) {
                    self.consume_balanced(&Token::LParen, &Token::RParen)?;
                    Expr::Unknown
                } else if word.eq_ignore_ascii_case("true") {
                    Expr::Bool(true)
                } else if word.eq_ignore_ascii_case("false")
                    || word.eq_ignore_ascii_case("null")
                    || word == "0"
                {
                    Expr::Bool(false)
                } else {
                    Expr::Prop(word.clone())
                }
            }
            _ => return None,
        };
        self.consume_postfix(expr)
    }
}

fn parse_expr(condition: &str) -> Option<Expr> {
    let cleaned = strip_expr_wrappers(condition);
    let tokens = lex_expr(cleaned)?;
    if tokens.is_empty() {
        return None;
    }
    let mut parser = ExprParser::new(&tokens);
    let expr = parser.parse_or()?;
    (parser.pos == tokens.len()).then_some(expr)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TriBool {
    True,
    False,
    Unknown,
}

impl TriBool {
    const fn from_bool(value: bool) -> Self {
        if value { Self::True } else { Self::False }
    }

    const fn not(self) -> Self {
        match self {
            Self::True => Self::False,
            Self::False => Self::True,
            Self::Unknown => Self::Unknown,
        }
    }

    const fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::False, _) | (_, Self::False) => Self::False,
            (Self::True, Self::True) => Self::True,
            _ => Self::Unknown,
        }
    }

    const fn or(self, other: Self) -> Self {
        match (self, other) {
            (Self::True, _) | (_, Self::True) => Self::True,
            (Self::False, Self::False) => Self::False,
            _ => Self::Unknown,
        }
    }
}

#[derive(Default, Clone, Copy)]
struct EvalCtx<'a> {
    event_name: Option<&'a str>,
    action: Option<&'a str>,
}

enum EvalVal<'a> {
    Str(&'a str),
    Bool(bool),
}

fn resolve_val<'a>(expr: &'a Expr, ctx: EvalCtx<'a>) -> Option<EvalVal<'a>> {
    match expr {
        Expr::Str(s) => Some(EvalVal::Str(s.as_str())),
        Expr::Bool(b) => Some(EvalVal::Bool(*b)),
        Expr::Prop(prop) if prop.eq_ignore_ascii_case("github.event_name") => {
            ctx.event_name.map(EvalVal::Str)
        }
        Expr::Prop(prop) if prop.eq_ignore_ascii_case("github.event.action") => {
            ctx.action.map(EvalVal::Str)
        }
        _ => None,
    }
}

fn eval_expr(expr: &Expr, ctx: EvalCtx<'_>) -> TriBool {
    match expr {
        Expr::Bool(b) => TriBool::from_bool(*b),
        Expr::Str(s) => TriBool::from_bool(!s.is_empty()),
        Expr::Prop(_) | Expr::Unknown => TriBool::Unknown,
        Expr::Not(inner) => eval_expr(inner, ctx).not(),
        Expr::And(lhs, rhs) => eval_expr(lhs, ctx).and(eval_expr(rhs, ctx)),
        Expr::Or(lhs, rhs) => eval_expr(lhs, ctx).or(eval_expr(rhs, ctx)),
        Expr::Cmp { lhs, op, rhs } => {
            let (Some(left), Some(right)) = (resolve_val(lhs, ctx), resolve_val(rhs, ctx)) else {
                return TriBool::Unknown;
            };
            let equal = match (left, right) {
                (EvalVal::Str(a), EvalVal::Str(b)) => a.eq_ignore_ascii_case(b),
                (EvalVal::Bool(a), EvalVal::Bool(b)) => a == b,
                _ => return TriBool::Unknown,
            };
            let result = match op {
                CmpOp::Eq => equal,
                CmpOp::Ne => !equal,
            };
            TriBool::from_bool(result)
        }
    }
}

pub(super) fn normalize_condition(condition: &str) -> String {
    strip_expr_wrappers(condition)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

pub(super) fn is_disabled_condition(condition: &str) -> bool {
    if strip_expr_wrappers(condition).is_empty() {
        return false;
    }
    let Some(expr) = parse_expr(condition) else {
        return false;
    };
    eval_expr(&expr, EvalCtx::default()) == TriBool::False
}

pub(super) fn skips_pull_request(condition: &str) -> bool {
    if strip_expr_wrappers(condition).is_empty() {
        return false;
    }
    let Some(expr) = parse_expr(condition) else {
        return false;
    };
    let ctx = EvalCtx {
        event_name: Some("pull_request"),
        action: None,
    };
    eval_expr(&expr, ctx) == TriBool::False
}

/// Returns `true` when an `if:` expression excludes any required PR review
/// action (`opened`, `ready_for_review`, `reopened`, `synchronize`).
pub(super) fn skips_review_action(condition: &str) -> bool {
    if strip_expr_wrappers(condition).is_empty() {
        return false;
    }
    let Some(expr) = parse_expr(condition) else {
        return true;
    };
    REQUIRED_REVIEW_ACTIONS.iter().any(|action| {
        let ctx = EvalCtx {
            event_name: Some("pull_request"),
            action: Some(action),
        };
        eval_expr(&expr, ctx) == TriBool::False
    })
}

/// Returns `true` when any `${{ ... }}` expression inside `group` references
/// the exact dotted property `target` (outside string literals, with exact
/// identifier boundaries so `github.ref` does not match `github.ref_type`).
pub(super) fn group_references_property(group: &str, target: &str) -> bool {
    let mut rest = group;
    while let Some(open) = rest.find("${{") {
        let after_open = rest.get(open + 3..).unwrap_or("");
        let Some(close) = after_open.find("}}") else {
            return false;
        };
        let expr_body = after_open.get(..close).unwrap_or("");
        if let Some(tokens) = lex_expr(expr_body)
            && tokens.iter().any(
                |token| matches!(token, Token::Ident(ident) if ident.eq_ignore_ascii_case(target)),
            )
        {
            return true;
        }
        rest = after_open.get(close + 2..).unwrap_or("");
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{
        flow_items, group_references_property, is_disabled_condition, parse_flow_mapping,
        skips_pull_request, skips_review_action,
    };

    #[test]
    fn flow_parsers_handle_escapes_nesting_and_malformed_inputs() {
        let pairs = parse_flow_mapping(
            "{ 'k''1': [a, 'b''c'], \"k\\\"2\": { nested: 1, other: \"x\\\"y\" }, }",
        )
        .expect("valid flow mapping");
        assert_eq!(pairs.len(), 2);
        assert_eq!(flow_items("['a, b', \"c\\\"d\"]"), vec!["a, b", "c\\\"d"]);
        assert!(parse_flow_mapping("{a: [1, 2}").is_none());
        assert!(parse_flow_mapping("{a: 'unterminated}").is_none());
        assert!(parse_flow_mapping("{a: \"unterminated}").is_none());
        assert!(parse_flow_mapping("{missing_colon}").is_none());
    }

    #[test]
    fn expr_grammar_handles_quotes_indexing_and_booleans() {
        assert!(is_disabled_condition("true == false"));
        assert!(!is_disabled_condition("true == true"));
        assert!(!is_disabled_condition("'non-empty'"));
        assert!(is_disabled_condition("''"));
        assert!(is_disabled_condition("\"\""));
        assert!(is_disabled_condition("null"));
        assert!(!is_disabled_condition(
            "fromJSON(needs.a.outputs.b)[0].flag"
        ));
        assert!(!is_disabled_condition(
            "github.event.inputs['it''s'] == \"a\\\"b\""
        ));
        assert!(skips_pull_request(
            "|- github.event_name == 'push' && github.event.inputs['x'] == 'y'"
        ));
        assert!(!skips_pull_request("unterminated 'string"));
        assert!(!skips_pull_request("unterminated \"string"));
        assert!(skips_review_action("unterminated 'string"));
        assert!(!group_references_property("${{ github.ref", "github.ref"));
    }
}

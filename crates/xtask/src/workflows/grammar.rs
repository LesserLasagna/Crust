//! Structured YAML flow-mapping, flow-sequence, and GitHub Actions expression
//! grammar helpers for `xtask::workflows`.

/// Required `pull_request` activity types for automated code review.
pub(super) const REQUIRED_REVIEW_ACTIONS: [&str; 4] =
    ["opened", "ready_for_review", "reopened", "synchronize"];

const MAX_PARSE_DEPTH: usize = 64;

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

/// Strips matching surrounding single or double quotes when there are no
/// unescaped interior quotes of the same kind.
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

/// Decodes a YAML scalar value, unescaping doubled apostrophes (`''` -> `'`)
/// inside single-quoted scalars and standard YAML 1.2 escapes inside
/// double-quoted scalars. Returns `None` on unsupported or malformed
/// double-quoted escapes so callers can fail closed.
pub(super) fn decode_yaml_scalar(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if let Some(inner) = trimmed
        .strip_prefix('\'')
        .and_then(|s| s.strip_suffix('\''))
        && !has_unescaped_single_quote(inner)
    {
        return Some(inner.replace("''", "'"));
    }
    if let Some(inner) = trimmed.strip_prefix('"').and_then(|s| s.strip_suffix('"'))
        && !has_unescaped_double_quote(inner)
    {
        return decode_double_quoted_escapes(inner);
    }
    Some(trimmed.to_owned())
}

fn read_hex_escape(chars: &mut std::str::Chars<'_>, digits: usize) -> Option<char> {
    let mut code: u32 = 0;
    for _ in 0..digits {
        let digit = chars.next()?.to_digit(16)?;
        code = code.checked_mul(16)?.checked_add(digit)?;
    }
    char::from_u32(code)
}

fn decode_single_yaml_escape(chars: &mut std::str::Chars<'_>) -> Option<char> {
    let decoded = match chars.next()? {
        '0' => '\0',
        'a' => '\x07',
        'b' => '\x08',
        't' | '\t' => '\t',
        'n' => '\n',
        'v' => '\x0B',
        'f' => '\x0C',
        'r' => '\r',
        'e' => '\x1B',
        ' ' => ' ',
        '"' => '"',
        '/' => '/',
        '\\' => '\\',
        'N' => '\u{0085}',
        '_' => '\u{00A0}',
        'L' => '\u{2028}',
        'P' => '\u{2029}',
        'x' => read_hex_escape(chars, 2)?,
        'u' => read_hex_escape(chars, 4)?,
        'U' => read_hex_escape(chars, 8)?,
        _ => return None,
    };
    Some(decoded)
}

fn decode_double_quoted_escapes(inner: &str) -> Option<String> {
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        out.push(decode_single_yaml_escape(&mut chars)?);
    }
    Some(out)
}

/// Splits a YAML flow sequence (`[a, b]`) into decoded, non-empty items using
/// the same stateful scanner and YAML escape handling as wrapped sequences.
pub(super) fn flow_items(chunk: &str) -> Vec<String> {
    let mut scanner = FlowSeqScanner::new();
    for (idx, line) in chunk.lines().enumerate() {
        if scanner.feed_line(idx + 1, line) {
            break;
        }
    }
    scanner.finish().into_iter().map(|(item, _)| item).collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScalarState {
    Start,
    Plain,
    SingleQuoted,
    DoubleQuoted,
    ClosedQuoted,
}

/// Incremental, quote-stateful YAML flow-sequence scanner preserving 1-based
/// item starting line numbers across wrapped lines and YAML escapes.
pub(super) struct FlowSeqScanner {
    out: Vec<(String, usize)>,
    scalar: ScalarState,
    started: bool,
    line_continued: bool,
    buf: String,
    item_line: Option<usize>,
}

impl FlowSeqScanner {
    /// Creates an empty flow-sequence scanner.
    pub(super) const fn new() -> Self {
        Self {
            out: Vec::new(),
            scalar: ScalarState::Start,
            started: false,
            line_continued: false,
            buf: String::new(),
            item_line: None,
        }
    }

    /// Flushes any trailing item and returns all parsed `(item, line_no)` pairs.
    pub(super) fn finish(mut self) -> Vec<(String, usize)> {
        self.flush();
        self.out
    }

    fn flush(&mut self) {
        let value = match self.scalar {
            ScalarState::SingleQuoted | ScalarState::DoubleQuoted | ScalarState::ClosedQuoted => {
                self.buf.as_str()
            }
            ScalarState::Start | ScalarState::Plain => self.buf.trim(),
        };
        if !value.is_empty()
            && let Some(line_no) = self.item_line
        {
            self.out.push((value.to_owned(), line_no));
        }
        self.buf.clear();
        self.item_line = None;
        self.scalar = ScalarState::Start;
    }

    fn push_next_char(&mut self, line: &str, i: &mut usize) {
        if let Some(ch) = line.get(*i..).and_then(|s| s.chars().next()) {
            self.buf.push(ch);
            *i += ch.len_utf8();
        } else {
            *i = line.len();
        }
    }

    fn step_quoted(&mut self, line: &str, i: &mut usize) -> bool {
        let bytes = line.as_bytes();
        let Some(&b) = bytes.get(*i) else {
            return false;
        };
        match self.scalar {
            ScalarState::Start | ScalarState::Plain | ScalarState::ClosedQuoted => false,
            ScalarState::SingleQuoted => {
                if b == b'\'' {
                    if bytes.get(*i + 1) == Some(&b'\'') {
                        self.buf.push('\'');
                        *i += 2;
                    } else {
                        self.scalar = ScalarState::ClosedQuoted;
                        *i += 1;
                    }
                } else {
                    self.push_next_char(line, i);
                }
                true
            }
            ScalarState::DoubleQuoted => {
                if b == b'\\' {
                    if *i + 1 >= bytes.len() {
                        self.line_continued = true;
                        *i = bytes.len();
                    } else if let Some(rest) = line.get(*i + 1..) {
                        let mut chars = rest.chars();
                        if let Some(decoded) = decode_single_yaml_escape(&mut chars) {
                            let consumed = rest.len().saturating_sub(chars.as_str().len());
                            self.buf.push(decoded);
                            *i += 1 + consumed;
                        } else {
                            *i += 1;
                            self.push_next_char(line, i);
                        }
                    } else {
                        *i = bytes.len();
                    }
                } else if b == b'"' {
                    self.scalar = ScalarState::ClosedQuoted;
                    *i += 1;
                } else {
                    self.push_next_char(line, i);
                }
                true
            }
        }
    }

    /// Feeds one line into the sequence scanner, returning `true` once the
    /// closing `]` is encountered outside quoted strings.
    pub(super) fn feed_line(&mut self, line_no: usize, raw_line: &str) -> bool {
        let in_quote = matches!(
            self.scalar,
            ScalarState::SingleQuoted | ScalarState::DoubleQuoted
        );
        let line = if self.line_continued {
            self.line_continued = false;
            raw_line.trim_start()
        } else {
            if in_quote && !self.buf.is_empty() && !self.buf.ends_with(' ') {
                self.buf.push(' ');
            }
            raw_line
        };
        let bytes = line.as_bytes();
        let mut i = 0;
        while let Some(&b) = bytes.get(i) {
            if !self.started {
                if b.is_ascii_whitespace() {
                    i += 1;
                    continue;
                }
                self.started = true;
                if b == b'[' {
                    self.scalar = ScalarState::Start;
                    i += 1;
                    continue;
                }
            }
            if self.step_quoted(line, &mut i) {
                continue;
            }
            match b {
                b',' | b']' => {
                    self.flush();
                    if b == b']' {
                        return true;
                    }
                    i += 1;
                }
                b'\'' if self.scalar == ScalarState::Start => {
                    self.scalar = ScalarState::SingleQuoted;
                    self.item_line.get_or_insert(line_no);
                    i += 1;
                }
                b'"' if self.scalar == ScalarState::Start => {
                    self.scalar = ScalarState::DoubleQuoted;
                    self.item_line.get_or_insert(line_no);
                    i += 1;
                }
                c if c.is_ascii_whitespace() => {
                    if self.scalar == ScalarState::Plain {
                        self.buf.push(' ');
                    }
                    i += 1;
                }
                _ => {
                    let Some(ch) = line.get(i..).and_then(|s| s.chars().next()) else {
                        break;
                    };
                    self.scalar = ScalarState::Plain;
                    self.item_line.get_or_insert(line_no);
                    self.buf.push(ch);
                    i += ch.len_utf8();
                }
            }
        }
        false
    }
}

/// Parses a (possibly multi-line) YAML flow sequence `[...]` while preserving
/// single- and double-quoted state across line wraps (including YAML `\` line
/// continuations) and retaining the 1-based starting line of each item.
#[cfg(test)]
pub(super) fn parse_flow_sequence_lines(chunks: &[(usize, &str)]) -> Vec<(String, usize)> {
    let mut scanner = FlowSeqScanner::new();
    for &(line_no, raw_line) in chunks {
        if scanner.feed_line(line_no, raw_line) {
            return scanner.out;
        }
    }
    scanner.finish()
}

/// Opens single- or double-quoted flow mode when `b` is a quote character at
/// the start of a YAML scalar.
pub(super) const fn try_open_flow_quote(
    b: u8,
    at_scalar_start: &mut bool,
    in_single: &mut bool,
    in_double: &mut bool,
) -> bool {
    if !*at_scalar_start {
        return false;
    }
    match b {
        b'\'' => {
            *in_single = true;
            *at_scalar_start = false;
            true
        }
        b'"' => {
            *in_double = true;
            *at_scalar_start = false;
            true
        }
        _ => false,
    }
}

/// Strips a YAML `#` comment (at line start or after whitespace) while
/// preserving `#` inside single- or double-quoted strings and keeping
/// apostrophes inside plain scalars (such as `a 'b # comment`) from opening
/// quoted mode.
pub(super) fn strip_yaml_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut in_single = false;
    let mut in_double = false;
    let mut at_scalar_start = true;
    let mut after_space = true;
    while let Some(&b) = bytes.get(i) {
        if advance_in_quotes(bytes, &mut i, &mut in_single, &mut in_double) {
            after_space = false;
            continue;
        }
        if try_open_flow_quote(b, &mut at_scalar_start, &mut in_single, &mut in_double) {
            after_space = false;
        } else {
            if b == b'#' && after_space {
                return line.get(..i).unwrap_or(line).trim_end();
            }
            if b.is_ascii_whitespace() {
                after_space = true;
            } else {
                after_space = false;
                at_scalar_start = matches!(b, b'[' | b'{' | b',' | b':')
                    || (b == b'-' && bytes.get(i + 1).is_none_or(u8::is_ascii_whitespace));
            }
        }
        i += 1;
    }
    line.trim_end()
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
/// `[]` / `{}` delimiters, returning `(byte_offset, trimmed_entry)` pairs.
/// Only treats quotes at valid scalar starts as quoted-string openers so
/// apostrophes inside plain scalars (such as `feature/team's-work` or `don't`)
/// remain plain text.
fn split_flow_top_level(input: &str) -> Option<Vec<(usize, &str)>> {
    let bytes = input.as_bytes();
    let mut parts = Vec::new();
    let mut start = 0;
    let mut i = 0;
    let mut in_single = false;
    let mut in_double = false;
    let mut at_scalar_start = true;
    let mut bracket_depth: usize = 0;
    let mut brace_depth: usize = 0;
    while let Some(&b) = bytes.get(i) {
        if advance_in_quotes(bytes, &mut i, &mut in_single, &mut in_double) {
            continue;
        }
        if !try_open_flow_quote(b, &mut at_scalar_start, &mut in_single, &mut in_double) {
            match b {
                b'[' => {
                    bracket_depth += 1;
                    at_scalar_start = true;
                }
                b']' => {
                    bracket_depth = bracket_depth.checked_sub(1)?;
                    at_scalar_start = false;
                }
                b'{' => {
                    brace_depth += 1;
                    at_scalar_start = true;
                }
                b'}' => {
                    brace_depth = brace_depth.checked_sub(1)?;
                    at_scalar_start = false;
                }
                b',' if bracket_depth == 0 && brace_depth == 0 => {
                    let slice = input.get(start..i)?;
                    let leading = slice.len() - slice.trim_start().len();
                    parts.push((start + leading, slice.trim()));
                    start = i + 1;
                    at_scalar_start = true;
                }
                b':' | b',' => at_scalar_start = true,
                c if c.is_ascii_whitespace() => {}
                _ => at_scalar_start = false,
            }
        }
        i += 1;
    }
    if in_single || in_double || bracket_depth != 0 || brace_depth != 0 {
        return None;
    }
    let slice = input.get(start..)?;
    let leading = slice.len() - slice.trim_start().len();
    parts.push((start + leading, slice.trim()));
    Some(parts)
}

/// Splits a single YAML flow-mapping entry (`key: value`, or YAML 1.2 implicit
/// empty-value `key`) at the first top-level colon outside quotes, decoding
/// the key scalar.
fn split_flow_entry(entry: &str) -> Option<(String, &str)> {
    let bytes = entry.as_bytes();
    let mut i = 0;
    let mut in_single = false;
    let mut in_double = false;
    let mut at_scalar_start = true;
    while let Some(&b) = bytes.get(i) {
        if advance_in_quotes(bytes, &mut i, &mut in_single, &mut in_double) {
            continue;
        }
        if !try_open_flow_quote(b, &mut at_scalar_start, &mut in_single, &mut in_double) {
            match b {
                b':' => {
                    let key = decode_yaml_scalar(entry.get(..i)?)?;
                    let value = entry.get(i + 1..)?.trim();
                    return (!key.is_empty()).then_some((key, value));
                }
                c if c.is_ascii_whitespace() => {}
                _ => at_scalar_start = false,
            }
        }
        i += 1;
    }
    if in_single || in_double || entry.starts_with(['[', '{']) {
        return None;
    }
    let key = decode_yaml_scalar(entry)?;
    (!key.is_empty()).then_some((key, ""))
}

/// Parses a YAML inline or multi-line flow mapping (`{k1: v1, k2: [a, b]}`)
/// into `(decoded_key, line_offset, raw_value)` tuples, where `line_offset` is
/// the number of `'\n'` bytes preceding the key inside `text`.
pub(super) fn parse_flow_mapping_with_lines(text: &str) -> Option<Vec<(String, usize, &str)>> {
    let inner = text.trim().strip_prefix('{')?.strip_suffix('}')?;
    let mut pairs = Vec::new();
    let mut prev_offset = 0;
    let mut line_offset = 0;
    for (offset, entry) in split_flow_top_level(inner)? {
        if entry.is_empty() {
            continue;
        }
        line_offset += inner
            .get(prev_offset..offset)?
            .bytes()
            .filter(|&b| b == b'\n')
            .count();
        prev_offset = offset;
        let (key, value) = split_flow_entry(entry)?;
        pairs.push((key, line_offset, value));
    }
    Some(pairs)
}

/// Parses a YAML inline flow mapping (`{k1: v1, k2: [a, b]}`) into decoded
/// keys and raw trimmed value slices.
pub(super) fn parse_flow_mapping(text: &str) -> Option<Vec<(String, &str)>> {
    Some(
        parse_flow_mapping_with_lines(text)?
            .into_iter()
            .map(|(key, _, value)| (key, value))
            .collect(),
    )
}

/// Finds the byte offset of the matching `}}` terminating an Actions
/// `${{ ... }}` interpolation while ignoring `}}` inside single- or
/// double-quoted string literals.
fn find_interpolation_end(after_open: &str) -> Option<usize> {
    let bytes = after_open.as_bytes();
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
            b'}' if bytes.get(i + 1) == Some(&b'}') => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}

/// Strips an optional leading YAML block-scalar indicator (`|`, `>`, with
/// optional chomping `-`/`+` and indentation digit `1..=9` in either order)
/// and an optional single outer `${{ ... }}` wrapper (respecting quoted `}}`).
fn strip_expr_wrappers(condition: &str) -> &str {
    let mut expr = condition.trim();
    if let Some(first) = expr.as_bytes().first()
        && matches!(first, b'|' | b'>')
    {
        let mut idx = 1;
        let mut saw_chomp = false;
        let mut saw_indent = false;
        while let Some(&b) = expr.as_bytes().get(idx) {
            if matches!(b, b'-' | b'+') && !saw_chomp {
                saw_chomp = true;
                idx += 1;
            } else if matches!(b, b'1'..=b'9') && !saw_indent {
                saw_indent = true;
                idx += 1;
            } else {
                break;
            }
        }
        if expr.as_bytes().get(idx).is_none_or(u8::is_ascii_whitespace) {
            expr = expr.get(idx..).unwrap_or("").trim();
        }
    }
    if let Some(after_open) = expr.strip_prefix("${{")
        && let Some(close) = find_interpolation_end(after_open)
        && close + 2 == after_open.len()
    {
        expr = after_open.get(..close).unwrap_or("").trim();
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
    Num(String),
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

/// Scans a GitHub Actions numeric literal (optional sign, integer/decimal,
/// optional `e`/`E` exponent with optional `+`/`-`, `0x` hex, or `0o` octal)
/// starting at `start`.
fn lex_number(input: &str, start: usize) -> Option<(String, usize)> {
    let bytes = input.as_bytes();
    let mut i = start;
    if matches!(bytes.get(i), Some(b'+' | b'-')) {
        i += 1;
    }
    if bytes.get(i) == Some(&b'0') && matches!(bytes.get(i + 1), Some(b'x' | b'X')) {
        i += 2;
        let hex_start = i;
        while bytes.get(i).copied().is_some_and(|c| c.is_ascii_hexdigit()) {
            i += 1;
        }
        return (i > hex_start)
            .then(|| Some((input.get(start..i)?.to_owned(), i)))
            .flatten();
    }
    if bytes.get(i) == Some(&b'0') && bytes.get(i + 1) == Some(&b'o') {
        i += 2;
        let oct_start = i;
        while bytes.get(i).copied().is_some_and(|c| c.is_ascii_digit()) {
            i += 1;
        }
        return (i > oct_start)
            .then(|| Some((input.get(start..i)?.to_owned(), i)))
            .flatten();
    }
    let digit_start = i;
    while bytes.get(i).copied().is_some_and(|c| c.is_ascii_digit()) {
        i += 1;
    }
    if bytes.get(i) == Some(&b'.')
        && bytes
            .get(i + 1)
            .copied()
            .is_some_and(|c| c.is_ascii_digit())
    {
        i += 1;
        while bytes.get(i).copied().is_some_and(|c| c.is_ascii_digit()) {
            i += 1;
        }
    }
    if i == digit_start {
        return None;
    }
    if matches!(bytes.get(i), Some(b'e' | b'E')) {
        let mut exp_i = i + 1;
        if matches!(bytes.get(exp_i), Some(b'+' | b'-')) {
            exp_i += 1;
        }
        let exp_digits = exp_i;
        while bytes
            .get(exp_i)
            .copied()
            .is_some_and(|c| c.is_ascii_digit())
        {
            exp_i += 1;
        }
        if exp_i > exp_digits {
            i = exp_i;
        }
    }
    Some((input.get(start..i)?.to_owned(), i))
}

/// Parses a 32-bit unsigned radix literal (`0x` / `0o`) using Actions runner
/// signed 32-bit two's-complement semantics (`0o37777777777` -> `-1.0`).
fn parse_radix_i32_as_f64(digits: &str, radix: u32) -> Option<f64> {
    if digits.is_empty() || !digits.chars().all(|ch| ch.is_digit(radix)) {
        return None;
    }
    let bits = u32::from_str_radix(digits, radix).ok()?;
    Some(f64::from(i32::from_ne_bytes(bits.to_ne_bytes())))
}

fn parse_actions_number(raw: &str) -> Option<f64> {
    if let Some(hex) = raw.strip_prefix("0x") {
        return parse_radix_i32_as_f64(hex, 16);
    }
    if let Some(oct) = raw.strip_prefix("0o") {
        return parse_radix_i32_as_f64(oct, 8);
    }
    if !raw
        .bytes()
        .all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.' | b'e' | b'E'))
    {
        return None;
    }
    raw.parse::<f64>().ok()
}

fn f64_equal(a: f64, b: f64) -> bool {
    a.partial_cmp(&b) == Some(std::cmp::Ordering::Equal)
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
            c if c.is_ascii_digit()
                || (matches!(c, b'+' | b'-')
                    && bytes
                        .get(i + 1)
                        .copied()
                        .is_some_and(|n| n.is_ascii_digit())) =>
            {
                let (num, next_i) = lex_number(input, i)?;
                tokens.push(Token::Num(num));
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
    Null,
    Num(f64),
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
    depth: usize,
}

impl<'a> ExprParser<'a> {
    const fn new(tokens: &'a [Token]) -> Self {
        Self {
            tokens,
            pos: 0,
            depth: 0,
        }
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
            if self.depth >= MAX_PARSE_DEPTH {
                return None;
            }
            self.depth += 1;
            self.next();
            let inner = self.parse_unary();
            self.depth -= 1;
            return Some(Expr::Not(Box::new(inner?)));
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Option<Expr> {
        let expr = match self.next()? {
            Token::LParen => {
                if self.depth >= MAX_PARSE_DEPTH {
                    return None;
                }
                self.depth += 1;
                let inner = self.parse_or();
                self.depth -= 1;
                let inner = inner?;
                if self.next() != Some(&Token::RParen) {
                    return None;
                }
                inner
            }
            Token::Str(value) => Expr::Str(value.clone()),
            Token::Num(raw) => Expr::Num(parse_actions_number(raw)?),
            Token::Ident(word) => {
                if word.eq_ignore_ascii_case("true") {
                    Expr::Bool(true)
                } else if word.eq_ignore_ascii_case("false") {
                    Expr::Bool(false)
                } else if word.eq_ignore_ascii_case("null") {
                    Expr::Null
                } else if word.eq_ignore_ascii_case("nan") {
                    Expr::Num(f64::NAN)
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
    action: Option<&'a str>,
}

enum EvalVal<'a> {
    Str(&'a str),
    Bool(bool),
    Num(f64),
    Null,
    Unknown(TriBool),
}

impl EvalVal<'_> {
    fn truthiness(&self) -> TriBool {
        match self {
            Self::Bool(b) => TriBool::from_bool(*b),
            Self::Null => TriBool::False,
            Self::Num(n) => TriBool::from_bool(*n != 0.0 && !n.is_nan()),
            Self::Str(s) => TriBool::from_bool(!s.is_empty()),
            Self::Unknown(tb) => *tb,
        }
    }

    fn to_actions_number(&self) -> Option<f64> {
        match self {
            Self::Null => Some(0.0),
            Self::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            Self::Num(n) => Some(*n),
            Self::Str(s) => {
                let trimmed = s.trim();
                if trimmed.is_empty() {
                    Some(0.0)
                } else {
                    Some(parse_actions_number(trimmed).unwrap_or(f64::NAN))
                }
            }
            Self::Unknown(_) => None,
        }
    }
}

/// Ordinal case-insensitive string equality matching Actions for ASCII and
/// unambiguous Unicode pairs; returns `None` when lowercase and uppercase
/// folding disagree (e.g. multi-char mappings like `ß`/`SS`) so callers stay
/// conservative.
fn actions_str_equal(a: &str, b: &str) -> Option<bool> {
    if a == b {
        return Some(true);
    }
    if a.is_ascii() && b.is_ascii() {
        return Some(a.eq_ignore_ascii_case(b));
    }
    let lower_eq = a.to_lowercase() == b.to_lowercase();
    let upper_eq = a.to_uppercase() == b.to_uppercase();
    (lower_eq == upper_eq).then_some(lower_eq)
}

fn actions_loose_equal(left: &EvalVal<'_>, right: &EvalVal<'_>) -> Option<bool> {
    match (left, right) {
        (EvalVal::Unknown(_), _) | (_, EvalVal::Unknown(_)) => None,
        (EvalVal::Str(a), EvalVal::Str(b)) => actions_str_equal(a, b),
        (EvalVal::Bool(a), EvalVal::Bool(b)) => Some(a == b),
        (EvalVal::Num(a), EvalVal::Num(b)) => Some(f64_equal(*a, *b)),
        (EvalVal::Null, EvalVal::Null) => Some(true),
        _ => Some(f64_equal(
            left.to_actions_number()?,
            right.to_actions_number()?,
        )),
    }
}

#[cfg(test)]
thread_local! {
    static EVAL_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Evaluates an expression to its runtime value (or `Unknown(truthiness)`) in
/// a single linear-time pass over the AST, visiting each node at most once.
fn eval_value<'a>(expr: &'a Expr, ctx: EvalCtx<'a>) -> EvalVal<'a> {
    #[cfg(test)]
    EVAL_VISITS.with(|v| v.set(v.get() + 1));
    match expr {
        Expr::Bool(b) => EvalVal::Bool(*b),
        Expr::Null => EvalVal::Null,
        Expr::Num(n) => EvalVal::Num(*n),
        Expr::Str(s) => EvalVal::Str(s.as_str()),
        Expr::Prop(prop) if prop.eq_ignore_ascii_case("github.event_name") => {
            EvalVal::Str("pull_request")
        }
        Expr::Prop(prop) if prop.eq_ignore_ascii_case("github.event.action") => ctx
            .action
            .map_or(EvalVal::Unknown(TriBool::Unknown), EvalVal::Str),
        Expr::Prop(_) | Expr::Unknown => EvalVal::Unknown(TriBool::Unknown),
        Expr::Not(inner) => match eval_value(inner, ctx).truthiness().not() {
            TriBool::True => EvalVal::Bool(true),
            TriBool::False => EvalVal::Bool(false),
            TriBool::Unknown => EvalVal::Unknown(TriBool::Unknown),
        },
        Expr::And(lhs, rhs) => {
            let left = eval_value(lhs, ctx);
            match left.truthiness() {
                TriBool::False => left,
                TriBool::True => eval_value(rhs, ctx),
                TriBool::Unknown => {
                    let right_tb = eval_value(rhs, ctx).truthiness();
                    EvalVal::Unknown(TriBool::Unknown.and(right_tb))
                }
            }
        }
        Expr::Or(lhs, rhs) => {
            let left = eval_value(lhs, ctx);
            match left.truthiness() {
                TriBool::True => left,
                TriBool::False => eval_value(rhs, ctx),
                TriBool::Unknown => {
                    let right_tb = eval_value(rhs, ctx).truthiness();
                    EvalVal::Unknown(TriBool::Unknown.or(right_tb))
                }
            }
        }
        Expr::Cmp { lhs, op, rhs } => {
            let left = eval_value(lhs, ctx);
            let right = eval_value(rhs, ctx);
            let Some(equal) = actions_loose_equal(&left, &right) else {
                return EvalVal::Unknown(TriBool::Unknown);
            };
            let result = match op {
                CmpOp::Eq => equal,
                CmpOp::Ne => !equal,
            };
            EvalVal::Bool(result)
        }
    }
}

fn eval_expr(expr: &Expr, ctx: EvalCtx<'_>) -> TriBool {
    eval_value(expr, ctx).truthiness()
}

/// Normalizes an Actions expression by removing `${{ ... }}` wrappers and
/// collapsing whitespace to lowercase for structural text inspection.
pub(super) fn normalize_condition(condition: &str) -> String {
    strip_expr_wrappers(condition)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

/// Returns `true` only when `condition` provably evaluates to `false` on a
/// `pull_request` event (so a checkout inside that job cannot run on PRs).
pub(super) fn skips_pull_request(condition: Option<&str>) -> bool {
    let Some(condition) = condition else {
        return false;
    };
    if strip_expr_wrappers(condition).is_empty() {
        return false;
    }
    let Some(expr) = parse_expr(condition) else {
        return false;
    };
    eval_expr(&expr, EvalCtx { action: None }) == TriBool::False
}

/// Returns `true` when an `if:` expression disables a reviewer, excludes
/// `pull_request`, excludes any required PR review action (`opened`,
/// `ready_for_review`, `reopened`, `synchronize`), or cannot be parsed.
pub(super) fn skips_review_action(condition: Option<&str>) -> bool {
    let Some(condition) = condition else {
        return true;
    };
    if strip_expr_wrappers(condition).is_empty() {
        return false;
    }
    let Some(expr) = parse_expr(condition) else {
        return true;
    };
    REQUIRED_REVIEW_ACTIONS.iter().any(|action| {
        eval_expr(
            &expr,
            EvalCtx {
                action: Some(action),
            },
        ) == TriBool::False
    })
}

/// Returns `true` when any `${{ ... }}` expression inside `group` references
/// the exact dotted property `target` (outside string literals, with exact
/// identifier boundaries so `github.ref` does not match `github.ref_type`).
pub(super) fn group_references_property(group: &str, target: &str) -> bool {
    let mut rest = group;
    while let Some(open) = rest.find("${{") {
        let after_open = rest.get(open + 3..).unwrap_or("");
        let Some(close) = find_interpolation_end(after_open) else {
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
        EVAL_VISITS, EvalCtx, TriBool, decode_yaml_scalar, eval_value, flow_items,
        group_references_property, parse_expr, parse_flow_mapping, parse_flow_sequence_lines,
        skips_pull_request, skips_review_action,
    };

    #[test]
    fn flow_parsers_handle_escapes_apostrophes_and_malformed_inputs() {
        let pairs = parse_flow_mapping(
            "{ 'k''1': [a, 'b''c'], \"k\\\"2\": { nested: 1, other: \"x\\\"y\" }, }",
        )
        .expect("valid flow mapping");
        assert_eq!(pairs.len(), 2);
        let plain_apostrophe =
            parse_flow_mapping("{ branches: [feature/team's-work], path: don't }")
                .expect("plain scalar apostrophe");
        assert_eq!(plain_apostrophe.len(), 2);
        assert_eq!(flow_items("['a, b', \"c\\\"d\"]"), vec!["a, b", "c\"d"]);
        assert_eq!(
            parse_flow_sequence_lines(&[(1, "[\"pu\\"), (2, "  sh\", pull_request_target]")]),
            vec![
                ("push".to_owned(), 1),
                ("pull_request_target".to_owned(), 2),
            ]
        );
        assert_eq!(
            decode_yaml_scalar("'github.event_name == ''pull_request'''").as_deref(),
            Some("github.event_name == 'pull_request'")
        );
        assert_eq!(
            decode_yaml_scalar("\"a\\\"b\\\\c\"").as_deref(),
            Some("a\"b\\c")
        );
        assert_eq!(
            decode_yaml_scalar("\"\\x31\\u0031\\U00000031\"").as_deref(),
            Some("111")
        );
        assert!(decode_yaml_scalar("\"\\q\"").is_none());
        assert_eq!(
            parse_flow_mapping("{ push, \"pull_request\\x5ftarget\" }").unwrap_or_default(),
            vec![
                ("push".to_owned(), ""),
                ("pull_request_target".to_owned(), ""),
            ]
        );
        assert!(parse_flow_mapping("{a: [1, 2}").is_none());
        assert!(parse_flow_mapping("{a: 'unterminated}").is_none());
        assert!(parse_flow_mapping("{a: \"unterminated}").is_none());
        assert!(parse_flow_mapping("{\"\\z\": 1}").is_none());
    }

    #[test]
    fn expr_grammar_handles_numbers_and_block_scalars() {
        for disabled in [
            "true == false",
            "1 == 2",
            "''",
            "\"\"",
            "null",
            "-0",
            "-0.0",
            "0x0",
            "NaN",
            "(github.event.action == 'opened') == true",
        ] {
            assert!(
                skips_review_action(Some(disabled)),
                "expected disabled: {disabled}"
            );
        }
        assert!(!skips_pull_request(Some("1 != 2")));
        assert!(skips_pull_request(Some("1 == 2")));
        assert!(!skips_pull_request(None));
        assert!(skips_review_action(None));
        for enabled in [
            "true == true",
            "1 != 2",
            "'non-empty'",
            "1",
            "0x1",
            "github.run_number >= 1e+3",
            ">2-\n  github.event_name == 'pull_request'",
            ">-2\n  github.event_name == 'pull_request'",
        ] {
            assert!(
                !skips_review_action(Some(enabled)),
                "expected enabled: {enabled}"
            );
        }
    }

    #[test]
    fn expr_grammar_handles_quoted_braces_indexing_and_depth_bounds() {
        assert!(!skips_review_action(Some(
            "${{ github.event_name == 'pull_request' && '}}' != '' }}"
        )));
        assert!(!skips_review_action(Some(
            "fromJSON(needs.a.outputs.b)[0].flag"
        )));
        assert!(!skips_review_action(Some(
            "github.event.inputs['it''s'] == \"a\\\"b\""
        )));
        assert!(skips_pull_request(Some(
            "|- github.event_name == 'push' && github.event.inputs['x'] == 'y'"
        )));
        assert!(!skips_pull_request(Some("unterminated 'string")));
        assert!(!skips_pull_request(Some("unterminated \"string")));
        assert!(skips_review_action(Some("unterminated 'string")));
        let deep = format!("{}true{}", "(".repeat(70), ")".repeat(70));
        assert!(skips_review_action(Some(&deep)));
        assert!(group_references_property(
            "${{ format('review-}}-{0}', github.ref) }}",
            "github.ref"
        ));
        assert!(!group_references_property("${{ github.ref", "github.ref"));

        // Nested logical comparisons visit each AST node once (linear, never 2^N).
        let mut nested = String::from("true == true");
        for _ in 0..50 {
            nested = format!("({nested} || true) == true");
        }
        let expr = parse_expr(&nested).expect("50-level nested guard parses within depth bound");
        EVAL_VISITS.with(|v| v.set(0));
        let result = eval_value(&expr, EvalCtx::default()).truthiness();
        let visits = EVAL_VISITS.with(std::cell::Cell::get);
        assert_eq!(result, TriBool::True);
        assert!(
            visits <= 250,
            "expected linear AST traversal (<= 250 visits), got {visits}"
        );

        // Ambiguous non-ASCII case folding stays conservative Unknown (never falsely skips PRs).
        assert!(!skips_pull_request(Some("'ß' == 'SS'")));
        assert!(!skips_pull_request(Some("'ß' != 'SS'")));
    }
}

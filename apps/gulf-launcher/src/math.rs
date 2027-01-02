//! Pure-Rust recursive-descent arithmetic parser and evaluator (zero extra crates).

const MAX_DEPTH: usize = 64;

/// Evaluates an arithmetic expression string if it contains at least one binary operator.
/// Returns `None` for bare numbers (e.g. `"42"`), invalid syntax, division/modulo by zero,
/// or non-finite results.
pub fn eval_math(input: &str) -> Option<String> {
    let normalized: String = input
        .chars()
        .map(|c| match c {
            '×' => '*',
            '÷' => '/',
            '−' => '-',
            other => other,
        })
        .collect();

    let trimmed = normalized.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Fast reject: expression must contain only math characters.
    if !trimmed.chars().all(|c| {
        c.is_ascii_digit()
            || c.is_ascii_whitespace()
            || matches!(c, '+' | '-' | '*' | '/' | '%' | '.' | '(' | ')')
    }) {
        return None;
    }

    let mut parser = Parser {
        bytes: trimmed.as_bytes(),
        pos: 0,
        depth: 0,
        has_binary_op: false,
    };

    let value = parser.parse_expr()?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() || !parser.has_binary_op || !value.is_finite() {
        return None;
    }

    Some(format_result(value))
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
    has_binary_op: bool,
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_expr(&mut self) -> Option<f64> {
        let mut left = self.parse_term()?;
        loop {
            self.skip_ws();
            let op = match self.peek() {
                Some(b'+') => b'+',
                Some(b'-') => b'-',
                _ => break,
            };
            self.pos += 1;
            self.has_binary_op = true;
            let right = self.parse_term()?;
            left = if op == b'+' {
                left + right
            } else {
                left - right
            };
            if !left.is_finite() {
                return None;
            }
        }
        Some(left)
    }

    fn parse_term(&mut self) -> Option<f64> {
        let mut left = self.parse_unary()?;
        loop {
            self.skip_ws();
            let op = match self.peek() {
                Some(b'*') => b'*',
                Some(b'/') => b'/',
                Some(b'%') => b'%',
                _ => break,
            };
            self.pos += 1;
            self.has_binary_op = true;
            let right = self.parse_unary()?;
            left = match op {
                b'*' => left * right,
                b'/' => {
                    if right == 0.0 {
                        return None;
                    }
                    left / right
                }
                b'%' => {
                    if right == 0.0 {
                        return None;
                    }
                    left % right
                }
                _ => unreachable!(),
            };
            if !left.is_finite() {
                return None;
            }
        }
        Some(left)
    }

    fn parse_unary(&mut self) -> Option<f64> {
        self.skip_ws();
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return None;
        }
        let result = match self.peek() {
            Some(b'+') => {
                self.pos += 1;
                self.parse_unary()
            }
            Some(b'-') => {
                self.pos += 1;
                self.parse_unary().map(|v| -v)
            }
            _ => self.parse_primary(),
        };
        self.depth -= 1;
        result
    }

    fn parse_primary(&mut self) -> Option<f64> {
        self.skip_ws();
        match self.peek() {
            Some(b'(') => {
                self.pos += 1;
                let value = self.parse_expr()?;
                self.skip_ws();
                if self.peek() != Some(b')') {
                    return None;
                }
                self.pos += 1;
                Some(value)
            }
            Some(b'0'..=b'9') | Some(b'.') => self.parse_number(),
            _ => None,
        }
    }

    fn parse_number(&mut self) -> Option<f64> {
        let start = self.pos;
        let mut seen_digit = false;
        let mut seen_dot = false;

        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                seen_digit = true;
                self.pos += 1;
            } else if b == b'.' && !seen_dot {
                seen_dot = true;
                self.pos += 1;
            } else {
                break;
            }
        }

        if !seen_digit {
            return None;
        }

        let slice = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
        let val = slice.parse::<f64>().ok()?;
        if val.is_finite() {
            Some(val)
        } else {
            None
        }
    }
}

fn format_result(mut val: f64) -> String {
    if val.abs() < 1e-12 {
        val = 0.0;
    }
    if (val - val.round()).abs() < 1e-10 && val.abs() < 1e15 {
        let rounded = val.round() as i64;
        return rounded.to_string();
    }
    let formatted = format!("{:.10}", val);
    let trimmed = formatted.trim_end_matches('0').trim_end_matches('.');
    if trimmed == "-0" || trimmed.is_empty() {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_basic_operations_and_precedence() {
        assert_eq!(eval_math("125 * 4"), Some("500".to_string()));
        assert_eq!(eval_math("(50 + 20) / 2"), Some("35".to_string()));
        assert_eq!(eval_math("2 + 3 * 4"), Some("14".to_string()));
        assert_eq!(eval_math("10 % 3"), Some("1".to_string()));
        assert_eq!(eval_math("10 - 24"), Some("-14".to_string()));
        assert_eq!(eval_math("6 × 7"), Some("42".to_string()));
        assert_eq!(eval_math("21 ÷ 3"), Some("7".to_string()));
    }

    #[test]
    fn evaluates_unary_and_decimals() {
        assert_eq!(eval_math("-5 + 12"), Some("7".to_string()));
        assert_eq!(eval_math("0.1 + 0.2"), Some("0.3".to_string()));
        assert_eq!(eval_math(".5 * 8"), Some("4".to_string()));
        assert_eq!(eval_math("-(3 + 4) * 2"), Some("-14".to_string()));
        assert_eq!(eval_math("7 / 2"), Some("3.5".to_string()));
        assert_eq!(eval_math("5 - 5"), Some("0".to_string()));
    }

    #[test]
    fn rejects_bare_numbers_zero_div_and_invalid_inputs() {
        assert_eq!(eval_math("42"), None);
        assert_eq!(eval_math("2026"), None);
        assert_eq!(eval_math("3.14"), None);
        assert_eq!(eval_math("(42)"), None);
        assert_eq!(eval_math("10 / 0"), None);
        assert_eq!(eval_math("10 % 0"), None);
        assert_eq!(eval_math("2 +"), None);
        assert_eq!(eval_math("(2 + 3"), None);
        assert_eq!(eval_math("wifi"), None);
        assert_eq!(eval_math("12 + abc"), None);
        assert_eq!(eval_math(""), None);
    }

    #[test]
    fn rejects_excessive_nesting() {
        let opens = "(".repeat(80);
        let closes = ")".repeat(80);
        let expr = format!("{}1+1{}", opens, closes);
        assert_eq!(eval_math(&expr), None);
    }
}

/// Safe, dependency-free arithmetic expression evaluator.
/// Supports +, -, *, /, %, ^ (right-associative power), unary +/-, and parentheses.

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    LParen,
    RParen,
}

fn tokenize(input: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        match c {
            '+' => {
                tokens.push(Token::Plus);
                i += 1;
            }
            '-' => {
                tokens.push(Token::Minus);
                i += 1;
            }
            '*' | '×' => {
                tokens.push(Token::Star);
                i += 1;
            }
            '/' | '÷' => {
                tokens.push(Token::Slash);
                i += 1;
            }
            '%' => {
                tokens.push(Token::Percent);
                i += 1;
            }
            '^' => {
                tokens.push(Token::Caret);
                i += 1;
            }
            '(' => {
                tokens.push(Token::LParen);
                i += 1;
            }
            ')' => {
                tokens.push(Token::RParen);
                i += 1;
            }
            '0'..='9' | '.' => {
                let start = i;
                let mut seen_dot = false;
                while i < chars.len() {
                    let ch = chars[i];
                    if ch.is_ascii_digit() {
                        i += 1;
                    } else if ch == '.' && !seen_dot {
                        seen_dot = true;
                        i += 1;
                    } else if ch == '_' || ch == ',' {
                        // Allow thousands separators like 1,000 or 1_000
                        i += 1;
                    } else {
                        break;
                    }
                }
                let raw: String = chars[start..i]
                    .iter()
                    .filter(|&&ch| ch != '_' && ch != ',')
                    .collect();
                let val = raw
                    .parse::<f64>()
                    .map_err(|_| format!("invalid number '{raw}'"))?;
                tokens.push(Token::Number(val));
            }
            _ => return Err(format!("unexpected character '{c}'")),
        }
    }

    if tokens.is_empty() {
        return Err("empty expression".into());
    }
    Ok(tokens)
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        if self.pos < self.tokens.len() {
            let tok = self.tokens[self.pos].clone();
            self.pos += 1;
            Some(tok)
        } else {
            None
        }
    }

    fn parse_expr(&mut self) -> Result<f64, String> {
        let mut lhs = self.parse_term()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Plus => {
                    self.next();
                    lhs += self.parse_term()?;
                }
                Token::Minus => {
                    self.next();
                    lhs -= self.parse_term()?;
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_term(&mut self) -> Result<f64, String> {
        let mut lhs = self.parse_power()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Star => {
                    self.next();
                    lhs *= self.parse_power()?;
                }
                Token::Slash => {
                    self.next();
                    let rhs = self.parse_power()?;
                    if rhs == 0.0 {
                        return Err("division by zero".into());
                    }
                    lhs /= rhs;
                }
                Token::Percent => {
                    self.next();
                    let rhs = self.parse_power()?;
                    if rhs == 0.0 {
                        return Err("modulo by zero".into());
                    }
                    lhs %= rhs;
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_power(&mut self) -> Result<f64, String> {
        let base = self.parse_unary()?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.next();
            let exp = self.parse_power()?;
            Ok(base.powf(exp))
        } else {
            Ok(base)
        }
    }

    fn parse_unary(&mut self) -> Result<f64, String> {
        match self.peek() {
            Some(Token::Plus) => {
                self.next();
                self.parse_unary()
            }
            Some(Token::Minus) => {
                self.next();
                Ok(-self.parse_unary()?)
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Result<f64, String> {
        match self.next() {
            Some(Token::Number(n)) => Ok(n),
            Some(Token::LParen) => {
                let val = self.parse_expr()?;
                match self.next() {
                    Some(Token::RParen) => Ok(val),
                    _ => Err("missing closing parenthesis".into()),
                }
            }
            other => Err(format!("unexpected token: {other:?}")),
        }
    }
}

pub fn eval_expression(input: &str) -> Result<f64, String> {
    let tokens = tokenize(input)?;
    let mut parser = Parser { tokens, pos: 0 };
    let value = parser.parse_expr()?;
    if parser.pos != parser.tokens.len() {
        return Err("unexpected trailing tokens".into());
    }
    if !value.is_finite() {
        return Err("result is not finite".into());
    }
    Ok(value)
}

pub fn format_number(val: f64) -> String {
    if (val.fract()).abs() < 1e-10 && val.abs() < 1e15 {
        format!("{}", val.round() as i64)
    } else {
        let s = format!("{val:.6}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// Evaluates clipboard text only if it clearly looks like an arithmetic expression
/// (contains at least one binary operator, isn't a plain number or ISO date, and is short).
pub fn try_eval_clipboard_math(input: &str) -> Option<(String, String)> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.len() > 80 || trimmed.contains('\n') {
        return None;
    }

    // Reject ISO dates like 2026-11-24 or phone numbers like 555-123-4567
    let dash_parts: Vec<&str> = trimmed.split('-').collect();
    if dash_parts.len() == 3
        && dash_parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
    {
        return None;
    }

    let tokens = tokenize(trimmed).ok()?;
    let has_operator = tokens.iter().any(|t| {
        matches!(
            t,
            Token::Plus | Token::Minus | Token::Star | Token::Slash | Token::Percent | Token::Caret
        )
    });
    let num_count = tokens
        .iter()
        .filter(|t| matches!(t, Token::Number(_)))
        .count();

    if !has_operator || num_count < 2 {
        return None;
    }

    let val = eval_expression(trimmed).ok()?;
    Some((trimmed.to_string(), format_number(val)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_basic_and_nested_math() {
        assert_eq!(eval_expression("1920 / 16 * 9").unwrap(), 1080.0);
        assert_eq!(eval_expression("(120 + 30) * 2").unwrap(), 300.0);
        assert_eq!(eval_expression("2 ^ 3 ^ 2").unwrap(), 512.0);
        assert_eq!(eval_expression("-5 + 12.5").unwrap(), 7.5);
        assert!(eval_expression("10 / 0").is_err());
    }

    #[test]
    fn formats_clean_numbers() {
        assert_eq!(format_number(300.0), "300");
        assert_eq!(format_number(12.34567), "12.34567");
        assert_eq!(format_number(2.500000), "2.5");
    }

    #[test]
    fn clipboard_math_ignores_plain_numbers_and_dates() {
        assert!(try_eval_clipboard_math("42").is_none());
        assert!(try_eval_clipboard_math("2026-11-24").is_none());
        assert_eq!(
            try_eval_clipboard_math("(120 + 30) * 2"),
            Some(("(120 + 30) * 2".into(), "300".into()))
        );
    }
}

//! The decimal numbers of `dc.s`, `dc.d`, `dc.x` and `fequ`, probed against
//! vasmm68k_mot 2.0f.
//!
//! vasm computes them in the widest type its C compiler has, which on Apple
//! silicon is a 64-bit double and on a PC an 80-bit one. Asm198x always uses a
//! double, so it writes what vasm writes on Apple silicon.

use crate::engine::AsmError;

/// The format a value is written in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FloatSize {
    /// `.s`, four bytes.
    Single,
    /// `.d`, eight.
    Double,
    /// `.x`, the 68881's twelve.
    Extended,
}

impl FloatSize {
    pub(super) fn bytes(self) -> usize {
        match self {
            FloatSize::Single => 4,
            FloatSize::Double => 8,
            FloatSize::Extended => 12,
        }
    }

    /// The format a directive's size suffix names.
    pub(super) fn named(suffix: &str) -> Option<Self> {
        match suffix {
            "s" => Some(FloatSize::Single),
            "d" => Some(FloatSize::Double),
            "x" => Some(FloatSize::Extended),
            _ => None,
        }
    }
}

/// An expression in one of these directives.
#[derive(Clone)]
pub(super) enum FloatExpr {
    Value(Value),
    Name(String),
    Neg(Box<FloatExpr>),
    Op(char, Box<FloatExpr>, Box<FloatExpr>),
}

/// What an expression is worth.
#[derive(Clone, Copy)]
pub(super) enum Value {
    /// A number written in hexadecimal, binary or octal, or an integer symbol.
    /// On its own it is the field's bits and not a quantity.
    Bits(i128),
    /// A decimal number, and whether a double holds it exactly.
    Decimal(f64, bool),
}

impl Value {
    fn decimal(self) -> (f64, bool) {
        match self {
            Value::Bits(v) => (v as f64, v.unsigned_abs() <= 1 << 53),
            Value::Decimal(v, exact) => (v, exact),
        }
    }
}

impl FloatExpr {
    /// The expression `text` starts with, and whether there is more: vasm stops
    /// at what it can't read, with a warning.
    ///
    /// # Errors
    /// Text that does not start with a decimal number, a name or `+ - * /`
    /// between them.
    pub(super) fn parse(text: &str, line: usize) -> Result<(Self, bool), AsmError> {
        let mut parser = Parser {
            rest: text.trim(),
            line,
            integers: false,
        };
        let expr = parser.sum()?;
        if parser
            .rest
            .starts_with(['/', '<', '>', '=', '!', '&', '|', '^', '~', '%'])
        {
            return Err(AsmError::new(
                line,
                "cannot evaluate floating point expression",
            ));
        }
        Ok((expr, !parser.rest.is_empty()))
    }

    /// Replace each name `value` knows.
    pub(super) fn bind(&mut self, value: &impl Fn(&str) -> Option<i64>) {
        match self {
            FloatExpr::Value(_) => {}
            FloatExpr::Name(name) => {
                if let Some(v) = value(name) {
                    *self = FloatExpr::Value(Value::Bits(i128::from(v)));
                }
            }
            FloatExpr::Neg(e) => e.bind(value),
            FloatExpr::Op(_, l, r) => {
                l.bind(value);
                r.bind(value);
            }
        }
    }

    /// Put `scope` in front of each local name.
    pub(super) fn qualify(&mut self, scope: &str) {
        match self {
            FloatExpr::Value(_) => {}
            FloatExpr::Name(name) => {
                if name.starts_with('.') {
                    *name = format!("{scope}{name}");
                }
            }
            FloatExpr::Neg(e) => e.qualify(scope),
            FloatExpr::Op(_, l, r) => {
                l.qualify(scope);
                r.qualify(scope);
            }
        }
    }

    /// # Errors
    /// A name with no value, or a division by zero.
    pub(super) fn eval<'a>(
        &'a self,
        named: &impl Fn(&str) -> Option<&'a FloatExpr>,
        line: usize,
    ) -> Result<Value, AsmError> {
        self.eval_at(named, line, 0)
    }

    fn eval_at<'a>(
        &'a self,
        named: &impl Fn(&str) -> Option<&'a FloatExpr>,
        line: usize,
        depth: u32,
    ) -> Result<Value, AsmError> {
        match self {
            FloatExpr::Value(v) => Ok(*v),
            FloatExpr::Name(name) => match named(name) {
                Some(e) if depth < super::resolve::EQU_DEPTH => e.eval_at(named, line, depth + 1),
                Some(_) => Err(AsmError::new(
                    line,
                    format!("`{name}` is defined by itself"),
                )),
                None => Err(AsmError::new(
                    line,
                    format!(
                        "`{name}` has no value asm198x can use here: it takes numbers and the \
                         names `equ`, `set` and `fequ` give them"
                    ),
                )),
            },
            FloatExpr::Neg(e) => Ok(match e.eval_at(named, line, depth)? {
                Value::Bits(v) => Value::Bits(-v),
                Value::Decimal(v, exact) => Value::Decimal(-v, exact),
            }),
            FloatExpr::Op(op, l, r) => apply(
                *op,
                l.eval_at(named, line, depth)?,
                r.eval_at(named, line, depth)?,
                line,
            ),
        }
    }
}

fn apply(op: char, l: Value, r: Value, line: usize) -> Result<Value, AsmError> {
    if let (Value::Bits(l), Value::Bits(r)) = (l, r) {
        return match op {
            '+' => l.checked_add(r),
            '-' => l.checked_sub(r),
            '*' => l.checked_mul(r),
            _ if r == 0 => return Err(AsmError::new(line, "division by zero")),
            _ => l.checked_div(r),
        }
        .map(Value::Bits)
        .ok_or_else(|| AsmError::new(line, "arithmetic overflow"));
    }
    let ((l, l_exact), (r, r_exact)) = (l.decimal(), r.decimal());
    // Whether rounding changed the result, from what it leaves behind.
    let (v, exact) = match op {
        '+' | '-' => {
            let r = if op == '-' { -r } else { r };
            let v = l + r;
            let kept = v - l;
            (v, (l - (v - kept)) + (r - kept) == 0.0)
        }
        '*' => (l * r, l.mul_add(r, -(l * r)) == 0.0),
        _ if r == 0.0 => return Err(AsmError::new(line, "division by zero")),
        _ => (l / r, (l / r).mul_add(r, -l) == 0.0),
    };
    Ok(Value::Decimal(v, exact && l_exact && r_exact))
}

/// Write `value`, big-endian, and say what a reader should be warned about.
///
/// # Errors
/// A bit pattern too long for the field.
pub(super) fn write(
    out: &mut Vec<u8>,
    value: Value,
    size: FloatSize,
    line: usize,
) -> Result<Option<&'static str>, AsmError> {
    let (v, exact) = match value {
        Value::Bits(v) => {
            let bits = size.bytes() * 8;
            if !(-(1i128 << (bits - 1))..1i128 << bits).contains(&v) {
                return Err(AsmError::new(
                    line,
                    format!("value does not fit in {bits} bits"),
                ));
            }
            out.extend_from_slice(&v.to_be_bytes()[16 - size.bytes()..]);
            return Ok(None);
        }
        Value::Decimal(v, exact) => (v, exact),
    };
    match size {
        FloatSize::Single => out.extend_from_slice(&(v as f32).to_be_bytes()),
        FloatSize::Double => out.extend_from_slice(&v.to_be_bytes()),
        FloatSize::Extended => {
            let bits = v.to_bits();
            let sign = (bits >> 48) as u16 & 0x8000;
            let exponent = (bits >> 52) as u16 & 0x7ff;
            let (top, mantissa) = if v == 0.0 {
                (sign, 0)
            } else {
                // vasm moves the fields across as they stand, so a number too
                // small or too big for a normal double comes out wrong.
                (sign | (exponent + 0x3c00), 1 << 63 | bits << 11)
            };
            out.extend_from_slice(&top.to_be_bytes());
            out.extend_from_slice(&[0, 0]);
            out.extend_from_slice(&mantissa.to_be_bytes());
            if v != 0.0 && !v.is_normal() {
                return Ok(Some(
                    "vasm writes the wrong number here: this one is outside the range of a \
                     double, so give `dc.x` its 24 hexadecimal digits instead",
                ));
            }
            if !exact {
                return Ok(Some(
                    "asm198x works in 53 bits, as vasm does on Apple silicon, so the last 11 bits of \
                     this number are zero; write its 24 hexadecimal digits to set all 64",
                ));
            }
        }
    }
    Ok(None)
}

struct Parser<'a> {
    rest: &'a str,
    line: usize,
    /// Whether a number in another base has been read. vasm reads whole
    /// decimal numbers after one as integers too.
    integers: bool,
}

impl<'a> Parser<'a> {
    fn sum(&mut self) -> Result<FloatExpr, AsmError> {
        let mut left = self.product()?;
        while let Some(op) = self.take(&['+', '-']) {
            left = FloatExpr::Op(op, Box::new(left), Box::new(self.product()?));
        }
        Ok(left)
    }

    fn product(&mut self) -> Result<FloatExpr, AsmError> {
        let mut left = self.signed()?;
        while let Some(op) = self.take(&['*', '/']) {
            left = FloatExpr::Op(op, Box::new(left), Box::new(self.signed()?));
        }
        Ok(left)
    }

    fn signed(&mut self) -> Result<FloatExpr, AsmError> {
        Ok(match self.take(&['+', '-']) {
            Some('-') => FloatExpr::Neg(Box::new(self.primary()?)),
            _ => self.primary()?,
        })
    }

    fn primary(&mut self) -> Result<FloatExpr, AsmError> {
        if self.take(&['(']).is_some() {
            let inner = self.sum()?;
            return match self.take(&[')']) {
                Some(_) => Ok(inner),
                None => Err(AsmError::new(self.line, "missing `)`")),
            };
        }
        let base = match self.rest.chars().next() {
            Some('$') => 16,
            Some('%') => 2,
            Some('@') => 8,
            Some(c) if c.is_ascii_digit() => return self.decimal(),
            Some(quote @ ('\'' | '"')) => return self.characters(quote),
            _ => {
                let name = super::leading_name(self.rest)
                    .ok_or_else(|| AsmError::new(self.line, "number or identifier expected"))?;
                self.rest = &self.rest[name.len()..];
                return Ok(FloatExpr::Name(name.to_string()));
            }
        };
        self.rest = &self.rest[1..];
        let digits = self.run(|c| c.is_ascii_alphanumeric() || c == '_');
        self.integers = true;
        i128::from_str_radix(digits, base)
            .map(|v| FloatExpr::Value(Value::Bits(v)))
            .map_err(|_| AsmError::new(self.line, format!("invalid number `{digits}`")))
    }

    /// Up to four characters, which are a field's last bytes.
    fn characters(&mut self, quote: char) -> Result<FloatExpr, AsmError> {
        let (text, rest) = self.rest[1..]
            .split_once(quote)
            .filter(|(text, _)| (1..=4).contains(&text.len()) && !text.contains('\\'))
            .ok_or_else(|| AsmError::new(self.line, "expected one to four characters"))?;
        self.rest = rest;
        let bits = text.bytes().fold(0, |v, c| v << 8 | i128::from(c));
        Ok(FloatExpr::Value(Value::Bits(bits)))
    }

    fn decimal(&mut self) -> Result<FloatExpr, AsmError> {
        let whole = self.rest;
        let is_digit = |c: char| c.is_ascii_digit();
        // The C library reads hexadecimal too, but as a number, not as bits.
        if let Some(rest) = whole.strip_prefix("0x").or(whole.strip_prefix("0X"))
            && rest.starts_with(|c: char| c.is_ascii_hexdigit())
        {
            self.rest = rest;
            let digits = self.run(|c| c.is_ascii_hexdigit());
            return i128::from_str_radix(digits, 16)
                .map(|v| {
                    let (value, exact) = Value::Bits(v).decimal();
                    FloatExpr::Value(Value::Decimal(value, exact))
                })
                .map_err(|_| AsmError::new(self.line, format!("invalid number `{digits}`")));
        }
        let integer = self.run(is_digit);
        let mut fraction = "";
        let mut exponent = "0";
        if let Some(rest) = self.rest.strip_prefix('.') {
            self.rest = rest;
            fraction = self.run(is_digit);
        }
        if let Some(rest) = self.rest.strip_prefix(['e', 'E']) {
            let sign = usize::from(rest.starts_with(['+', '-']));
            if rest[sign..].starts_with(is_digit) {
                self.rest = &rest[sign..];
                let digits = self.run(is_digit);
                exponent = &rest[..sign + digits.len()];
            }
        }
        let text = &whole[..whole.len() - self.rest.len()];
        let invalid = || AsmError::new(self.line, format!("invalid decimal number `{text}`"));
        if self.integers && text.len() == integer.len() {
            return integer
                .parse()
                .map(|v| FloatExpr::Value(Value::Bits(v)))
                .map_err(|_| invalid());
        }
        self.integers = false;
        let value: f64 = text.parse().map_err(|_| invalid())?;
        let exact = is_exact(value, integer, fraction, exponent);
        Ok(FloatExpr::Value(Value::Decimal(value, exact)))
    }

    fn take(&mut self, any: &[char]) -> Option<char> {
        let c = self.rest.chars().next().filter(|c| any.contains(c))?;
        self.rest = &self.rest[1..];
        Some(c)
    }

    fn run(&mut self, accept: impl Fn(char) -> bool) -> &'a str {
        let end = self.rest.find(|c| !accept(c)).unwrap_or(self.rest.len());
        let (run, rest) = self.rest.split_at(end);
        self.rest = rest;
        run
    }
}

/// Whether `value` is the decimal number written and not only the nearest to
/// it. Rust prints a double exactly when asked for enough digits: none has
/// more than 767 significant ones.
fn is_exact(value: f64, integer: &str, fraction: &str, exponent: &str) -> bool {
    let normal = |digits: &str, exponent: i64| {
        let digits = digits.trim_start_matches('0');
        let short = digits.trim_end_matches('0');
        let exponent = exponent + (digits.len() - short.len()) as i64;
        (
            short.to_string(),
            if short.is_empty() { 0 } else { exponent },
        )
    };
    let printed = format!("{value:.766e}");
    let Some((digits, printed_exponent)) = printed.split_once('e') else {
        return false;
    };
    let (Ok(exponent), Ok(printed_exponent)) =
        (exponent.parse::<i64>(), printed_exponent.parse::<i64>())
    else {
        return false;
    };
    normal(
        &format!("{integer}{fraction}"),
        exponent.saturating_sub(fraction.len() as i64),
    ) == normal(&digits.replace('.', ""), printed_exponent - 766)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_literal_a_double_holds_is_told_from_one_it_rounds() {
        for (integer, fraction, exponent, exact) in [
            ("1", "5", "0", true),
            ("0", "1", "0", false),
            ("0", "0", "0", true),
            ("1000", "", "-3", true),
            ("9007199254740993", "", "0", false),
            ("1", "", "22", true),
            ("1", "", "23", false),
            ("1", "", "400", false),
        ] {
            let value = format!("{integer}.{fraction}e{exponent}")
                .parse()
                .expect("a number");
            assert_eq!(
                is_exact(value, integer, fraction, exponent),
                exact,
                "{integer}.{fraction}e{exponent}"
            );
        }
    }
}

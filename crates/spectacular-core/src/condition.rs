use crate::z80::{flag, Regs};
use std::{error::Error, fmt};

/// Maximum UTF-8 byte length of a condition.
pub const MAX_EXPRESSION_LENGTH: usize = 512;
/// Maximum number of lexical tokens, including the end marker.
pub const MAX_TOKEN_COUNT: usize = 128;
/// Maximum nested parentheses or NOT operators.
pub const MAX_NESTING_DEPTH: usize = 32;

/// A parsed, bounded debugger condition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Condition {
    expression: String,
    root: Expression,
}

impl Condition {
    /// Parses a debugger condition using the documented register and boolean grammar.
    pub fn parse(expression: &str) -> Result<Self, ConditionError> {
        if expression.len() > MAX_EXPRESSION_LENGTH {
            return Err(ConditionError::ExpressionTooLong);
        }
        if expression.trim().is_empty() {
            return Err(ConditionError::Empty);
        }

        let tokens = tokenize(expression)?;
        let mut parser = Parser { tokens, index: 0 };
        let root = parser.parse_or(0)?;
        if !matches!(parser.peek().kind, TokenKind::End) {
            return Err(parser.unexpected("end of expression"));
        }

        Ok(Self {
            expression: expression.to_owned(),
            root,
        })
    }

    /// Returns the original condition text.
    pub fn as_str(&self) -> &str {
        &self.expression
    }

    /// Evaluates the condition using register state and side-effect-free memory reads.
    pub fn evaluate(&self, regs: &Regs, mut peek: impl FnMut(u16) -> u8) -> bool {
        self.root.evaluate(regs, &mut peek)
    }
}

/// A condition parsing error with a bounded source position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConditionError {
    /// The condition contains only whitespace.
    Empty,
    /// The condition exceeds [`MAX_EXPRESSION_LENGTH`].
    ExpressionTooLong,
    /// The condition contains more than [`MAX_TOKEN_COUNT`] tokens.
    TooManyTokens,
    /// A numeric literal is malformed.
    InvalidNumber { position: usize },
    /// A numeric literal exceeds the 16-bit condition value range.
    NumberOutOfRange { position: usize },
    /// A character is not part of the supported grammar.
    InvalidToken { position: usize },
    /// A register or flag name is unknown.
    UnknownName { position: usize, name: String },
    /// The parser found a token other than the expected one.
    UnexpectedToken {
        position: usize,
        expected: &'static str,
    },
    /// Parentheses or NOT operators exceed the nesting limit.
    NestingTooDeep,
}

impl fmt::Display for ConditionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => formatter.write_str("condition cannot be empty"),
            Self::ExpressionTooLong => write!(
                formatter,
                "condition exceeds the {MAX_EXPRESSION_LENGTH}-byte limit"
            ),
            Self::TooManyTokens => write!(
                formatter,
                "condition exceeds the {MAX_TOKEN_COUNT}-token limit"
            ),
            Self::InvalidNumber { position } => {
                write!(formatter, "invalid number at byte {position}")
            }
            Self::NumberOutOfRange { position } => {
                write!(formatter, "number exceeds 16 bits at byte {position}")
            }
            Self::InvalidToken { position } => {
                write!(formatter, "invalid token at byte {position}")
            }
            Self::UnknownName { position, name } => {
                write!(
                    formatter,
                    "unknown register or flag '{name}' at byte {position}"
                )
            }
            Self::UnexpectedToken { position, expected } => write!(
                formatter,
                "expected {expected} at byte {position} in condition"
            ),
            Self::NestingTooDeep => write!(
                formatter,
                "condition nesting exceeds the {MAX_NESTING_DEPTH}-level limit"
            ),
        }
    }
}

impl Error for ConditionError {}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Expression {
    Truthy(Operand),
    Compare(Operand, Comparison, Operand),
    Not(Box<Self>),
    And(Box<Self>, Box<Self>),
    Or(Box<Self>, Box<Self>),
}

impl Expression {
    fn evaluate(&self, regs: &Regs, peek: &mut impl FnMut(u16) -> u8) -> bool {
        match self {
            Self::Truthy(operand) => operand.value(regs, peek) != 0,
            Self::Compare(left, comparison, right) => {
                let left = left.value(regs, peek);
                let right = right.value(regs, peek);
                match comparison {
                    Comparison::Equal => left == right,
                    Comparison::NotEqual => left != right,
                    Comparison::Less => left < right,
                    Comparison::LessEqual => left <= right,
                    Comparison::Greater => left > right,
                    Comparison::GreaterEqual => left >= right,
                }
            }
            Self::Not(expression) => !expression.evaluate(regs, peek),
            Self::And(left, right) => left.evaluate(regs, peek) && right.evaluate(regs, peek),
            Self::Or(left, right) => left.evaluate(regs, peek) || right.evaluate(regs, peek),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Comparison {
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Operand {
    Literal(u16),
    Register(Register),
    Flag(u8),
    Memory(Box<Self>),
}

impl Operand {
    fn value(&self, regs: &Regs, peek: &mut impl FnMut(u16) -> u8) -> u16 {
        match self {
            Self::Literal(value) => *value,
            Self::Register(register) => register.value(regs),
            Self::Flag(mask) => u16::from(regs.af as u8 & mask != 0),
            Self::Memory(address) => {
                let address = address.value(regs, peek);
                u16::from(peek(address))
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Register {
    A,
    F,
    B,
    C,
    D,
    E,
    H,
    L,
    Af,
    Bc,
    De,
    Hl,
    AfShadow,
    BcShadow,
    DeShadow,
    HlShadow,
    Ix,
    Iy,
    Sp,
    Pc,
    I,
    R,
    P,
    Wz,
    Im,
    Q,
    Iff1,
    Iff2,
    Halted,
    EiPending,
}

impl Register {
    fn parse(name: &str) -> Option<Self> {
        Some(match name.to_ascii_uppercase().as_str() {
            "A" => Self::A,
            "F" => Self::F,
            "B" => Self::B,
            "C" => Self::C,
            "D" => Self::D,
            "E" => Self::E,
            "H" => Self::H,
            "L" => Self::L,
            "AF" => Self::Af,
            "BC" => Self::Bc,
            "DE" => Self::De,
            "HL" => Self::Hl,
            "AF'" => Self::AfShadow,
            "BC'" => Self::BcShadow,
            "DE'" => Self::DeShadow,
            "HL'" => Self::HlShadow,
            "IX" => Self::Ix,
            "IY" => Self::Iy,
            "SP" => Self::Sp,
            "PC" => Self::Pc,
            "I" => Self::I,
            "R" => Self::R,
            "P" => Self::P,
            "WZ" => Self::Wz,
            "IM" => Self::Im,
            "Q" => Self::Q,
            "IFF1" => Self::Iff1,
            "IFF2" => Self::Iff2,
            "HALTED" => Self::Halted,
            "EI_PENDING" => Self::EiPending,
            _ => return None,
        })
    }

    fn value(self, regs: &Regs) -> u16 {
        match self {
            Self::A => regs.af >> 8,
            Self::F => regs.af & 0x00FF,
            Self::B => regs.bc >> 8,
            Self::C => regs.bc & 0x00FF,
            Self::D => regs.de >> 8,
            Self::E => regs.de & 0x00FF,
            Self::H => regs.hl >> 8,
            Self::L => regs.hl & 0x00FF,
            Self::Af => regs.af,
            Self::Bc => regs.bc,
            Self::De => regs.de,
            Self::Hl => regs.hl,
            Self::AfShadow => regs.af_,
            Self::BcShadow => regs.bc_,
            Self::DeShadow => regs.de_,
            Self::HlShadow => regs.hl_,
            Self::Ix => regs.ix,
            Self::Iy => regs.iy,
            Self::Sp => regs.sp,
            Self::Pc => regs.pc,
            Self::I => u16::from(regs.i),
            Self::R => u16::from(regs.r),
            Self::P => u16::from(regs.p),
            Self::Wz => regs.wz,
            Self::Im => u16::from(regs.im),
            Self::Q => u16::from(regs.q),
            Self::Iff1 => u16::from(regs.iff1),
            Self::Iff2 => u16::from(regs.iff2),
            Self::Halted => u16::from(regs.halted),
            Self::EiPending => u16::from(regs.ei_pending),
        }
    }
}

fn parse_operand_name(name: &str, position: usize) -> Result<Operand, ConditionError> {
    if let Some((prefix, flag_name)) = name.split_once('.') {
        if prefix.eq_ignore_ascii_case("flag") {
            let mask = match flag_name.to_ascii_uppercase().as_str() {
                "S" => flag::S,
                "Z" => flag::Z,
                "Y" => flag::Y,
                "H" => flag::H,
                "X" => flag::X,
                "PV" => flag::PV,
                "N" => flag::N,
                "C" => flag::C,
                _ => {
                    return Err(ConditionError::UnknownName {
                        position,
                        name: name.to_owned(),
                    })
                }
            };
            return Ok(Operand::Flag(mask));
        }
    }
    Register::parse(name)
        .map(Operand::Register)
        .ok_or_else(|| ConditionError::UnknownName {
            position,
            name: name.to_owned(),
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TokenKind<'a> {
    Number(u16),
    Identifier(&'a str),
    LeftParen,
    RightParen,
    LeftBracket,
    RightBracket,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Token<'a> {
    kind: TokenKind<'a>,
    position: usize,
}

fn tokenize(source: &str) -> Result<Vec<Token<'_>>, ConditionError> {
    let bytes = source.as_bytes();
    let mut tokens = Vec::new();
    let mut index = 0;

    while index < bytes.len() {
        if bytes[index].is_ascii_whitespace() {
            index += 1;
            continue;
        }

        let position = index;
        let kind = match bytes[index] {
            b'0'..=b'9' => {
                let value = if bytes[index] == b'0'
                    && bytes
                        .get(index + 1)
                        .is_some_and(|byte| matches!(byte, b'x' | b'X'))
                {
                    index += 2;
                    let digits_start = index;
                    while bytes.get(index).is_some_and(u8::is_ascii_hexdigit) {
                        index += 1;
                    }
                    if digits_start == index {
                        return Err(ConditionError::InvalidNumber { position });
                    }
                    u32::from_str_radix(&source[digits_start..index], 16)
                        .map_err(|_| ConditionError::NumberOutOfRange { position })?
                } else {
                    while bytes.get(index).is_some_and(u8::is_ascii_digit) {
                        index += 1;
                    }
                    source[position..index]
                        .parse::<u32>()
                        .map_err(|_| ConditionError::NumberOutOfRange { position })?
                };
                let value = u16::try_from(value)
                    .map_err(|_| ConditionError::NumberOutOfRange { position })?;
                TokenKind::Number(value)
            }
            byte if byte.is_ascii_alphabetic() || byte == b'_' => {
                index += 1;
                while bytes.get(index).is_some_and(|byte| {
                    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'\'')
                }) {
                    index += 1;
                }
                TokenKind::Identifier(&source[position..index])
            }
            b'(' => {
                index += 1;
                TokenKind::LeftParen
            }
            b')' => {
                index += 1;
                TokenKind::RightParen
            }
            b'[' => {
                index += 1;
                TokenKind::LeftBracket
            }
            b']' => {
                index += 1;
                TokenKind::RightBracket
            }
            b'=' if bytes.get(index + 1) == Some(&b'=') => {
                index += 2;
                TokenKind::Equal
            }
            b'!' if bytes.get(index + 1) == Some(&b'=') => {
                index += 2;
                TokenKind::NotEqual
            }
            b'<' if bytes.get(index + 1) == Some(&b'=') => {
                index += 2;
                TokenKind::LessEqual
            }
            b'<' => {
                index += 1;
                TokenKind::Less
            }
            b'>' if bytes.get(index + 1) == Some(&b'=') => {
                index += 2;
                TokenKind::GreaterEqual
            }
            b'>' => {
                index += 1;
                TokenKind::Greater
            }
            _ => return Err(ConditionError::InvalidToken { position }),
        };

        if tokens.len() >= MAX_TOKEN_COUNT - 1 {
            return Err(ConditionError::TooManyTokens);
        }
        tokens.push(Token { kind, position });
    }

    tokens.push(Token {
        kind: TokenKind::End,
        position: source.len(),
    });
    Ok(tokens)
}

struct Parser<'a> {
    tokens: Vec<Token<'a>>,
    index: usize,
}

impl<'a> Parser<'a> {
    fn parse_or(&mut self, depth: usize) -> Result<Expression, ConditionError> {
        let mut expression = self.parse_and(depth)?;
        while self.consume_keyword("OR") {
            let right = self.parse_and(depth)?;
            expression = Expression::Or(Box::new(expression), Box::new(right));
        }
        Ok(expression)
    }

    fn parse_and(&mut self, depth: usize) -> Result<Expression, ConditionError> {
        let mut expression = self.parse_not(depth)?;
        while self.consume_keyword("AND") {
            let right = self.parse_not(depth)?;
            expression = Expression::And(Box::new(expression), Box::new(right));
        }
        Ok(expression)
    }

    fn parse_not(&mut self, depth: usize) -> Result<Expression, ConditionError> {
        if self.consume_keyword("NOT") {
            let depth = self.nested_depth(depth)?;
            return Ok(Expression::Not(Box::new(self.parse_not(depth)?)));
        }
        self.parse_comparison(depth)
    }

    fn parse_comparison(&mut self, depth: usize) -> Result<Expression, ConditionError> {
        if matches!(self.peek().kind, TokenKind::LeftParen) {
            let depth = self.nested_depth(depth)?;
            self.advance();
            let expression = self.parse_or(depth)?;
            self.expect(TokenKind::RightParen, "')'")?;
            return Ok(expression);
        }

        let left = self.parse_operand()?;
        let comparison = match self.peek().kind {
            TokenKind::Equal => Some(Comparison::Equal),
            TokenKind::NotEqual => Some(Comparison::NotEqual),
            TokenKind::Less => Some(Comparison::Less),
            TokenKind::LessEqual => Some(Comparison::LessEqual),
            TokenKind::Greater => Some(Comparison::Greater),
            TokenKind::GreaterEqual => Some(Comparison::GreaterEqual),
            _ => None,
        };
        if let Some(comparison) = comparison {
            self.advance();
            let right = self.parse_operand()?;
            Ok(Expression::Compare(left, comparison, right))
        } else {
            Ok(Expression::Truthy(left))
        }
    }

    fn parse_operand(&mut self) -> Result<Operand, ConditionError> {
        let token = self.advance();
        match token.kind {
            TokenKind::Number(value) => Ok(Operand::Literal(value)),
            TokenKind::Identifier(name) => parse_operand_name(name, token.position),
            TokenKind::LeftBracket => {
                let address = self.parse_scalar_operand()?;
                self.expect(TokenKind::RightBracket, "']'")?;
                Ok(Operand::Memory(Box::new(address)))
            }
            _ => Err(ConditionError::UnexpectedToken {
                position: token.position,
                expected: "a register, flag, number, or memory operand",
            }),
        }
    }

    fn parse_scalar_operand(&mut self) -> Result<Operand, ConditionError> {
        let token = self.advance();
        match token.kind {
            TokenKind::Number(value) => Ok(Operand::Literal(value)),
            TokenKind::Identifier(name) => parse_operand_name(name, token.position),
            _ => Err(ConditionError::UnexpectedToken {
                position: token.position,
                expected: "a register or number as a memory address",
            }),
        }
    }

    fn consume_keyword(&mut self, keyword: &str) -> bool {
        if let TokenKind::Identifier(identifier) = self.peek().kind {
            if identifier.eq_ignore_ascii_case(keyword) {
                self.advance();
                return true;
            }
        }
        false
    }

    fn nested_depth(&self, depth: usize) -> Result<usize, ConditionError> {
        if depth >= MAX_NESTING_DEPTH {
            Err(ConditionError::NestingTooDeep)
        } else {
            Ok(depth + 1)
        }
    }

    fn expect(
        &mut self,
        expected_kind: TokenKind<'_>,
        expected: &'static str,
    ) -> Result<(), ConditionError> {
        if self.peek().kind == expected_kind {
            self.advance();
            Ok(())
        } else {
            Err(self.unexpected(expected))
        }
    }

    fn unexpected(&self, expected: &'static str) -> ConditionError {
        ConditionError::UnexpectedToken {
            position: self.peek().position,
            expected,
        }
    }

    fn peek(&self) -> Token<'a> {
        self.tokens[self.index]
    }

    fn advance(&mut self) -> Token<'a> {
        let token = self.peek();
        if !matches!(token.kind, TokenKind::End) {
            self.index += 1;
        }
        token
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::z80::Regs;

    #[test]
    fn conditions_read_registers_flags_and_memory_values() {
        let regs = Regs {
            af: 0x0101,
            bc: 0x2345,
            hl: 0x4000,
            ..Regs::default()
        };

        let condition =
            Condition::parse("AF == 0x0101 AND B == 0x23 AND flag.C AND [HL] == 0xA5").unwrap();

        assert!(condition.evaluate(&regs, |address| {
            if address == 0x4000 {
                0xA5
            } else {
                0
            }
        }));
    }

    #[test]
    fn conditions_apply_not_and_or_precedence_and_parentheses() {
        let regs = Regs {
            af: 0x0000,
            bc: 0x0200,
            ..Regs::default()
        };
        let condition = Condition::parse("A == 1 OR B == 2 AND NOT flag.C").unwrap();

        assert!(condition.evaluate(&regs, |_| 0));
        assert!(!Condition::parse("(A == 1 OR B == 2) AND flag.C")
            .unwrap()
            .evaluate(&regs, |_| 0));
    }

    #[test]
    fn conditions_support_comparison_operators_and_hex_case() {
        let regs = Regs {
            pc: 0x4000,
            sp: 0xFFFF,
            ..Regs::default()
        };

        for expression in [
            "PC == 0x4000",
            "PC != 0x4001",
            "PC < 0x4001",
            "PC <= 0x4000",
            "SP > 0xFFFE",
            "SP >= 0xFFFF",
        ] {
            assert!(Condition::parse(expression).unwrap().evaluate(&regs, |_| 0));
        }
    }

    #[test]
    fn condition_parser_rejects_bad_names_syntax_and_out_of_range_values() {
        for expression in [
            "UNKNOWN == 1",
            "A = 1",
            "A == 1 AND",
            "A == 0x10000",
            "[0x10000] == 0",
            "A == 1 == 1",
        ] {
            assert!(Condition::parse(expression).is_err(), "{expression}");
        }
    }

    #[test]
    fn condition_parser_bounds_input_tokens_and_nesting() {
        assert_eq!(
            Condition::parse(&" ".repeat(MAX_EXPRESSION_LENGTH + 1)),
            Err(ConditionError::ExpressionTooLong)
        );
        assert_eq!(
            Condition::parse(&format!("{}A", "(".repeat(MAX_NESTING_DEPTH + 1))),
            Err(ConditionError::NestingTooDeep)
        );

        let expression = std::iter::repeat_n("A", MAX_TOKEN_COUNT / 2 + 1)
            .collect::<Vec<_>>()
            .join(" OR ");
        assert_eq!(
            Condition::parse(&expression),
            Err(ConditionError::TooManyTokens)
        );
    }
}

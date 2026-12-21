//! Recursive-descent parser emitting bytecode directly.

use crate::vm::{Op, Program, VARS};
use alloc::{format, string::String, vec::Vec};
use core::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompileError {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Line {}, column {}: {}", self.line, self.column, self.message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tok<'a> {
    Num(f32),
    Name(&'a str),
    Sym(&'a str),
    End,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Ty {
    Num,
    Color,
}

const MAX_NESTING: usize = 40;

struct Parser<'a> {
    src: &'a str,
    pos: usize,
    tok: Tok<'a>,
    tok_start: usize,
    code: Vec<u8>,
    names: Vec<(&'a str, Ty, u8)>,
    next_local: u8,
    nesting: usize,
}

type Res<T> = Result<T, CompileError>;

/// Compile a program. The result is guaranteed to pass [`Program::load`].
pub fn compile(src: &str) -> Res<Vec<u8>> {
    let mut p = Parser {
        src,
        pos: 0,
        tok: Tok::End,
        tok_start: 0,
        code: Vec::new(),
        names: Vec::new(),
        next_local: 0,
        nesting: 0,
    };
    p.advance()?;
    while p.tok == Tok::Name("let") {
        p.advance()?;
        let Tok::Name(name) = p.tok else { return p.fail("expected a name after `let`") };
        if reserved(name) {
            return p.fail(format!("`{name}` is already taken, pick another name"));
        }
        p.advance()?;
        p.expect("=")?;
        let ty = p.expr()?;
        let size = if ty == Ty::Color { 3 } else { 1 };
        if p.next_local + size > 32 {
            return p.fail("too many variables");
        }
        let slot = p.next_local;
        p.next_local += size;
        for i in (0..size).rev() {
            p.code.extend([Op::Set as u8, slot + i]);
        }
        p.names.push((name, ty, slot));
        p.expect(";")?;
    }
    if p.expr()? != Ty::Color {
        return p.fail("the last line must be a colour, for example hsv(x, 1, 1)");
    }
    if p.tok == Tok::Sym(";") {
        p.advance()?;
    }
    if p.tok != Tok::End {
        return p.fail("unexpected text after the final colour");
    }
    if let Err(e) = Program::load(&p.code) {
        return p.fail(format!("program too complex ({e:?})"));
    }
    Ok(p.code)
}

fn reserved(name: &str) -> bool {
    matches!(name, "let" | "c1" | "c2" | "rgb") || VARS.contains(&name) || function(name).is_some()
}

fn function(name: &str) -> Option<Op> {
    Op::ALL.iter().copied().find(|o| !o.text().is_empty() && o.text() == name)
}

impl<'a> Parser<'a> {
    fn fail<T>(&self, message: impl Into<String>) -> Res<T> {
        let before = &self.src[..self.tok_start];
        Err(CompileError {
            line: before.matches('\n').count() + 1,
            column: before.rsplit('\n').next().unwrap_or("").chars().count() + 1,
            message: message.into(),
        })
    }

    fn advance(&mut self) -> Res<()> {
        loop {
            let rest = &self.src[self.pos..];
            let trimmed = rest.trim_start();
            self.pos += rest.len() - trimmed.len();
            if !trimmed.starts_with('#') {
                break;
            }
            self.pos += trimmed.find('\n').unwrap_or(trimmed.len());
        }
        self.tok_start = self.pos;
        let rest = &self.src[self.pos..];
        let Some(c) = rest.chars().next() else {
            self.tok = Tok::End;
            return Ok(());
        };
        let len = if c.is_ascii_digit() || c == '.' {
            let n = rest.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(rest.len());
            match rest[..n].parse() {
                Ok(v) => self.tok = Tok::Num(v),
                Err(_) => return self.fail(format!("`{}` is not a number", &rest[..n])),
            }
            n
        } else if c.is_ascii_alphabetic() || c == '_' {
            let n = rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(rest.len());
            self.tok = Tok::Name(&rest[..n]);
            n
        } else {
            let two = rest.get(..2).filter(|s| ["<=", ">=", "==", "!=", "&&", "||"].contains(s));
            let sym = match two {
                Some(s) => s,
                None if "+-*/%^()<>!?:,;=".contains(c) => &rest[..1],
                None => return self.fail(format!("unexpected character `{c}`")),
            };
            self.tok = Tok::Sym(sym);
            sym.len()
        };
        self.pos += len;
        Ok(())
    }

    fn expect(&mut self, sym: &str) -> Res<()> {
        if self.tok == Tok::Sym(sym) {
            return self.advance();
        }
        let found = match self.tok {
            Tok::End => String::from("the end"),
            Tok::Num(n) => format!("`{n}`"),
            Tok::Name(s) | Tok::Sym(s) => format!("`{s}`"),
        };
        self.fail(format!("expected `{sym}` but found {found}"))
    }

    fn op(&mut self, op: Op) {
        self.code.push(op as u8);
    }

    fn num(&self, ty: Ty) -> Res<()> {
        if ty == Ty::Num {
            Ok(())
        } else {
            self.fail("expected a number here, not a colour")
        }
    }

    fn expr(&mut self) -> Res<Ty> {
        self.nesting += 1;
        if self.nesting > MAX_NESTING {
            return self.fail("nested too deeply");
        }
        let ty = self.binary(0)?;
        let ty = if self.tok == Tok::Sym("?") {
            self.num(ty)?;
            self.advance()?;
            let a = self.expr()?;
            self.expect(":")?;
            if self.expr()? != a {
                return self.fail("both sides of `:` must be of the same kind");
            }
            self.op(if a == Ty::Color { Op::ColorSelect } else { Op::Select });
            a
        } else {
            ty
        };
        self.nesting -= 1;
        Ok(ty)
    }

    fn binary(&mut self, level: u8) -> Res<Ty> {
        if level == 6 {
            return self.unary();
        }
        let mut left = self.binary(level + 1)?;
        while let Tok::Sym(sym) = self.tok {
            let own = match sym {
                "||" => 0,
                "&&" => 1,
                "<" | "<=" | ">" | ">=" | "==" | "!=" => 2,
                "+" | "-" => 3,
                "*" | "/" | "%" => 4,
                "^" => 5,
                _ => break,
            };
            if own != level {
                break;
            }
            self.advance()?;
            let right = self.binary(level + 1)?;
            left = match (left, sym, right) {
                (Ty::Color, "+", Ty::Color) => {
                    self.op(Op::ColorAdd);
                    Ty::Color
                }
                (Ty::Color, "*", Ty::Num) => {
                    self.op(Op::ColorScale);
                    Ty::Color
                }
                (Ty::Num, "*", Ty::Color) => return self.fail("write colour * number, in that order"),
                (Ty::Num, _, Ty::Num) => {
                    self.scalar(sym);
                    Ty::Num
                }
                _ => return self.fail(format!("`{sym}` does not work with a colour")),
            };
        }
        Ok(left)
    }

    fn scalar(&mut self, sym: &str) {
        match sym {
            "||" => self.op(Op::Or),
            "&&" => self.op(Op::And),
            "<" => self.op(Op::Lt),
            "<=" => self.op(Op::Le),
            ">" => {
                self.op(Op::Le);
                self.op(Op::Not);
            }
            ">=" => {
                self.op(Op::Lt);
                self.op(Op::Not);
            }
            "==" => self.op(Op::Eq),
            "!=" => {
                self.op(Op::Eq);
                self.op(Op::Not);
            }
            "+" => self.op(Op::Add),
            "-" => self.op(Op::Sub),
            "*" => self.op(Op::Mul),
            "/" => self.op(Op::Div),
            "%" => self.op(Op::Mod),
            _ => self.op(Op::Pow),
        }
    }

    fn unary(&mut self) -> Res<Ty> {
        for (sym, op) in [("-", Op::Neg), ("!", Op::Not)] {
            if self.tok == Tok::Sym(sym) {
                self.nesting += 1;
                if self.nesting > MAX_NESTING {
                    return self.fail("nested too deeply");
                }
                self.advance()?;
                let ty = self.unary()?;
                self.num(ty)?;
                self.op(op);
                self.nesting -= 1;
                return Ok(Ty::Num);
            }
        }
        self.atom()
    }

    fn atom(&mut self) -> Res<Ty> {
        match self.tok {
            Tok::Num(v) => {
                self.op(Op::Const);
                self.code.extend(v.to_le_bytes());
                self.advance()?;
                Ok(Ty::Num)
            }
            Tok::Sym("(") => {
                self.advance()?;
                let ty = self.expr()?;
                self.expect(")")?;
                Ok(ty)
            }
            Tok::Name(name) => {
                if let Some(&(_, ty, slot)) = self.names.iter().rev().find(|(n, ..)| *n == name) {
                    for i in 0..if ty == Ty::Color { 3 } else { 1 } {
                        self.code.extend([Op::Get as u8, slot + i]);
                    }
                    self.advance()?;
                    return Ok(ty);
                }
                if let "c1" | "c2" = name {
                    let base = if name == "c1" { 11 } else { 14 };
                    for i in 0..3 {
                        self.code.extend([Op::Var as u8, base + i]);
                    }
                    self.advance()?;
                    return Ok(Ty::Color);
                }
                if let Some(i) = VARS.iter().position(|v| *v == name) {
                    self.code.extend([Op::Var as u8, i as u8]);
                    self.advance()?;
                    return Ok(Ty::Num);
                }
                if name == "rgb" || function(name).is_some() {
                    return self.call(name);
                }
                self.fail(format!("unknown name `{name}`"))
            }
            Tok::End => self.fail("the program ends too early; it needs a final colour"),
            Tok::Sym(s) => self.fail(format!("did not expect `{s}` here")),
        }
    }

    fn call(&mut self, name: &str) -> Res<Ty> {
        self.advance()?;
        self.expect("(")?;
        let mut args: Vec<Ty> = Vec::new();
        while self.tok != Tok::Sym(")") {
            if !args.is_empty() {
                self.expect(",")?;
            }
            args.push(self.expr()?);
        }
        if name == "mix" && args == [Ty::Color, Ty::Color, Ty::Num] {
            self.op(Op::ColorMix);
            self.advance()?;
            return Ok(Ty::Color);
        }
        let op = function(name);
        let want = op.map_or(3, |o| o.pops());
        if args.len() != want {
            return self.fail(format!("{name} takes {want} value(s), got {}", args.len()));
        }
        if args.contains(&Ty::Color) {
            return self.fail(format!("{name} works with numbers, not colours"));
        }
        if let Some(op) = op {
            self.op(op);
        }
        self.advance()?;
        Ok(if matches!(op, None | Some(Op::Hsv)) { Ty::Color } else { Ty::Num })
    }
}

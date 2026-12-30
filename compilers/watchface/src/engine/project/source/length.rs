//! CSS math is resolved in two stages. Viewport units are constant for
//! the stylesheet. Only percentages need the actual box, which may differ
//! between uses of one rule (or between the two axes of a rotated panel).
use super::layout::pixel;
use anyhow::{Context, Result, bail, ensure};
use std::rc::Rc;

#[derive(Clone)]
pub(super) enum Length {
    Pixels(f64),
    Percent(f64),
    Math(Rc<(Operation, Length, Length)>),
}

#[derive(Clone, Copy)]
pub(super) enum Operation {
    Add,
    Sub,
    Mul,
    Div,
    Min,
    Max,
}

impl Operation {
    fn eval(self, a: f64, b: f64) -> f64 {
        // A min or max must not hide an overflowing nested calculation.
        if !a.is_finite() || !b.is_finite() {
            return f64::NAN;
        }
        match self {
            Self::Add => a + b,
            Self::Sub => a - b,
            Self::Mul => a * b,
            Self::Div => a / b,
            Self::Min => a.min(b),
            Self::Max => a.max(b),
        }
    }
}

impl Default for Length {
    fn default() -> Self {
        Self::Pixels(0.)
    }
}

impl Length {
    pub fn of(&self, axis: f64) -> f64 {
        match self {
            Self::Pixels(value) => *value,
            Self::Percent(value) => value * axis / 100.,
            Self::Math(expr) => {
                let (op, left, right) = expr.as_ref();
                op.eval(left.of(axis), right.of(axis))
            }
        }
    }
}

// Scalars may participate in arithmetic but are not pixel lengths.
enum Value {
    Number(f64),
    Dim(Length),
}

impl Value {
    fn combine(self, op: Operation, rhs: Self) -> Result<Self> {
        use Operation::*;
        use Value::*;
        if matches!(op, Div) {
            ensure!(matches!(rhs, Number(_)), "除数必须是无单位数");
            ensure!(!matches!(rhs, Number(0.0)), "长度计算的除数不能为零");
        }
        let (left, right) = match (self, rhs) {
            (Number(a), Number(b)) => return Ok(Number(finite(op.eval(a, b))?)),
            (Dim(a), Dim(b)) => {
                ensure!(!matches!(op, Mul), "两个长度不能相乘");
                (a, b)
            }
            (Dim(a), Number(b)) if matches!(op, Mul | Div) => (a, Length::Pixels(b)),
            (Number(a), Dim(b)) if matches!(op, Mul) => (Length::Pixels(a), b),
            _ => bail!("长度与无单位数不能相加、相减或比较"),
        };
        Ok(Dim(match (left, right) {
            (Length::Pixels(a), Length::Pixels(b)) => Length::Pixels(finite(op.eval(a, b))?),
            (a, b) => Length::Math(Rc::new((op, a, b))),
        }))
    }
}

fn finite(n: f64) -> Result<f64> {
    ensure!(n.is_finite(), "长度计算超出范围");
    Ok(n)
}

#[derive(Clone, Copy, Default)]
pub(super) struct Viewport(pub (u16, u16));

impl Viewport {
    pub fn length(self, s: &str) -> Result<Length> {
        let mut math = Parser::new(s, self);
        let length = math.length()?;
        ensure!(
            math.rest.trim().is_empty(),
            "多余的长度内容 {:?}，算式请写在 calc() 中",
            math.rest
        );
        Ok(length)
    }

    pub fn pair(self, s: &str) -> Result<[Length; 2]> {
        let mut math = Parser::new(s, self);
        let x = math.length()?;
        ensure!(
            math.space() && !math.rest.is_empty(),
            "需要水平和垂直两个长度"
        );
        let y = math.length()?;
        ensure!(math.rest.trim().is_empty(), "需要水平和垂直两个长度");
        Ok([x, y])
    }

    // SVG dash lengths can also be written as numbers. Parse the atoms
    // here so a comma inside clamp() doesn't separate two dashes.
    pub fn dash_list(self, s: &str) -> Result<Vec<Length>> {
        let mut math = Parser::new(s, self);
        let mut lengths = Vec::new();
        loop {
            lengths.push(match math.atom(0)? {
                Value::Number(px) => Length::Pixels(px),
                Value::Dim(length) => length,
            });
            let space = math.space();
            if math.rest.is_empty() {
                return Ok(lengths);
            }
            ensure!(math.take(',') || space, "虚线长度之间需要空格或逗号");
        }
    }

    // Font size, letter spacing and gaps have no local percentage basis.
    pub fn pixels<T: TryFrom<i32>>(self, s: &str) -> Result<T> {
        let Length::Pixels(value) = self.length(s)? else {
            bail!("此处的百分比没有参照长度，请用 px 或视口单位");
        };
        let rounded = pixel(value);
        ensure!(
            (i32::MIN as f64..=i32::MAX as f64).contains(&rounded),
            "像素值超出范围"
        );
        T::try_from(rounded as i32).map_err(|_| anyhow::anyhow!("像素值 {s:?} 超出范围"))
    }
}

struct Parser<'a> {
    rest: &'a str,
    viewport: Viewport,
    terms: usize,
}

impl<'a> Parser<'a> {
    fn new(rest: &'a str, viewport: Viewport) -> Self {
        Self {
            rest,
            viewport,
            terms: 0,
        }
    }

    fn space(&mut self) -> bool {
        let old = self.rest;
        self.rest = old.trim_start();
        old != self.rest
    }

    fn take(&mut self, token: char) -> bool {
        if let Some(rest) = self.rest.strip_prefix(token) {
            self.rest = rest;
            true
        } else {
            false
        }
    }

    fn length(&mut self) -> Result<Length> {
        match self.atom(0)? {
            Value::Dim(n) => Ok(n),
            Value::Number(0.) => Ok(Length::Pixels(0.)),
            _ => bail!("非零长度需要 px、%、vw、vh、vmin 或 vmax"),
        }
    }

    fn atom(&mut self, depth: usize) -> Result<Value> {
        self.terms += 1;
        ensure!(
            depth <= 32 && self.terms <= 256,
            "长度表达式超过 32 层或 256 项"
        );
        self.space();
        let word = self.rest;
        let len = word.bytes().take_while(u8::is_ascii_alphabetic).count();
        self.rest = &word[len..];
        if self.take('(') {
            let name = &word[..len];
            let mut a = self.expression(depth + 1)?;
            match name {
                "calc" => (),
                "" if depth > 0 => (),
                "min" | "max" => {
                    let op = if name == "min" {
                        Operation::Min
                    } else {
                        Operation::Max
                    };
                    while self.take(',') {
                        a = a.combine(op, self.expression(depth + 1)?)?;
                    }
                }
                "clamp" => {
                    ensure!(self.take(','), "clamp 需要最小值、期望值、最大值");
                    let middle = self.expression(depth + 1)?;
                    ensure!(self.take(','), "clamp 需要三个参数");
                    let high = self.expression(depth + 1)?;
                    a = a.combine(Operation::Max, middle.combine(Operation::Min, high)?)?;
                }
                _ => bail!("未知长度函数 {name:?}，请用 calc、min、max 或 clamp"),
            }
            ensure!(self.take(')'), "{name} 参数个数错误或缺少右括号");
            return Ok(a);
        }
        ensure!(len == 0, "长度应为数字和单位，收到 {word:?}");
        let digits = word.strip_prefix(['-', '+']).unwrap_or(word);
        let n = digits
            .bytes()
            .take_while(|c| c.is_ascii_digit() || *c == b'.')
            .count();
        ensure!(
            n > 0 && !digits[..n].ends_with('.'),
            "需要长度数值，收到 {word:?}"
        );
        self.rest = &digits[n..];
        let value = finite(
            word[..word.len() - self.rest.len()]
                .parse()
                .context("长度数值无效")?,
        )?;
        if self.take('%') {
            return Ok(Value::Dim(Length::Percent(value)));
        }
        let n = self
            .rest
            .bytes()
            .take_while(u8::is_ascii_alphabetic)
            .count();
        let (unit, rest) = self.rest.split_at(n);
        self.rest = rest;
        let (w, h) = self.viewport.0;
        let size = match unit {
            "" => return Ok(Value::Number(value)),
            "px" => return Ok(Value::Dim(Length::Pixels(value))),
            "vw" => w,
            "vh" => h,
            "vmin" => w.min(h),
            "vmax" => w.max(h),
            _ => bail!("不支持长度单位 {unit:?}，请用 px、%、vw、vh、vmin 或 vmax"),
        };
        Ok(Value::Dim(Length::Pixels(finite(
            value * f64::from(size) / 100.,
        )?)))
    }

    fn product(&mut self, depth: usize) -> Result<Value> {
        let mut a = self.atom(depth)?;
        loop {
            let rest = self.rest;
            self.space();
            let op = if self.take('*') {
                Operation::Mul
            } else if self.take('/') {
                Operation::Div
            } else {
                self.rest = rest;
                return Ok(a);
            };
            a = a.combine(op, self.atom(depth)?)?;
        }
    }

    fn expression(&mut self, depth: usize) -> Result<Value> {
        let mut a = self.product(depth)?;
        loop {
            let before = self.space();
            let op = if self.take('+') {
                Operation::Add
            } else if self.take('-') {
                Operation::Sub
            } else {
                return Ok(a);
            };
            ensure!(before && self.space(), "加减号两侧需要空格");
            a = a.combine(op, self.product(depth)?)?;
        }
    }
}

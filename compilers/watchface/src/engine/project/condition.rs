//! Shared integer comparison syntax. The caller resolves field spellings.
use super::{Branch, Comparison, Condition, Expression, Operator};
use anyhow::{Context, Result, ensure};
use std::{iter::Peekable, str::SplitWhitespace};

pub(super) fn branch(
    expression: &str,
    key: &str,
    resolve: impl Fn(&str) -> Result<[u8; 2]>,
) -> Result<Branch> {
    let expression = expression.trim();
    if expression == "else" {
        return Ok(Branch::Otherwise);
    }
    ensure!(expression.len() <= 1024, "{key} 条件过长");
    let spaced = expression.replace('(', " ( ").replace(')', " ) ");
    let mut parser = Parser {
        key,
        resolve,
        tokens: spaced.split_whitespace().peekable(),
    };
    let expr = parser.disjunction(0)?;
    ensure!(
        parser.tokens.next().is_none(),
        "{key} 条件中有多余的括号或缺少逻辑运算符"
    );
    Ok(Branch::When(
        Condition::compile(&expr).with_context(|| key.to_owned())?,
    ))
}

struct Parser<'a, F> {
    key: &'a str,
    resolve: F,
    tokens: Peekable<SplitWhitespace<'a>>,
}

impl<F: Fn(&str) -> Result<[u8; 2]>> Parser<'_, F> {
    fn disjunction(&mut self, depth: usize) -> Result<Expression> {
        let mut terms = vec![self.conjunction(depth)?];
        while self.tokens.next_if_eq(&"or").is_some() {
            terms.push(self.conjunction(depth)?);
        }
        Ok(Expression::join(false, terms))
    }

    fn conjunction(&mut self, depth: usize) -> Result<Expression> {
        let mut tests = vec![self.atom(depth)?];
        while self.tokens.next_if_eq(&"and").is_some() {
            tests.push(self.atom(depth)?);
        }
        Ok(Expression::join(true, tests))
    }

    fn atom(&mut self, depth: usize) -> Result<Expression> {
        let key = self.key;
        if self.tokens.next_if_eq(&"(").is_some() {
            ensure!(depth < 32, "{key} 条件括号嵌套超过 32 层");
            let expr = self.disjunction(depth + 1)?;
            ensure!(self.tokens.next_if_eq(&")").is_some(), "{key} 缺少右括号");
            return Ok(expr);
        }
        let mut test = String::new();
        while let Some(word) = self
            .tokens
            .next_if(|w| !matches!(*w, "and" | "or" | "(" | ")"))
        {
            test.push_str(word);
            test.push(' ');
        }
        let pos = test
            .find(['=', '>', '<', '!'])
            .with_context(|| format!("{key} 需要整数比较"))?;
        let source = (self.resolve)(test[..pos].trim())?;
        ensure!(
            source != [0, 0]
                && !matches!(
                    crate::sources::value_type(source),
                    Some(crate::ValueType::Text | crate::ValueType::Decimal)
                ),
            "{key} 需要非零的整数数据源"
        );
        use Operator::*;
        let (op, value) = [
            ("==", Some(Equal)),
            (">=", Some(AtLeast)),
            ("<=", Some(AtMost)),
            (">", Some(Greater)),
            ("<", Some(Less)),
            ("!=", None),
        ]
        .into_iter()
        .find_map(|(s, op)| test[pos..].strip_prefix(s).map(|v| (op, v)))
        .with_context(|| format!("{key} 支持 ==、!=、>、>=、<、<="))?;
        let value = value
            .trim()
            .parse::<i32>()
            .with_context(|| format!("{key} 的比较值应为整数"))?;
        let cmp = |op| Expression::Test(Comparison { op, source, value });
        Ok(match op {
            Some(op) => cmp(op),
            None => Expression::join(false, vec![cmp(Less), cmp(Greater)]),
        })
    }
}

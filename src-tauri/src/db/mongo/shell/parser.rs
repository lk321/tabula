use mongodb::bson::{Bson, Document};

use super::ast::{MethodCall, Parsed, Statement, Target};
use super::literal;
use crate::error::{AppError, AppResult};

const MAX_DEPTH: usize = 64;

const COLLECTION_METHODS: &[&str] = &[
    "find",
    "findOne",
    "aggregate",
    "countDocuments",
    "estimatedDocumentCount",
    "distinct",
    "insertOne",
    "insertMany",
    "updateOne",
    "updateMany",
    "replaceOne",
    "deleteOne",
    "deleteMany",
    "createIndex",
    "dropIndex",
    "dropIndexes",
    "getIndexes",
    "drop",
];

const FIND_MODIFIERS: &[&str] = &["sort", "skip", "limit", "count", "toArray", "pretty"];

const DB_METHODS: &[&str] = &["dropDatabase", "runCommand", "getCollectionNames"];

pub fn parse_script(text: &str) -> AppResult<Vec<Parsed>> {
    let mut parser = Parser::new(text);
    let mut statements = Vec::new();
    loop {
        parser.skip_trivia()?;
        while parser.eat(';') {
            parser.skip_trivia()?;
        }
        if parser.at_end() {
            return Ok(statements);
        }
        statements.push(parser.statement()?);
        let crossed_newline = parser.skip_trivia()?;
        if !parser.eat(';') && !parser.at_end() && !crossed_newline {
            return parser.fail("expected ';' or a new line after the statement");
        }
    }
}

pub fn parse_document(text: &str) -> AppResult<Document> {
    let mut parser = Parser::new(text);
    let value = parser.value(0)?;
    parser.skip_trivia()?;
    if !parser.at_end() {
        return parser.fail("unexpected text after the document");
    }
    match value {
        Bson::Document(doc) => Ok(doc),
        _ => Err(AppError::query("line 1, column 1: expected a JSON object")),
    }
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Parser {
    fn new(text: &str) -> Self {
        Self {
            chars: text.chars().collect(),
            pos: 0,
        }
    }

    fn at_end(&self) -> bool {
        self.pos >= self.chars.len()
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    fn line_column(&self, pos: usize) -> (usize, usize) {
        let mut line = 1;
        let mut column = 1;
        for ch in self.chars.iter().take(pos) {
            if *ch == '\n' {
                line += 1;
                column = 1;
            } else {
                column += 1;
            }
        }
        (line, column)
    }

    fn error_at(&self, pos: usize, message: &str) -> AppError {
        let (line, column) = self.line_column(pos);
        AppError::query(format!("line {line}, column {column}: {message}"))
    }

    fn fail<T>(&self, message: &str) -> AppResult<T> {
        Err(self.error_at(self.pos, message))
    }

    fn eat(&mut self, expected: char) -> bool {
        if self.peek() == Some(expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, expected: char) -> AppResult<()> {
        if self.eat(expected) {
            Ok(())
        } else {
            self.fail(&format!("expected '{expected}'"))
        }
    }

    fn skip_trivia(&mut self) -> AppResult<bool> {
        let mut crossed_newline = false;
        loop {
            match (self.peek(), self.peek_at(1)) {
                (Some(ch), _) if ch.is_whitespace() => {
                    crossed_newline |= ch == '\n';
                    self.pos += 1;
                }
                (Some('/'), Some('/')) => {
                    while self.peek().is_some_and(|ch| ch != '\n') {
                        self.pos += 1;
                    }
                }
                (Some('/'), Some('*')) => {
                    let start = self.pos;
                    self.pos += 2;
                    loop {
                        match (self.peek(), self.peek_at(1)) {
                            (Some('*'), Some('/')) => {
                                self.pos += 2;
                                break;
                            }
                            (Some(ch), _) => {
                                crossed_newline |= ch == '\n';
                                self.pos += 1;
                            }
                            (None, _) => {
                                return Err(self.error_at(start, "unterminated comment"));
                            }
                        }
                    }
                }
                _ => return Ok(crossed_newline),
            }
        }
    }

    fn ident(&mut self) -> Option<String> {
        let first = self.peek()?;
        if !(first.is_alphabetic() || first == '_' || first == '$') {
            return None;
        }
        let start = self.pos;
        while self
            .peek()
            .is_some_and(|ch| ch.is_alphanumeric() || ch == '_' || ch == '$')
        {
            self.pos += 1;
        }
        Some(self.chars[start..self.pos].iter().collect())
    }

    fn statement(&mut self) -> AppResult<Parsed> {
        let start = self.pos;
        let statement = self.statement_body()?;
        Ok(Parsed {
            statement,
            source: self.chars[start..self.pos].iter().collect(),
        })
    }

    fn statement_body(&mut self) -> AppResult<Statement> {
        let start = self.pos;
        let Some(word) = self.ident() else {
            return self.fail("expected 'db' or 'use'");
        };
        match word.as_str() {
            "use" => self.use_statement(),
            "db" => self.db_statement(),
            _ => Err(self.error_at(
                start,
                &format!("unexpected '{word}', expected 'db' or 'use'"),
            )),
        }
    }

    fn use_statement(&mut self) -> AppResult<Statement> {
        if !self.peek().is_some_and(char::is_whitespace) {
            return self.fail("expected a database name after 'use'");
        }
        while self
            .peek()
            .is_some_and(|ch| ch.is_whitespace() && ch != '\n')
        {
            self.pos += 1;
        }
        let name = if matches!(self.peek(), Some('"' | '\'')) {
            self.string()?
        } else {
            let start = self.pos;
            while self
                .peek()
                .is_some_and(|ch| !ch.is_whitespace() && ch != ';')
            {
                self.pos += 1;
            }
            self.chars[start..self.pos].iter().collect()
        };
        if name.is_empty() {
            return self.fail("expected a database name after 'use'");
        }
        Ok(Statement::Use(name))
    }

    fn db_statement(&mut self) -> AppResult<Statement> {
        let (target, db_call) = self.db_target()?;
        if let Some(call) = db_call {
            return Ok(Statement::Call {
                target: Target::Db,
                chain: vec![call],
            });
        }
        let chain = self.collection_chain()?;
        Ok(Statement::Call { target, chain })
    }

    fn db_target(&mut self) -> AppResult<(Target, Option<MethodCall>)> {
        if self.eat('[') {
            self.skip_trivia()?;
            let name = self.string()?;
            self.skip_trivia()?;
            self.expect(']')?;
            return Ok((Target::Collection(name), None));
        }
        self.expect('.')?;
        let name_pos = self.pos;
        let Some(name) = self.ident() else {
            return self.fail("expected a collection or method name after 'db.'");
        };
        if self.peek() != Some('(') {
            return Ok((Target::Collection(name), None));
        }
        let args = self.arguments()?;
        let (line, column) = self.line_column(name_pos);
        if name == "getCollection" {
            return match args.as_slice() {
                [Bson::String(collection)] => Ok((Target::Collection(collection.clone()), None)),
                _ => Err(self.error_at(name_pos, "getCollection() expects a collection name")),
            };
        }
        if !DB_METHODS.contains(&name.as_str()) {
            return Err(self.error_at(name_pos, &format!("unsupported method 'db.{name}()'")));
        }
        Ok((
            Target::Db,
            Some(MethodCall {
                name,
                args,
                line,
                column,
            }),
        ))
    }

    fn collection_chain(&mut self) -> AppResult<Vec<MethodCall>> {
        let mut chain: Vec<MethodCall> = Vec::new();
        loop {
            let resume = self.pos;
            self.skip_trivia()?;
            if !self.eat('.') {
                if chain.is_empty() {
                    return self.fail("expected '.' and a collection method");
                }
                self.pos = resume;
                return Ok(chain);
            }
            self.skip_trivia()?;
            let name_pos = self.pos;
            let Some(name) = self.ident() else {
                return self.fail("expected a method name");
            };
            self.skip_trivia()?;
            if self.peek() != Some('(') {
                return self.fail(&format!("expected '(' after '{name}'"));
            }
            let args = self.arguments()?;
            self.check_method(&chain, &name, name_pos)?;
            let (line, column) = self.line_column(name_pos);
            chain.push(MethodCall {
                name,
                args,
                line,
                column,
            });
        }
    }

    fn check_method(&self, chain: &[MethodCall], name: &str, pos: usize) -> AppResult<()> {
        let allowed = match chain.first() {
            None => COLLECTION_METHODS.contains(&name),
            Some(first) => first.name == "find" && FIND_MODIFIERS.contains(&name),
        };
        if allowed {
            Ok(())
        } else {
            Err(self.error_at(pos, &format!("unsupported method '{name}()'")))
        }
    }

    fn arguments(&mut self) -> AppResult<Vec<Bson>> {
        self.expect('(')?;
        let mut args = Vec::new();
        loop {
            self.skip_trivia()?;
            if self.eat(')') {
                return Ok(args);
            }
            args.push(self.value(0)?);
            self.skip_trivia()?;
            if self.eat(',') {
                continue;
            }
            if self.eat(')') {
                return Ok(args);
            }
            return self.fail("expected ',' or ')'");
        }
    }

    fn value(&mut self, depth: usize) -> AppResult<Bson> {
        if depth > MAX_DEPTH {
            return self.fail("value is nested too deeply");
        }
        self.skip_trivia()?;
        match self.peek() {
            Some('{') => self.document(depth).map(Bson::Document),
            Some('[') => self.array(depth),
            Some('"' | '\'') => self.string().map(Bson::String),
            Some('/') => self.regex(),
            Some(ch) if ch.is_ascii_digit() || matches!(ch, '-' | '+' | '.') => self.number(),
            Some(ch) if ch.is_alphabetic() || ch == '_' || ch == '$' => self.word(),
            Some(ch) => self.fail(&format!("unexpected character '{ch}'")),
            None => self.fail("unexpected end of input, expected a value"),
        }
    }

    fn document(&mut self, depth: usize) -> AppResult<Document> {
        self.expect('{')?;
        let mut doc = Document::new();
        loop {
            self.skip_trivia()?;
            if self.eat('}') {
                return Ok(doc);
            }
            let key = self.key()?;
            self.skip_trivia()?;
            self.expect(':')?;
            let value = self.value(depth + 1)?;
            doc.insert(key, value);
            self.skip_trivia()?;
            if self.eat(',') {
                continue;
            }
            if self.eat('}') {
                return Ok(doc);
            }
            return self.fail("expected ',' or '}'");
        }
    }

    fn key(&mut self) -> AppResult<String> {
        match self.peek() {
            Some('"' | '\'') => self.string(),
            Some(ch) if ch.is_ascii_digit() => {
                let start = self.pos;
                while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                    self.pos += 1;
                }
                Ok(self.chars[start..self.pos].iter().collect())
            }
            _ => match self.ident() {
                Some(name) => Ok(name),
                None => self.fail("expected a field name"),
            },
        }
    }

    fn array(&mut self, depth: usize) -> AppResult<Bson> {
        self.expect('[')?;
        let mut items = Vec::new();
        loop {
            self.skip_trivia()?;
            if self.eat(']') {
                return Ok(Bson::Array(items));
            }
            items.push(self.value(depth + 1)?);
            self.skip_trivia()?;
            if self.eat(',') {
                continue;
            }
            if self.eat(']') {
                return Ok(Bson::Array(items));
            }
            return self.fail("expected ',' or ']'");
        }
    }

    fn string(&mut self) -> AppResult<String> {
        let start = self.pos;
        let Some(quote) = self.peek().filter(|ch| matches!(ch, '"' | '\'')) else {
            return self.fail("expected a string");
        };
        self.pos += 1;
        let mut out = String::new();
        loop {
            let Some(ch) = self.peek() else {
                return Err(self.error_at(start, "unterminated string"));
            };
            self.pos += 1;
            if ch == quote {
                return Ok(out);
            }
            if ch != '\\' {
                out.push(ch);
                continue;
            }
            out.push(self.escape()?);
        }
    }

    fn escape(&mut self) -> AppResult<char> {
        let Some(ch) = self.peek() else {
            return self.fail("unterminated string");
        };
        self.pos += 1;
        Ok(match ch {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            'b' => '\u{8}',
            'f' => '\u{c}',
            '0' => '\0',
            'u' => self.unicode_escape()?,
            other => other,
        })
    }

    fn unicode_escape(&mut self) -> AppResult<char> {
        let start = self.pos;
        let mut code = 0u32;
        for _ in 0..4 {
            let digit = self.peek().and_then(|ch| ch.to_digit(16));
            let Some(digit) = digit else {
                return Err(self.error_at(start, "invalid \\u escape"));
            };
            code = code * 16 + digit;
            self.pos += 1;
        }
        char::from_u32(code).ok_or_else(|| self.error_at(start, "invalid \\u escape"))
    }

    fn regex(&mut self) -> AppResult<Bson> {
        let start = self.pos;
        self.pos += 1;
        let mut pattern = String::new();
        let mut in_class = false;
        loop {
            let Some(ch) = self.peek() else {
                return Err(self.error_at(start, "unterminated regular expression"));
            };
            if ch == '\n' {
                return Err(self.error_at(start, "unterminated regular expression"));
            }
            self.pos += 1;
            match ch {
                '\\' => {
                    pattern.push(ch);
                    match self.peek() {
                        Some(next) if next != '\n' => {
                            pattern.push(next);
                            self.pos += 1;
                        }
                        _ => {
                            return Err(self.error_at(start, "unterminated regular expression"));
                        }
                    }
                }
                '[' => {
                    in_class = true;
                    pattern.push(ch);
                }
                ']' => {
                    in_class = false;
                    pattern.push(ch);
                }
                '/' if !in_class => break,
                other => pattern.push(other),
            }
        }
        let flag_start = self.pos;
        while self.peek().is_some_and(|ch| ch.is_ascii_alphabetic()) {
            self.pos += 1;
        }
        let flags: String = self.chars[flag_start..self.pos].iter().collect();
        if let Some(bad) = flags.chars().find(|ch| !"gimsuxy".contains(*ch)) {
            return Err(self.error_at(
                flag_start,
                &format!("invalid regular expression flag '{bad}'"),
            ));
        }
        Ok(literal::regex(
            &pattern,
            &flags.replace(['g', 'u', 'y'], ""),
        ))
    }

    fn number(&mut self) -> AppResult<Bson> {
        let start = self.pos;
        if matches!(self.peek(), Some('-' | '+')) {
            self.pos += 1;
        }
        if self.chars[self.pos..].starts_with(&['I', 'n', 'f', 'i', 'n', 'i', 't', 'y']) {
            self.pos += 8;
            let negative = self.chars[start] == '-';
            return Ok(Bson::Double(if negative {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            }));
        }
        let mut is_float = false;
        while let Some(ch) = self.peek() {
            let exponent_sign = matches!(ch, '+' | '-')
                && matches!(self.chars.get(self.pos.wrapping_sub(1)), Some('e' | 'E'));
            match ch {
                '0'..='9' => {}
                '.' | 'e' | 'E' => is_float = true,
                _ if exponent_sign => {}
                _ => break,
            }
            self.pos += 1;
        }
        let text: String = self.chars[start..self.pos].iter().collect();
        let invalid = || self.error_at(start, &format!("invalid number '{text}'"));
        if is_float {
            return text.parse::<f64>().map(Bson::Double).map_err(|_| invalid());
        }
        match text.trim_start_matches('+').parse::<i64>() {
            Ok(value) => Ok(i32::try_from(value).map_or(Bson::Int64(value), Bson::Int32)),
            Err(_) => text.parse::<f64>().map(Bson::Double).map_err(|_| invalid()),
        }
    }

    fn word(&mut self) -> AppResult<Bson> {
        let start = self.pos;
        let Some(name) = self.ident() else {
            return self.fail("expected a value");
        };
        match name.as_str() {
            "true" => Ok(Bson::Boolean(true)),
            "false" => Ok(Bson::Boolean(false)),
            "null" | "undefined" => Ok(Bson::Null),
            "NaN" => Ok(Bson::Double(f64::NAN)),
            "Infinity" => Ok(Bson::Double(f64::INFINITY)),
            "new" => {
                self.skip_trivia()?;
                let ctor_pos = self.pos;
                let Some(ctor) = self.ident().filter(|c| literal::is_constructor(c)) else {
                    return Err(self.error_at(ctor_pos, "expected a constructor after 'new'"));
                };
                let args = if self.peek() == Some('(') {
                    self.arguments()?
                } else {
                    Vec::new()
                };
                literal::construct(&ctor, &args).map_err(|msg| self.error_at(ctor_pos, &msg))
            }
            ctor if literal::is_constructor(ctor) => {
                if self.peek() != Some('(') {
                    return self.fail(&format!("expected '(' after '{ctor}'"));
                }
                let args = self.arguments()?;
                literal::construct(ctor, &args).map_err(|msg| self.error_at(start, &msg))
            }
            other => Err(self.error_at(start, &format!("unexpected identifier '{other}'"))),
        }
    }
}

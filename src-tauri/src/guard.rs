use sqlparser::ast::{ConditionalStatementBlock, Query, SetExpr, Statement};
use sqlparser::dialect::Dialect;
use sqlparser::parser::Parser;
use sqlparser::tokenizer::{Token, Tokenizer};

use crate::db::types::{GuardKind, GuardWarning};

const STATEMENT_CHAR_LIMIT: usize = 300;

const SEGMENT_STARTERS: &[&str] = &[
    "DELETE", "UPDATE", "INSERT", "MERGE", "DROP", "TRUNCATE", "ALTER", "CREATE", "EXEC",
    "EXECUTE", "GRANT", "REVOKE",
];

const DEFINITION_KINDS: &[&str] = &["PROCEDURE", "PROC", "FUNCTION", "TRIGGER", "VIEW"];

const DEFINITION_LOOKAHEAD: usize = 4;

const READ_ONLY_STARTERS: &[&str] = &[
    "SELECT", "WITH", "SHOW", "DESCRIBE", "DESC", "EXPLAIN", "USE", "SET",
];

pub fn analyze(sql: &str, dialect: &dyn Dialect, production: bool) -> Vec<GuardWarning> {
    let warnings = match Parser::parse_sql(dialect, sql) {
        Ok(statements) => analyze_statements(&statements, production),
        Err(_) => analyze_tokens(sql, dialect, production),
    };
    dedupe(warnings)
}

fn dedupe(warnings: Vec<GuardWarning>) -> Vec<GuardWarning> {
    let mut unique: Vec<GuardWarning> = Vec::new();
    for warning in warnings {
        if !unique.contains(&warning) {
            unique.push(warning);
        }
    }
    unique
}

fn message(kind: GuardKind) -> &'static str {
    match kind {
        GuardKind::DeleteWithoutWhere => "DELETE without WHERE removes every row in the table.",
        GuardKind::UpdateWithoutWhere => "UPDATE without WHERE changes every row in the table.",
        GuardKind::Drop => "DROP permanently removes a database object.",
        GuardKind::Truncate => "TRUNCATE removes every row in the table and cannot be rolled back.",
        GuardKind::Alter => "ALTER changes the structure of a database object.",
        GuardKind::ProductionWrite => "This statement modifies data on a production connection.",
        GuardKind::Unanalyzable => {
            "The SQL could not be analyzed, so it is treated as unsafe on a production connection."
        }
    }
}

fn warning(kind: GuardKind, statement: &str) -> GuardWarning {
    GuardWarning {
        kind,
        statement: truncate(statement.trim()),
        message: message(kind).to_owned(),
    }
}

fn truncate(text: &str) -> String {
    if text.chars().count() <= STATEMENT_CHAR_LIMIT {
        return text.to_owned();
    }
    let mut cut: String = text.chars().take(STATEMENT_CHAR_LIMIT).collect();
    cut.push('…');
    cut
}

#[derive(Default)]
struct Findings {
    kinds: Vec<GuardKind>,
    write: bool,
}

impl Findings {
    fn flag(&mut self, kind: GuardKind) {
        if !self.kinds.contains(&kind) {
            self.kinds.push(kind);
        }
    }
}

fn analyze_statements(statements: &[Statement], production: bool) -> Vec<GuardWarning> {
    let mut warnings = Vec::new();
    for statement in statements {
        let mut findings = Findings::default();
        scan_statement(statement, &mut findings);
        if production && findings.write {
            findings.flag(GuardKind::ProductionWrite);
        }
        if findings.kinds.is_empty() {
            continue;
        }
        let text = statement.to_string();
        warnings.extend(findings.kinds.iter().map(|kind| warning(*kind, &text)));
    }
    warnings
}

fn scan_statement(statement: &Statement, findings: &mut Findings) {
    match statement {
        Statement::Delete(delete) => {
            findings.write = true;
            if delete.selection.is_none() {
                findings.flag(GuardKind::DeleteWithoutWhere);
            }
        }
        Statement::Update(update) => {
            findings.write = true;
            if update.selection.is_none() {
                findings.flag(GuardKind::UpdateWithoutWhere);
            }
        }
        Statement::Truncate(_) => {
            findings.write = true;
            findings.flag(GuardKind::Truncate);
        }
        Statement::Query(query) => scan_query(query, findings),
        Statement::Explain {
            analyze: true,
            statement,
            ..
        } => scan_statement(statement, findings),
        Statement::If(branch) => {
            scan_block(&branch.if_block, findings);
            for block in &branch.elseif_blocks {
                scan_block(block, findings);
            }
            if let Some(block) = &branch.else_block {
                scan_block(block, findings);
            }
        }
        Statement::While(looped) => scan_block(&looped.while_block, findings),
        Statement::Case(case) => {
            for block in &case.when_blocks {
                scan_block(block, findings);
            }
            if let Some(block) = &case.else_block {
                scan_block(block, findings);
            }
        }
        Statement::StartTransaction {
            statements,
            exception,
            ..
        } => {
            findings.write = true;
            scan_all(statements, findings);
            for handler in exception.iter().flatten() {
                scan_all(&handler.statements, findings);
            }
        }
        Statement::Explain { .. }
        | Statement::ExplainTable { .. }
        | Statement::Use(_)
        | Statement::Set(_) => {}
        other if is_show(other) => {}
        other => {
            findings.write = true;
            match first_word(&other.to_string()).as_str() {
                "DROP" => findings.flag(GuardKind::Drop),
                "ALTER" => findings.flag(GuardKind::Alter),
                _ => {}
            }
        }
    }
}

fn scan_block(block: &ConditionalStatementBlock, findings: &mut Findings) {
    scan_all(block.statements(), findings);
}

fn scan_all(statements: &[Statement], findings: &mut Findings) {
    for statement in statements {
        scan_statement(statement, findings);
    }
}

fn is_show(statement: &Statement) -> bool {
    matches!(
        statement,
        Statement::ShowFunctions { .. }
            | Statement::ShowVariable { .. }
            | Statement::ShowStatus { .. }
            | Statement::ShowVariables { .. }
            | Statement::ShowCreate { .. }
            | Statement::ShowColumns { .. }
            | Statement::ShowCatalogs { .. }
            | Statement::ShowDatabases { .. }
            | Statement::ShowProcessList { .. }
            | Statement::ShowSchemas { .. }
            | Statement::ShowCharset(_)
            | Statement::ShowObjects(_)
            | Statement::ShowTables { .. }
            | Statement::ShowViews { .. }
            | Statement::ShowCollation { .. }
    )
}

fn first_word(text: &str) -> String {
    text.split_whitespace()
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase()
}

fn scan_query(query: &Query, findings: &mut Findings) {
    if let Some(with) = &query.with {
        for cte in &with.cte_tables {
            scan_query(&cte.query, findings);
        }
    }
    scan_set_expr(&query.body, findings);
}

fn scan_set_expr(body: &SetExpr, findings: &mut Findings) {
    match body {
        SetExpr::Select(select) => {
            if select.into.is_some() {
                findings.write = true;
            }
        }
        SetExpr::Query(query) => scan_query(query, findings),
        SetExpr::SetOperation { left, right, .. } => {
            scan_set_expr(left, findings);
            scan_set_expr(right, findings);
        }
        SetExpr::Insert(_) | SetExpr::Merge(_) => findings.write = true,
        SetExpr::Update(statement) | SetExpr::Delete(statement) => {
            scan_statement(statement, findings);
        }
        SetExpr::Values(_) | SetExpr::Table(_) => {}
    }
}

struct Segment {
    text: String,
    first: Option<String>,
    group: usize,
    words: usize,
    definition: bool,
    tokens: usize,
    has_where: bool,
    has_into: bool,
}

impl Segment {
    fn new() -> Self {
        Self {
            text: String::new(),
            first: None,
            group: 0,
            words: 0,
            definition: false,
            tokens: 0,
            has_where: false,
            has_into: false,
        }
    }
}

impl Segment {
    fn splits_before(&self, word: &str) -> bool {
        self.tokens > 0 && !self.definition && SEGMENT_STARTERS.contains(&word)
    }

    fn starts_definition(&self, word: &str) -> bool {
        self.words <= DEFINITION_LOOKAHEAD
            && matches!(self.first.as_deref(), Some("CREATE" | "ALTER"))
            && DEFINITION_KINDS.contains(&word)
    }
}

fn analyze_tokens(sql: &str, dialect: &dyn Dialect, production: bool) -> Vec<GuardWarning> {
    let Ok(tokens) = Tokenizer::new(dialect, sql).tokenize() else {
        return if production {
            vec![warning(GuardKind::Unanalyzable, sql)]
        } else {
            Vec::new()
        };
    };
    let mut write_groups = Vec::new();
    let mut warnings = Vec::new();
    for segment in split_segments(&tokens) {
        for kind in classify_segment(&segment, production) {
            if kind == GuardKind::ProductionWrite {
                if write_groups.contains(&segment.group) {
                    continue;
                }
                write_groups.push(segment.group);
            }
            warnings.push(warning(kind, &segment.text));
        }
    }
    warnings
}

fn split_segments(tokens: &[Token]) -> Vec<Segment> {
    let mut segments = Vec::new();
    let mut current = Segment::new();
    let mut depth = 0usize;
    let mut group = 0usize;
    for token in tokens {
        match token {
            Token::SemiColon => {
                flush(&mut segments, &mut current);
                depth = 0;
                group += 1;
                current.group = group;
                continue;
            }
            Token::LParen | Token::LBracket => depth += 1,
            Token::RParen | Token::RBracket => depth = depth.saturating_sub(1),
            Token::Word(word) if word.quote_style.is_none() => {
                let upper = word.value.to_ascii_uppercase();
                if depth == 0 && current.splits_before(&upper) {
                    flush(&mut segments, &mut current);
                }
                current.words += 1;
                if depth == 0 {
                    current.has_where |= upper == "WHERE";
                    current.has_into |= upper == "INTO";
                    current.definition |= current.starts_definition(&upper);
                }
                if current.tokens == 0 {
                    current.first = Some(upper);
                }
            }
            _ => {}
        }
        if !matches!(token, Token::Whitespace(_)) {
            current.tokens += 1;
        }
        current.text.push_str(&token.to_string());
    }
    flush(&mut segments, &mut current);
    segments
}

fn flush(segments: &mut Vec<Segment>, current: &mut Segment) {
    let group = current.group;
    let done = std::mem::replace(current, Segment::new());
    current.group = group;
    if done.tokens > 0 {
        segments.push(done);
    }
}

fn classify_segment(segment: &Segment, production: bool) -> Vec<GuardKind> {
    let first = segment.first.as_deref();
    let mut kinds = Vec::new();
    match first {
        Some("DELETE") if !segment.has_where => kinds.push(GuardKind::DeleteWithoutWhere),
        Some("UPDATE") if !segment.has_where => kinds.push(GuardKind::UpdateWithoutWhere),
        Some("DROP") => kinds.push(GuardKind::Drop),
        Some("TRUNCATE") => kinds.push(GuardKind::Truncate),
        Some("ALTER") => kinds.push(GuardKind::Alter),
        _ => {}
    }
    if production && !is_read_only(first, segment.has_into) {
        kinds.push(GuardKind::ProductionWrite);
    }
    kinds
}

fn is_read_only(first: Option<&str>, has_into: bool) -> bool {
    match first {
        Some(word) if READ_ONLY_STARTERS.contains(&word) => {
            !(has_into && matches!(word, "SELECT" | "WITH"))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use sqlparser::dialect::{MsSqlDialect, MySqlDialect};

    use super::*;

    fn dialects() -> Vec<(&'static str, &'static dyn Dialect)> {
        vec![("mysql", &MySqlDialect {}), ("mssql", &MsSqlDialect {})]
    }

    fn kinds(sql: &str, dialect: &dyn Dialect, production: bool) -> Vec<GuardKind> {
        analyze(sql, dialect, production)
            .into_iter()
            .map(|warning| warning.kind)
            .collect()
    }

    fn assert_kinds(sql: &str, production: bool, expected: &[GuardKind]) {
        for (name, dialect) in dialects() {
            assert_eq!(kinds(sql, dialect, production), expected, "{name}: {sql}");
        }
    }

    #[test]
    fn safe_statements_have_no_warnings() {
        for sql in [
            "DELETE FROM t WHERE id = 1",
            "-- DELETE FROM t\nSELECT 1",
            "SELECT 'UPDATE t SET a=1'",
            "SELECT 1 /* DROP TABLE t */",
            "SELECT [delete] FROM t",
            "",
            "-- only a comment",
        ] {
            assert_kinds(sql, false, &[]);
        }
    }

    #[test]
    fn dangerous_statements_are_flagged() {
        let cases = [
            ("DELETE FROM t", GuardKind::DeleteWithoutWhere),
            ("UPDATE t SET a = 1", GuardKind::UpdateWithoutWhere),
            ("DROP TABLE t", GuardKind::Drop),
            ("DROP DATABASE x", GuardKind::Drop),
            ("DROP VIEW v", GuardKind::Drop),
            ("DROP INDEX i ON t", GuardKind::Drop),
            ("TRUNCATE TABLE t", GuardKind::Truncate),
            ("ALTER TABLE t ADD c INT", GuardKind::Alter),
        ];
        for (sql, kind) in cases {
            assert_kinds(sql, false, &[kind]);
        }
    }

    #[test]
    fn cte_wrapped_dml_is_flagged() {
        assert_kinds(
            "WITH x AS (SELECT 1 AS id) DELETE FROM t",
            false,
            &[GuardKind::DeleteWithoutWhere],
        );
        assert_kinds(
            "WITH x AS (SELECT 1 AS id) UPDATE t SET a = 1",
            false,
            &[GuardKind::UpdateWithoutWhere],
        );
    }

    #[test]
    fn multi_statement_script_flags_only_the_dangerous_one() {
        for (name, dialect) in dialects() {
            let warnings = analyze(
                "SELECT 1; DELETE FROM t; UPDATE t SET a=1 WHERE id=2",
                dialect,
                false,
            );
            assert_eq!(warnings.len(), 1, "{name}");
            assert_eq!(warnings[0].kind, GuardKind::DeleteWithoutWhere);
            assert_eq!(warnings[0].statement, "DELETE FROM t");
        }
    }

    #[test]
    fn mssql_batch_without_semicolons_is_split() {
        let found = kinds(
            "DELETE FROM a WHERE id = 1 UPDATE b SET y = 1",
            &MsSqlDialect {},
            false,
        );
        assert_eq!(found, vec![GuardKind::UpdateWithoutWhere]);
    }

    #[test]
    fn production_flags_writes_but_not_reads() {
        for sql in ["INSERT INTO t VALUES (1)", "EXEC dbo.p"] {
            assert_kinds(sql, true, &[GuardKind::ProductionWrite]);
        }
        for sql in [
            "SELECT * FROM t",
            "WITH x AS (SELECT 1) SELECT * FROM x",
            "USE db",
        ] {
            assert_kinds(sql, true, &[]);
        }
        assert_eq!(kinds("SHOW TABLES", &MySqlDialect {}, true), vec![]);
    }

    #[test]
    fn production_select_into_is_a_write() {
        assert_kinds(
            "SELECT a INTO new_t FROM t",
            true,
            &[GuardKind::ProductionWrite],
        );
    }

    #[test]
    fn production_adds_write_warning_next_to_specific_one() {
        assert_kinds(
            "DELETE FROM t",
            true,
            &[GuardKind::DeleteWithoutWhere, GuardKind::ProductionWrite],
        );
        assert_kinds(
            "DROP TABLE t",
            true,
            &[GuardKind::Drop, GuardKind::ProductionWrite],
        );
    }

    #[test]
    fn non_production_ignores_plain_writes() {
        assert_kinds("INSERT INTO t VALUES (1)", false, &[]);
        assert_kinds("DELETE FROM t WHERE id = 1", false, &[]);
    }

    #[test]
    fn unparseable_statements_fall_back_to_tokens() {
        for (name, dialect) in dialects() {
            assert!(Parser::parse_sql(dialect, "DELETE FROM t LIMIT").is_err());
            let cases = [
                (
                    "DELETE FROM t LIMIT",
                    false,
                    vec![GuardKind::DeleteWithoutWhere],
                ),
                ("FOO BAR; DELETE FROM t WHERE id = 1 LIMIT", false, vec![]),
                (
                    "FOO BAR; UPDATE t SET a = 1 LIMIT",
                    false,
                    vec![GuardKind::UpdateWithoutWhere],
                ),
                ("FOO BAR", true, vec![GuardKind::ProductionWrite]),
                ("SELECT 1 FOO BAR", true, vec![]),
            ];
            for (sql, production, expected) in cases {
                assert_eq!(kinds(sql, dialect, production), expected, "{name}: {sql}");
            }
        }
    }

    #[test]
    fn fallback_ignores_keywords_in_comments_strings_and_subqueries() {
        let sql = "SELECT 'DROP TABLE t' /* DELETE FROM t */ -- UPDATE t SET a = 1\n FOO BAR";
        assert_kinds(sql, false, &[]);
        let nested = "DELETE FROM t USING (SELECT 1 WHERE 1 = 1) s LIMIT";
        assert_kinds(nested, false, &[GuardKind::DeleteWithoutWhere]);
    }

    #[test]
    fn fallback_splits_cte_dml_and_select_into_on_production() {
        assert_kinds(
            "WITH x AS (SELECT 1) FOO DELETE FROM t",
            false,
            &[GuardKind::DeleteWithoutWhere],
        );
        assert_kinds(
            "SELECT a INTO new_t FROM t FOO",
            true,
            &[GuardKind::ProductionWrite],
        );
    }

    #[test]
    fn tokenizer_failure_is_unanalyzable_only_on_production() {
        assert_kinds("SELECT 'oops", true, &[GuardKind::Unanalyzable]);
        assert_kinds("SELECT 'oops", false, &[]);
    }

    #[test]
    fn control_flow_bodies_are_scanned() {
        let cases = [
            ("IF 1=1 DELETE FROM t", GuardKind::DeleteWithoutWhere),
            ("IF 1=1 UPDATE t SET a=1", GuardKind::UpdateWithoutWhere),
            ("IF 1=1 DROP TABLE t", GuardKind::Drop),
            ("IF 1=1 TRUNCATE TABLE t", GuardKind::Truncate),
            ("IF 1=1 ALTER TABLE t ADD c INT", GuardKind::Alter),
            (
                "IF 1=1 SELECT 1 ELSE DELETE FROM t",
                GuardKind::DeleteWithoutWhere,
            ),
            (
                "IF 1=1 BEGIN DELETE FROM t END",
                GuardKind::DeleteWithoutWhere,
            ),
            (
                "IF 1=1 BEGIN IF 2=2 BEGIN WHILE 1=1 BEGIN DELETE FROM t END END END",
                GuardKind::DeleteWithoutWhere,
            ),
            (
                "IF 1=1 SELECT 1 ELSE IF 2=2 BEGIN UPDATE t SET a=1 END",
                GuardKind::UpdateWithoutWhere,
            ),
            ("WHILE 1=1 DELETE FROM t", GuardKind::DeleteWithoutWhere),
            (
                "BEGIN TRY DELETE FROM t END TRY BEGIN CATCH SELECT 1 END CATCH",
                GuardKind::DeleteWithoutWhere,
            ),
        ];
        for (sql, kind) in cases {
            let found = kinds(sql, &MsSqlDialect {}, false);
            assert!(found.contains(&kind), "{sql}: {found:?}");
        }
    }

    #[test]
    fn control_flow_with_safe_bodies_is_clean() {
        for sql in [
            "IF 1=1 DELETE FROM t WHERE id = 1",
            "IF 1=1 BEGIN SELECT 1 END ELSE SELECT 2",
        ] {
            assert_eq!(kinds(sql, &MsSqlDialect {}, false), vec![], "{sql}");
        }
    }

    #[test]
    fn definitions_are_not_scanned_for_dml() {
        for sql in [
            "CREATE PROCEDURE p AS DELETE FROM t",
            "CREATE PROCEDURE p AS BEGIN DELETE FROM t END",
        ] {
            assert_eq!(kinds(sql, &MsSqlDialect {}, false), vec![], "{sql}");
        }
        assert_eq!(
            kinds(
                "CREATE PROCEDURE p AS DELETE FROM t",
                &MsSqlDialect {},
                true
            ),
            vec![GuardKind::ProductionWrite]
        );
    }

    #[test]
    fn warnings_are_deduplicated_per_statement() {
        for (name, dialect) in dialects() {
            let found = kinds("IF EXISTS(SELECT 1) DELETE FROM t", dialect, true);
            let writes = found
                .iter()
                .filter(|kind| **kind == GuardKind::ProductionWrite)
                .count();
            assert_eq!(writes, 1, "{name}: {found:?}");
            assert!(found.contains(&GuardKind::DeleteWithoutWhere), "{name}");
        }
        let repeated = kinds(
            "WITH a AS (DELETE FROM t RETURNING 1), b AS (DELETE FROM t RETURNING 1) SELECT 1",
            &MySqlDialect {},
            true,
        );
        let mut unique = repeated.clone();
        unique.dedup();
        assert_eq!(repeated, unique);
        let fallback = kinds("FOO BAR BAZ; FOO BAR", &MySqlDialect {}, true);
        assert_eq!(fallback.len(), 2);
    }

    #[test]
    fn long_statements_are_truncated() {
        let sql = format!("DELETE FROM {}", "t".repeat(400));
        let warnings = analyze(&sql, &MySqlDialect {}, false);
        assert_eq!(warnings[0].statement.chars().count(), 301);
        assert!(warnings[0].statement.ends_with('…'));
    }
}

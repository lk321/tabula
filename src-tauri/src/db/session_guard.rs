use sqlparser::dialect::Dialect;
use sqlparser::tokenizer::{Token, Tokenizer};

use crate::error::{AppError, AppResult};

const CONTROL_MESSAGE: &str = "Use the Commit and Rollback buttons to end a manual transaction.";
const IMPLICIT_COMMIT_MESSAGE: &str =
    "This statement commits the transaction implicitly in MySQL; run it in Auto mode.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionFlavor {
    MySql,
    Mssql,
    Postgres,
    Sqlite,
}

fn words(sql: &str, dialect: &dyn Dialect) -> Option<Vec<Option<String>>> {
    let tokens = Tokenizer::new(dialect, sql).tokenize().ok()?;
    let mut out = Vec::new();
    for token in tokens {
        match token {
            Token::Whitespace(_) => {}
            Token::Word(word) if word.quote_style.is_none() => {
                out.push(Some(word.value.to_ascii_uppercase()));
            }
            Token::SemiColon => out.push(None),
            _ => out.push(Some(String::new())),
        }
    }
    Some(out)
}

fn starts(statement: &[&str], keywords: &[&str]) -> bool {
    statement.len() >= keywords.len() && statement.iter().zip(keywords).all(|(a, b)| a == b)
}

fn skip_noise<'a>(statement: &'a [&'a str]) -> &'a [&'a str] {
    let skip = statement
        .iter()
        .take_while(|word| matches!(**word, "WORK" | "TRANSACTION" | "TRAN"))
        .count();
    &statement[skip..]
}

fn is_transaction_control(statement: &[&str], flavor: SessionFlavor) -> bool {
    let Some(first) = statement.first() else {
        return false;
    };
    let rest = &statement[1..];
    match *first {
        "COMMIT" | "ABORT" => true,
        "END" => flavor != SessionFlavor::Mssql,
        "BEGIN" => {
            flavor != SessionFlavor::Mssql
                || matches!(
                    rest.first(),
                    Some(&("TRAN" | "TRANSACTION" | "DISTRIBUTED"))
                )
        }
        "START" => starts(statement, &["START", "TRANSACTION"]),
        "PREPARE" => starts(statement, &["PREPARE", "TRANSACTION"]),
        "ROLLBACK" => {
            let tail = skip_noise(rest);
            match flavor {
                SessionFlavor::Mssql => tail.first().is_none_or(|word| word.is_empty()),
                _ => tail.first() != Some(&"TO"),
            }
        }
        "SET" => rest
            .iter()
            .any(|word| matches!(variable_name(word), "AUTOCOMMIT" | "IMPLICIT_TRANSACTIONS")),
        _ => false,
    }
}

fn variable_name(word: &str) -> &str {
    let bare = word.trim_start_matches('@');
    ["SESSION.", "GLOBAL.", "LOCAL.", "PERSIST."]
        .iter()
        .find_map(|prefix| bare.strip_prefix(prefix))
        .unwrap_or(bare)
}

fn dynamic_sql(sql: &str, dialect: &dyn Dialect) -> Vec<String> {
    let Ok(tokens) = Tokenizer::new(dialect, sql).tokenize() else {
        return Vec::new();
    };
    let executes = tokens.iter().any(|token| {
        matches!(token, Token::Word(word) if word.quote_style.is_none()
            && matches!(word.value.to_ascii_uppercase().as_str(), "EXEC" | "EXECUTE" | "SP_EXECUTESQL"))
    });
    if !executes {
        return Vec::new();
    }
    tokens
        .into_iter()
        .filter_map(|token| match token {
            Token::SingleQuotedString(text) | Token::NationalStringLiteral(text) => Some(text),
            _ => None,
        })
        .collect()
}

fn commits_implicitly(statement: &[&str]) -> bool {
    let Some(first) = statement.first() else {
        return false;
    };
    match *first {
        "CREATE" | "DROP" => statement.get(1) != Some(&"TEMPORARY"),
        "ALTER" | "RENAME" | "TRUNCATE" | "LOCK" | "UNLOCK" | "GRANT" | "REVOKE" | "ANALYZE"
        | "OPTIMIZE" | "REPAIR" | "FLUSH" | "RESET" | "INSTALL" | "UNINSTALL" | "CACHE"
        | "CHANGE" => true,
        "SET" => statement.get(1) == Some(&"PASSWORD"),
        "START" | "STOP" => matches!(
            statement.get(1),
            Some(&("REPLICA" | "SLAVE" | "GROUP_REPLICATION"))
        ),
        "LOAD" => statement.get(1) == Some(&"INDEX"),
        _ => false,
    }
}

fn fallback_rejects(sql: &str) -> bool {
    let first = sql
        .trim_start()
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    matches!(
        first.as_str(),
        "COMMIT" | "ROLLBACK" | "BEGIN" | "START" | "END" | "ABORT" | "SET" | "PREPARE"
    )
}

pub fn check_session_sql(sql: &str, dialect: &dyn Dialect, flavor: SessionFlavor) -> AppResult<()> {
    if flavor == SessionFlavor::Mssql {
        for inner in dynamic_sql(sql, dialect) {
            check_session_sql(&inner, dialect, flavor)?;
        }
    }
    let Some(tokens) = words(sql, dialect) else {
        return if fallback_rejects(sql) {
            Err(AppError::query(CONTROL_MESSAGE))
        } else {
            Ok(())
        };
    };
    let mut statements: Vec<Vec<&str>> = vec![Vec::new()];
    for token in &tokens {
        match token {
            None => statements.push(Vec::new()),
            Some(word) => {
                if let Some(current) = statements.last_mut() {
                    current.push(word.as_str());
                }
            }
        }
    }
    for statement in &statements {
        let candidates: Vec<&[&str]> = if flavor == SessionFlavor::Mssql {
            (0..statement.len()).map(|i| &statement[i..]).collect()
        } else {
            vec![statement.as_slice()]
        };
        if candidates
            .iter()
            .any(|candidate| is_transaction_control(candidate, flavor))
        {
            return Err(AppError::query(CONTROL_MESSAGE));
        }
        if flavor == SessionFlavor::MySql && commits_implicitly(statement) {
            return Err(AppError::query(IMPLICIT_COMMIT_MESSAGE));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlparser::dialect::{MsSqlDialect, MySqlDialect, PostgreSqlDialect, SQLiteDialect};

    fn mysql(sql: &str) -> AppResult<()> {
        check_session_sql(sql, &MySqlDialect {}, SessionFlavor::MySql)
    }

    fn pg(sql: &str) -> AppResult<()> {
        check_session_sql(sql, &PostgreSqlDialect {}, SessionFlavor::Postgres)
    }

    fn mssql(sql: &str) -> AppResult<()> {
        check_session_sql(sql, &MsSqlDialect {}, SessionFlavor::Mssql)
    }

    fn sqlite(sql: &str) -> AppResult<()> {
        check_session_sql(sql, &SQLiteDialect {}, SessionFlavor::Sqlite)
    }

    #[test]
    fn rejects_transaction_control_on_every_dialect() {
        for sql in [
            "COMMIT",
            "commit work",
            "ROLLBACK",
            "rollback transaction",
            "BEGIN",
            "START TRANSACTION",
            "SET autocommit = 1",
            "INSERT INTO t VALUES (1); COMMIT",
            "/* hi */ -- x\nROLLBACK",
        ] {
            assert!(mysql(sql).is_err(), "mysql {sql}");
        }
        for sql in [
            "COMMIT",
            "END",
            "ABORT",
            "BEGIN",
            "ROLLBACK",
            "COMMIT PREPARED 'x'",
            "ROLLBACK PREPARED 'x'",
            "PREPARE TRANSACTION 'x'",
            "START TRANSACTION",
            "select 1; end work",
        ] {
            assert!(pg(sql).is_err(), "pg {sql}");
        }
        for sql in [
            "COMMIT",
            "END",
            "BEGIN",
            "ROLLBACK",
            "BEGIN IMMEDIATE",
            "select 1; commit",
        ] {
            assert!(sqlite(sql).is_err(), "sqlite {sql}");
        }
        for sql in [
            "COMMIT TRAN",
            "ROLLBACK TRANSACTION",
            "BEGIN TRAN",
            "BEGIN TRANSACTION x",
            "SET IMPLICIT_TRANSACTIONS OFF",
            "INSERT INTO t VALUES (1)\nCOMMIT",
            "UPDATE t SET a = 1 ROLLBACK",
        ] {
            assert!(mssql(sql).is_err(), "mssql {sql}");
        }
    }

    #[test]
    fn allows_savepoints_and_ordinary_statements() {
        for sql in [
            "SAVEPOINT s1",
            "ROLLBACK TO SAVEPOINT s1",
            "ROLLBACK TO s1",
            "ROLLBACK WORK TO SAVEPOINT s1",
            "RELEASE SAVEPOINT s1",
            "SELECT 1",
        ] {
            assert!(mysql(sql).is_ok(), "mysql {sql}");
            assert!(pg(sql).is_ok(), "pg {sql}");
            assert!(sqlite(sql).is_ok(), "sqlite {sql}");
        }
        for sql in [
            "SAVE TRAN s1",
            "ROLLBACK TRAN s1",
            "ROLLBACK TRANSACTION s1",
            "BEGIN TRY SELECT 1 END TRY BEGIN CATCH SELECT 2 END CATCH",
            "SELECT 1",
        ] {
            assert!(mssql(sql).is_ok(), "mssql {sql}");
        }
    }

    #[test]
    fn ignores_keywords_in_comments_strings_and_identifiers() {
        let sql = "SELECT 'commit; rollback', \"begin\" /* COMMIT */ FROM t -- ROLLBACK\n";
        assert!(mysql(sql).is_ok());
        assert!(pg(sql).is_ok());
        assert!(sqlite(sql).is_ok());
        assert!(mssql("SELECT 'COMMIT', [rollback] FROM t /* BEGIN TRAN */").is_ok());
        assert!(pg("INSERT INTO log VALUES ('end'); SELECT commit_count FROM t").is_ok());
    }

    #[test]
    fn mysql_rejects_implicit_commit_statements_only() {
        for sql in [
            "CREATE TABLE t (a INT)",
            "ALTER TABLE t ADD b INT",
            "DROP TABLE t",
            "RENAME TABLE a TO b",
            "TRUNCATE TABLE t",
            "LOCK TABLES t WRITE",
            "GRANT ALL ON *.* TO x",
            "INSERT INTO t VALUES (1); CREATE INDEX i ON t (a)",
        ] {
            let error = mysql(sql).unwrap_err().to_string();
            assert!(error.contains("implicitly"), "{sql}: {error}");
        }
        assert!(mysql("CREATE TEMPORARY TABLE t (a INT)").is_ok());
        assert!(mysql("DROP TEMPORARY TABLE t").is_ok());
        assert!(mysql("INSERT INTO t VALUES (1)").is_ok());
        assert!(pg("CREATE TABLE t (a INT)").is_ok());
        assert!(mssql("CREATE TABLE t (a INT)").is_ok());
        assert!(sqlite("DROP TABLE t").is_ok());
    }

    #[test]
    fn fails_closed_when_text_cannot_be_tokenized() {
        assert!(pg("COMMIT 'unterminated").is_err());
        assert!(pg("SELECT 'unterminated").is_ok());
    }

    #[test]
    fn rejects_prefixed_autocommit_variables() {
        assert!(mysql("SET @@autocommit=1").is_err());
        assert!(mysql("SET @@session.autocommit = 1").is_err());
        assert!(mysql("SET @@SESSION.AUTOCOMMIT=0").is_err());
        assert!(mysql("SET @autocommit_note = 1").is_ok());
    }

    #[test]
    fn rejects_dynamic_sql_that_ends_the_transaction() {
        assert!(mssql("EXEC('COMMIT')").is_err());
        assert!(mssql("EXEC sp_executesql N'COMMIT TRAN'").is_err());
        assert!(mssql("EXECUTE ('ROLLBACK TRANSACTION')").is_err());
        assert!(mssql("EXEC('SELECT 1')").is_ok());
        assert!(mssql("EXEC sp_executesql N'UPDATE t SET note = ''commit'' WHERE id = 1'").is_ok());
        assert!(mssql("SELECT 'COMMIT' AS word").is_ok());
    }
}

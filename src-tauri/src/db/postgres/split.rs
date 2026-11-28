use sqlparser::dialect::PostgreSqlDialect;
use sqlparser::tokenizer::{Token, Tokenizer};

pub fn split_statements(sql: &str) -> Vec<&str> {
    let dialect = PostgreSqlDialect {};
    let Ok(tokens) = Tokenizer::new(&dialect, sql).tokenize_with_location() else {
        return vec![sql];
    };
    let line_starts = line_starts(sql);
    let offset = |line: u64, column: u64| -> usize {
        let Some(&start) = usize::try_from(line.saturating_sub(1))
            .ok()
            .and_then(|index| line_starts.get(index))
        else {
            return sql.len();
        };
        let skip = usize::try_from(column.saturating_sub(1)).unwrap_or(usize::MAX);
        sql[start..]
            .char_indices()
            .nth(skip)
            .map_or(sql.len(), |(index, _)| start + index)
    };
    let mut statements = Vec::new();
    let mut current: Option<(usize, usize)> = None;
    for token in &tokens {
        match &token.token {
            Token::Whitespace(_) | Token::EOF => {}
            Token::SemiColon => {
                if let Some((start, end)) = current.take() {
                    statements.push(&sql[start..end]);
                }
            }
            _ => {
                let start = offset(token.span.start.line, token.span.start.column);
                let end = offset(token.span.end.line, token.span.end.column);
                let first = current.map_or(start, |(first, _)| first);
                current = Some((first, end));
            }
        }
    }
    if let Some((start, end)) = current {
        statements.push(&sql[start..end]);
    }
    statements
}

fn line_starts(sql: &str) -> Vec<usize> {
    let mut starts = vec![0];
    starts.extend(sql.match_indices('\n').map(|(index, _)| index + 1));
    starts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_on_top_level_semicolons_only() {
        let sql = "SELECT 'a;b'; -- note; here\nINSERT INTO t VALUES ($$x;y$$);\n\nSELECT 1";
        assert_eq!(
            split_statements(sql),
            vec!["SELECT 'a;b'", "INSERT INTO t VALUES ($$x;y$$)", "SELECT 1"]
        );
    }

    #[test]
    fn ignores_empty_and_comment_only_chunks() {
        assert_eq!(
            split_statements(" ; /* nothing */ ;\n-- end"),
            Vec::<&str>::new()
        );
    }

    #[test]
    fn keeps_multibyte_text_intact() {
        let sql = "SELECT 'ñandú';\nSELECT 'ü'";
        assert_eq!(split_statements(sql), vec!["SELECT 'ñandú'", "SELECT 'ü'"]);
    }

    #[test]
    fn unterminated_string_falls_back_to_whole_input() {
        assert_eq!(
            split_statements("SELECT 'oops; SELECT 2"),
            vec!["SELECT 'oops; SELECT 2"]
        );
    }
}

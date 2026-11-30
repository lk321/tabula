use std::any::TypeId;

use serde::Serialize;
use sqlparser::ast::{
    Expr, GroupByExpr, Ident, ObjectName, Query, Select, SelectItem,
    SelectItemQualifiedWildcardKind, SetExpr, Statement, TableFactor, WildcardAdditionalOptions,
};
use sqlparser::dialect::{Dialect, PostgreSqlDialect};
use sqlparser::parser::Parser;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectSource {
    pub table: Vec<String>,
    pub wildcard: bool,
    pub columns: Vec<String>,
    pub aliases: Vec<String>,
}

struct Names {
    fold: bool,
    qualifier: String,
}

impl Names {
    fn of(&self, ident: &Ident) -> String {
        if self.fold && ident.quote_style.is_none() {
            ident.value.to_lowercase()
        } else {
            ident.value.clone()
        }
    }

    fn qualifies(&self, ident: &Ident) -> bool {
        self.of(ident).eq_ignore_ascii_case(&self.qualifier)
    }

    fn column(&self, expr: &Expr) -> Option<String> {
        match expr {
            Expr::Identifier(ident) => Some(self.of(ident)),
            Expr::CompoundIdentifier(parts) => match parts.as_slice() {
                [prefix, name] if self.qualifies(prefix) => Some(self.of(name)),
                _ => None,
            },
            _ => None,
        }
    }
}

pub fn select_source(sql: &str, dialect: &dyn Dialect) -> Option<SelectSource> {
    let statements = Parser::parse_sql(dialect, sql).ok()?;
    let [Statement::Query(query)] = statements.as_slice() else {
        return None;
    };
    let select = plain_select(query)?;
    let (name, alias) = single_table(select)?;
    let fold = dialect.dialect() == TypeId::of::<PostgreSqlDialect>();
    let mut names = Names {
        fold,
        qualifier: String::new(),
    };
    let table = name
        .0
        .iter()
        .map(|part| part.as_ident().map(|ident| names.of(ident)))
        .collect::<Option<Vec<_>>>()?;
    names.qualifier = match alias {
        Some(alias) => names.of(alias),
        None => table.last()?.clone(),
    };
    projection(select, &names, table)
}

fn plain_select(query: &Query) -> Option<&Select> {
    let simple = query.with.is_none()
        && query.fetch.is_none()
        && query.for_clause.is_none()
        && query.settings.is_none()
        && query.format_clause.is_none()
        && query.pipe_operators.is_empty();
    let SetExpr::Select(select) = query.body.as_ref() else {
        return None;
    };
    let ungrouped = matches!(&select.group_by, GroupByExpr::Expressions(exprs, mods) if exprs.is_empty() && mods.is_empty());
    let plain = select.distinct.is_none()
        && select.into.is_none()
        && select.exclude.is_none()
        && select.from.len() == 1
        && select.lateral_views.is_empty()
        && select.connect_by.is_empty()
        && ungrouped
        && select.cluster_by.is_empty()
        && select.distribute_by.is_empty()
        && select.sort_by.is_empty()
        && select.having.is_none()
        && select.named_window.is_empty()
        && select.qualify.is_none()
        && select.value_table_mode.is_none();
    (simple && plain).then_some(select.as_ref())
}

fn single_table(select: &Select) -> Option<(&ObjectName, Option<&Ident>)> {
    let from = select.from.first()?;
    if !from.joins.is_empty() {
        return None;
    }
    let TableFactor::Table {
        name,
        alias,
        args: None,
        version: None,
        with_ordinality: false,
        partitions,
        json_path: None,
        sample: None,
        ..
    } = &from.relation
    else {
        return None;
    };
    if !partitions.is_empty() {
        return None;
    }
    match alias {
        Some(alias) if !alias.columns.is_empty() => None,
        Some(alias) => Some((name, Some(&alias.name))),
        None => Some((name, None)),
    }
}

fn bare(options: &WildcardAdditionalOptions) -> bool {
    options.opt_ilike.is_none()
        && options.opt_exclude.is_none()
        && options.opt_except.is_none()
        && options.opt_replace.is_none()
        && options.opt_rename.is_none()
        && options.opt_alias.is_none()
}

fn projection(select: &Select, names: &Names, table: Vec<String>) -> Option<SelectSource> {
    let mut source = SelectSource {
        table,
        wildcard: false,
        columns: Vec::new(),
        aliases: Vec::new(),
    };
    for item in &select.projection {
        match item {
            SelectItem::Wildcard(options) if bare(options) => source.wildcard = true,
            SelectItem::QualifiedWildcard(
                SelectItemQualifiedWildcardKind::ObjectName(prefix),
                options,
            ) if bare(options) => {
                let [part] = prefix.0.as_slice() else {
                    return None;
                };
                if !names.qualifies(part.as_ident()?) {
                    return None;
                }
                source.wildcard = true;
            }
            SelectItem::Wildcard(_) | SelectItem::QualifiedWildcard(..) => return None,
            SelectItem::UnnamedExpr(expr) => source.columns.extend(names.column(expr)),
            SelectItem::ExprWithAlias { expr, alias } => {
                let alias = names.of(alias);
                if names.column(expr).as_deref() == Some(alias.as_str()) {
                    source.columns.push(alias);
                } else {
                    source.aliases.push(alias);
                }
            }
            SelectItem::ExprWithAliases { aliases, .. } => {
                source
                    .aliases
                    .extend(aliases.iter().map(|alias| names.of(alias)));
            }
        }
    }
    Some(source)
}

#[cfg(test)]
mod tests {
    use sqlparser::dialect::{MsSqlDialect, MySqlDialect, PostgreSqlDialect, SQLiteDialect};

    use super::*;

    fn pg(sql: &str) -> Option<SelectSource> {
        select_source(sql, &PostgreSqlDialect {})
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn accepts_single_table_selects() {
        let source = pg("SELECT * FROM Users WHERE id > 3 ORDER BY id LIMIT 10").unwrap();
        assert_eq!(source.table, strings(&["users"]));
        assert!(source.wildcard);

        let source =
            pg("select u.id, u.\"Name\", email AS email, upper(name) AS name from public.users u")
                .unwrap();
        assert_eq!(source.table, strings(&["public", "users"]));
        assert!(!source.wildcard);
        assert_eq!(source.columns, strings(&["id", "Name", "email"]));
        assert_eq!(source.aliases, strings(&["name"]));

        let source = select_source(
            "SELECT TOP 5 t.* FROM dbo.Orders t WITH (NOLOCK)",
            &MsSqlDialect {},
        )
        .unwrap();
        assert_eq!(source.table, strings(&["dbo", "Orders"]));
        assert!(source.wildcard);

        let source = select_source("SELECT ID, x FROM shop.Items", &MySqlDialect {}).unwrap();
        assert_eq!(source.columns, strings(&["ID", "x"]));

        assert!(select_source("SELECT * FROM t;", &SQLiteDialect {}).is_some());
    }

    #[test]
    fn rejects_anything_that_is_not_one_plain_table() {
        let rejected = [
            "SELECT * FROM a JOIN b ON a.id = b.id",
            "SELECT * FROM a, b",
            "SELECT DISTINCT name FROM a",
            "SELECT name, count(*) FROM a GROUP BY name",
            "SELECT * FROM a UNION SELECT * FROM b",
            "WITH x AS (SELECT 1) SELECT * FROM x",
            "SELECT * FROM (SELECT * FROM a) s",
            "SELECT * FROM generate_series(1, 3)",
            "SELECT * FROM a AS x(p, q)",
            "SELECT b.* FROM a",
            "SELECT * FROM a; SELECT * FROM b",
            "UPDATE a SET x = 1",
            "SELECT 1",
            "not sql",
        ];
        for sql in rejected {
            assert_eq!(pg(sql), None, "{sql}");
        }
    }

    #[test]
    fn expressions_and_foreign_qualifiers_are_not_columns() {
        let source = pg("SELECT id, x.name, name || 'a', id AS key FROM a").unwrap();
        assert_eq!(source.columns, strings(&["id"]));
        assert_eq!(source.aliases, strings(&["key"]));
    }
}

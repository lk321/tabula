use mongodb::bson::Bson;

use super::shell::ast::{MethodCall, Parsed, Statement};
use super::shell::parse_script;
use crate::db::types::{GuardKind, GuardWarning};

const STATEMENT_CHAR_LIMIT: usize = 300;

const READ_COMMANDS: &[&str] = &[
    "ping",
    "buildinfo",
    "serverstatus",
    "listcollections",
    "listdatabases",
    "listindexes",
    "dbstats",
    "collstats",
    "count",
    "find",
    "distinct",
    "hello",
    "ismaster",
    "connectionstatus",
    "hostinfo",
    "whatsmyuri",
    "getparameter",
];

pub fn analyze(text: &str, production: bool) -> Vec<GuardWarning> {
    let parsed = match parse_script(text) {
        Ok(parsed) => parsed,
        Err(_) if production => return vec![warning(GuardKind::Unanalyzable, text)],
        Err(_) => return Vec::new(),
    };
    let mut warnings: Vec<GuardWarning> = Vec::new();
    for statement in &parsed {
        for found in statement_warnings(statement, production) {
            if !warnings.contains(&found) {
                warnings.push(found);
            }
        }
    }
    warnings
}

fn statement_warnings(parsed: &Parsed, production: bool) -> Vec<GuardWarning> {
    let Statement::Call { chain, .. } = &parsed.statement else {
        return Vec::new();
    };
    let Some(call) = chain.first() else {
        return Vec::new();
    };
    let (kind, is_write) = classify(call);
    let mut kinds: Vec<GuardKind> = kind.into_iter().collect();
    if production && is_write {
        kinds.push(GuardKind::ProductionWrite);
    }
    kinds
        .into_iter()
        .map(|kind| warning(kind, &parsed.source))
        .collect()
}

fn classify(call: &MethodCall) -> (Option<GuardKind>, bool) {
    let filter_missing = || is_empty_filter(call.args.first());
    match call.name.as_str() {
        "deleteMany" | "deleteOne" => (
            filter_missing().then_some(GuardKind::DeleteWithoutWhere),
            true,
        ),
        "updateMany" | "updateOne" | "replaceOne" => (
            filter_missing().then_some(GuardKind::UpdateWithoutWhere),
            true,
        ),
        "drop" | "dropDatabase" | "dropIndex" | "dropIndexes" => (Some(GuardKind::Drop), true),
        "insertOne" | "insertMany" | "createIndex" => (None, true),
        "aggregate" => (None, pipeline_writes(call.args.first())),
        "runCommand" => classify_command(call.args.first()),
        _ => (None, false),
    }
}

fn classify_command(arg: Option<&Bson>) -> (Option<GuardKind>, bool) {
    let Some(Bson::Document(command)) = arg else {
        return (None, true);
    };
    let Some(name) = command.keys().next() else {
        return (None, true);
    };
    match name.as_str() {
        "drop" | "dropDatabase" | "dropIndexes" | "deleteIndexes" => (Some(GuardKind::Drop), true),
        "renameCollection" => (
            command
                .get_bool("dropTarget")
                .unwrap_or(false)
                .then_some(GuardKind::Drop),
            true,
        ),
        "delete" => (
            entries_missing_filter(command.get("deletes")).then_some(GuardKind::DeleteWithoutWhere),
            true,
        ),
        "update" => (
            entries_missing_filter(command.get("updates")).then_some(GuardKind::UpdateWithoutWhere),
            true,
        ),
        "findAndModify" | "findandmodify" => {
            let kind = if is_empty_filter(command.get("query")) {
                if command.get_bool("remove").unwrap_or(false) {
                    Some(GuardKind::DeleteWithoutWhere)
                } else {
                    Some(GuardKind::UpdateWithoutWhere)
                }
            } else {
                None
            };
            (kind, true)
        }
        "aggregate" => (None, pipeline_writes(command.get("pipeline"))),
        other => (
            None,
            !READ_COMMANDS.contains(&other.to_ascii_lowercase().as_str()),
        ),
    }
}

fn entries_missing_filter(entries: Option<&Bson>) -> bool {
    match entries {
        Some(Bson::Array(items)) => items.iter().any(|item| match item {
            Bson::Document(entry) => is_empty_filter(entry.get("q")),
            _ => true,
        }),
        _ => true,
    }
}

fn is_empty_filter(arg: Option<&Bson>) -> bool {
    match arg {
        None | Some(Bson::Null) => true,
        Some(Bson::Document(doc)) => doc.is_empty(),
        Some(_) => false,
    }
}

fn pipeline_writes(arg: Option<&Bson>) -> bool {
    let Some(Bson::Array(stages)) = arg else {
        return false;
    };
    stages.iter().any(|stage| match stage {
        Bson::Document(doc) => doc.contains_key("$out") || doc.contains_key("$merge"),
        _ => false,
    })
}

fn message(kind: GuardKind) -> &'static str {
    match kind {
        GuardKind::DeleteWithoutWhere => "Delete with an empty filter removes every document.",
        GuardKind::UpdateWithoutWhere => "Update with an empty filter changes every document.",
        GuardKind::Drop => "This operation permanently removes a collection, index or database.",
        GuardKind::ProductionWrite => "This operation modifies data on a production connection.",
        GuardKind::Unanalyzable => {
            "The script could not be analyzed, so it is treated as unsafe on a production connection."
        }
        GuardKind::Truncate | GuardKind::Alter => "This operation needs confirmation.",
    }
}

fn warning(kind: GuardKind, statement: &str) -> GuardWarning {
    let trimmed = statement.trim();
    let statement = if trimmed.chars().count() > STATEMENT_CHAR_LIMIT {
        let cut: String = trimmed.chars().take(STATEMENT_CHAR_LIMIT).collect();
        format!("{cut}...")
    } else {
        trimmed.to_owned()
    };
    GuardWarning {
        kind,
        statement,
        message: message(kind).to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str, production: bool) -> Vec<GuardKind> {
        analyze(text, production)
            .into_iter()
            .map(|w| w.kind)
            .collect()
    }

    #[test]
    fn reads_are_never_flagged() {
        for text in [
            "db.u.find({})",
            "db.u.find({a: 1}).sort({a: 1}).limit(3)",
            "db.u.findOne()",
            "db.u.aggregate([{$match: {a: 1}}])",
            "db.u.countDocuments({})",
            "db.u.estimatedDocumentCount()",
            "db.u.distinct('a')",
            "db.u.getIndexes()",
            "db.getCollectionNames()",
            "use other",
        ] {
            assert_eq!(kinds(text, true), [], "{text}");
            assert_eq!(kinds(text, false), [], "{text}");
        }
    }

    #[test]
    fn empty_or_missing_filters_are_flagged() {
        for text in [
            "db.u.deleteMany({})",
            "db.u.deleteMany()",
            "db.u.deleteOne({})",
        ] {
            assert_eq!(
                kinds(text, false),
                [GuardKind::DeleteWithoutWhere],
                "{text}"
            );
        }
        for text in [
            "db.u.updateMany({}, {$set: {a: 1}})",
            "db.u.updateOne({}, {$set: {a: 1}})",
            "db.u.replaceOne({}, {a: 1})",
            "db.u.updateMany()",
        ] {
            assert_eq!(
                kinds(text, false),
                [GuardKind::UpdateWithoutWhere],
                "{text}"
            );
        }
    }

    #[test]
    fn filtered_writes_pass_outside_production() {
        for text in [
            "db.u.deleteMany({a: 1})",
            "db.u.deleteOne({_id: 1})",
            "db.u.updateMany({a: 1}, {$set: {b: 2}})",
            "db.u.replaceOne({a: 1}, {a: 2})",
            "db.u.insertOne({a: 1})",
            "db.u.insertMany([{a: 1}])",
            "db.u.createIndex({a: 1})",
        ] {
            assert_eq!(kinds(text, false), [], "{text}");
        }
    }

    #[test]
    fn drops_are_always_flagged() {
        for text in [
            "db.u.drop()",
            "db.dropDatabase()",
            "db.u.dropIndex('a_1')",
            "db.runCommand({drop: 'u'})",
            "db.runCommand({dropDatabase: 1})",
        ] {
            assert_eq!(kinds(text, false), [GuardKind::Drop], "{text}");
        }
    }

    #[test]
    fn production_flags_every_write() {
        for text in [
            "db.u.insertOne({a: 1})",
            "db.u.insertMany([{a: 1}])",
            "db.u.updateOne({a: 1}, {$set: {b: 2}})",
            "db.u.deleteOne({a: 1})",
            "db.u.createIndex({a: 1})",
            "db.u.aggregate([{$match: {}}, {$out: 'x'}])",
            "db.u.aggregate([{$merge: {into: 'x'}}])",
            "db.runCommand({insert: 'u', documents: [{a: 1}]})",
            "db.runCommand({create: 'x'})",
        ] {
            assert_eq!(kinds(text, true), [GuardKind::ProductionWrite], "{text}");
        }
        assert_eq!(
            kinds("db.u.deleteMany({})", true),
            [GuardKind::DeleteWithoutWhere, GuardKind::ProductionWrite]
        );
        assert_eq!(
            kinds("db.u.drop()", true),
            [GuardKind::Drop, GuardKind::ProductionWrite]
        );
    }

    #[test]
    fn read_only_run_commands_pass_in_production() {
        for text in [
            "db.runCommand({ping: 1})",
            "db.runCommand({buildInfo: 1})",
            "db.runCommand({serverStatus: 1})",
            "db.runCommand({listCollections: 1})",
            "db.runCommand({listDatabases: 1})",
            "db.runCommand({dbStats: 1})",
            "db.runCommand({collStats: 'u'})",
            "db.runCommand({count: 'u'})",
            "db.runCommand({find: 'u'})",
            "db.runCommand({aggregate: 'u', pipeline: [{$match: {}}], cursor: {}})",
        ] {
            assert_eq!(kinds(text, true), [], "{text}");
        }
        assert_eq!(
            kinds(
                "db.runCommand({aggregate: 'u', pipeline: [{$out: 'x'}], cursor: {}})",
                true
            ),
            [GuardKind::ProductionWrite]
        );
    }

    #[test]
    fn write_commands_with_empty_filters_are_flagged() {
        let delete = [
            "db.runCommand({delete: 'u', deletes: [{q: {}, limit: 0}]})",
            "db.runCommand({delete: 'u', deletes: [{q: {a: 1}, limit: 1}, {limit: 0}]})",
            "db.runCommand({findAndModify: 'u', remove: true})",
            "db.runCommand({findAndModify: 'u', query: {}, remove: true})",
        ];
        for text in delete {
            assert_eq!(
                kinds(text, false),
                [GuardKind::DeleteWithoutWhere],
                "{text}"
            );
            assert_eq!(
                kinds(text, true),
                [GuardKind::DeleteWithoutWhere, GuardKind::ProductionWrite],
                "{text}"
            );
        }
        let update = [
            "db.runCommand({update: 'u', updates: [{q: {}, u: {$set: {a: 1}}, multi: true}]})",
            "db.runCommand({update: 'u', updates: [{u: {$set: {a: 1}}}]})",
            "db.runCommand({findAndModify: 'u', update: {$set: {a: 1}}})",
            "db.runCommand({findAndModify: 'u', query: {}, update: {a: 1}})",
        ];
        for text in update {
            assert_eq!(
                kinds(text, false),
                [GuardKind::UpdateWithoutWhere],
                "{text}"
            );
            assert_eq!(
                kinds(text, true),
                [GuardKind::UpdateWithoutWhere, GuardKind::ProductionWrite],
                "{text}"
            );
        }
    }

    #[test]
    fn write_commands_with_filters_pass_outside_production() {
        for text in [
            "db.runCommand({delete: 'u', deletes: [{q: {a: 1}, limit: 1}]})",
            "db.runCommand({update: 'u', updates: [{q: {a: 1}, u: {$set: {a: 2}}}]})",
            "db.runCommand({findAndModify: 'u', query: {a: 1}, remove: true})",
            "db.runCommand({renameCollection: 'd.a', to: 'd.b'})",
        ] {
            assert_eq!(kinds(text, false), [], "{text}");
            assert_eq!(kinds(text, true), [GuardKind::ProductionWrite], "{text}");
        }
    }

    #[test]
    fn drop_like_commands_are_flagged() {
        for text in [
            "db.runCommand({dropIndexes: 'u', index: '*'})",
            "db.runCommand({deleteIndexes: 'u', index: '*'})",
            "db.runCommand({renameCollection: 'd.a', to: 'd.b', dropTarget: true})",
        ] {
            assert_eq!(kinds(text, false), [GuardKind::Drop], "{text}");
            assert_eq!(
                kinds(text, true),
                [GuardKind::Drop, GuardKind::ProductionWrite],
                "{text}"
            );
        }
    }

    #[test]
    fn every_statement_of_a_script_is_checked() {
        let found = analyze("db.a.find({});\ndb.b.deleteMany({})\ndb.c.drop()", false);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].statement, "db.b.deleteMany({})");
        assert_eq!(found[1].kind, GuardKind::Drop);
    }

    #[test]
    fn unparseable_text_is_unanalyzable_only_in_production() {
        assert_eq!(kinds("db.u.find({", true), [GuardKind::Unanalyzable]);
        assert_eq!(kinds("db.u.find({", false), []);
    }
}

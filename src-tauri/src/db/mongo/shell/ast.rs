use mongodb::bson::Bson;

#[derive(Debug, Clone, PartialEq)]
pub struct MethodCall {
    pub name: String,
    pub args: Vec<Bson>,
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Db,
    Collection(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    Use(String),
    Call {
        target: Target,
        chain: Vec<MethodCall>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    pub statement: Statement,
    pub source: String,
}

pub mod ast;
mod literal;
mod parser;

#[cfg(test)]
mod tests;

pub use parser::{parse_document, parse_script};

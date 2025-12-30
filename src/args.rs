use std::{fmt, fmt::Formatter};

#[derive(Debug)]
pub enum ArgsError {
    MissingCommand,
}

impl fmt::Display for ArgsError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingCommand => write!(f, "Usage: life [-d <ms>] -- <command> [args...]"),
        }
    }
}

impl std::error::Error for ArgsError {}

pub struct Args {
    pub cmd: Vec<String>,
    pub delay: u64,
}

impl Args {
    pub fn parse() -> Result<Self, ArgsError> {
        use lexopt::prelude::*;
        let (mut delay, mut cmd) = (16, Vec::new());
        let mut p = lexopt::Parser::from_env();
        while let Ok(Some(arg)) = p.next() {
            match arg {
                Short('d') | Long("delay") => {
                    delay = p.value().ok().and_then(|v| v.parse().ok()).unwrap_or(100)
                }
                Short('h') | Long("help") => {
                    return Err(ArgsError::MissingCommand);
                }
                Value(v) => {
                    if let Ok(s) = v.into_string() {
                        cmd.push(s);
                    }
                }
                _ => {}
            }
        }
        if cmd.is_empty() {
            return Err(ArgsError::MissingCommand);
        }
        Ok(Self { cmd, delay })
    }
}

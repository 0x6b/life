use std::process::exit;

pub struct Args {
    pub cmd: Vec<String>,
    pub delay: u64,
}

impl Args {
    pub fn parse() -> Self {
        use lexopt::prelude::*;
        let (mut delay, mut cmd) = (100, Vec::new());
        let mut p = lexopt::Parser::from_env();
        while let Ok(Some(arg)) = p.next() {
            match arg {
                Short('d') | Long("delay") => {
                    delay = p.value().ok().and_then(|v| v.parse().ok()).unwrap_or(100)
                }
                Short('h') | Long("help") => {
                    eprintln!("Usage: life [-d <ms>] -- <command> [args...]");
                    exit(0);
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
            eprintln!("Usage: life [-d <ms>] -- <command> [args...]");
            exit(1);
        }
        Self { cmd, delay }
    }
}

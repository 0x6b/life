use std::process::exit;

#[derive(Clone, Copy)]
pub struct Args {
    pub seed: f64,
    pub threshold: f64,
    pub delay: u64,
}

pub fn parse_args() -> Args {
    use lexopt::prelude::*;
    let (mut seed, mut threshold, mut delay) = (0.3, 0.05, 100);
    let mut p = lexopt::Parser::from_env();
    while let Some(arg) = p.next().unwrap() {
        match arg {
            Short('s') | Long("seed") => seed = p.value().unwrap().parse().unwrap(),
            Short('t') | Long("threshold") => threshold = p.value().unwrap().parse().unwrap(),
            Short('d') | Long("delay") => delay = p.value().unwrap().parse().unwrap(),
            Short('h') | Long("help") => {
                println!("Usage: life [-s <seed>] [-t <threshold>] [-d <delay_ms>]");
                exit(0);
            }
            _ => {}
        }
    }
    Args { seed, threshold, delay }
}

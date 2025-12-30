mod app;
mod args;
mod color;
mod color_probe;
mod input;
mod layout;
mod life;
mod render;
mod term;

use std::{io::Result, process::ExitCode};

use app::App;
use args::Args;

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let args = Args::parse();
    match run(args).await {
        Ok(code) => ExitCode::from(code as u8),
        Err(_) => ExitCode::FAILURE,
    }
}

async fn run(args: Args) -> Result<i32> {
    App::new(args)?.run().await
}

use std::{
    collections::HashMap,
    env::current_dir,
    io::{Result, stdout},
    sync::Arc,
    thread::spawn,
};

use alacritty_terminal::{
    event::WindowSize,
    event_loop::{EventLoop, Msg},
    sync::FairMutex,
    term::{Config, Term, color::COUNT, test::TermSize},
    tty,
    tty::Shell,
};
use crossterm::{event::EventStream, terminal::size};

use super::{
    App,
    state::{DirtyFlags, Focus, LifeStepper},
};
use crate::{
    args::Args,
    color::ColorProbe,
    layout::Layout,
    life::{BrailleCell, Life},
    render::TermCell,
    term::{TermGuard, TermListener},
};

impl App {
    pub fn new(args: Args) -> Result<Self> {
        let cmd_name = args.cmd.join(" ");
        let probe = ColorProbe::run();
        let (tw, th) = size()?;
        let layout = Layout::from_size(tw, th);

        let life = Life::new_randomized(layout.life_cell_w(), layout.life_cell_h());
        let life_prev = vec![BrailleCell::default(); layout.life_w * layout.life_h].into();
        let term_prev = vec![TermCell::default(); layout.term_w * layout.term_h].into();
        let palette_prev = vec![None; COUNT].into();

        let guard = TermGuard::new()?;
        let out = stdout();

        let listener = TermListener::with_colors(probe.defaults);
        let term = Arc::new(FairMutex::new(Term::new(
            Config::default(),
            &TermSize::new(layout.term_w, layout.term_h),
            listener.clone(),
        )));

        let shell = Self::build_shell(&args.cmd);
        let win = WindowSize {
            num_cols: layout.term_w as u16,
            num_lines: layout.term_h as u16,
            cell_width: 1,
            cell_height: 1,
        };
        let cfg = tty::Options {
            shell: Some(shell),
            working_directory: current_dir().ok(),
            drain_on_exit: false,
            env: HashMap::from([("TERM".into(), "xterm-256color".into())]),
        };

        let pty = tty::new(&cfg, win, 0).map_err(|e| std::io::Error::other(e.to_string()))?;
        let el = EventLoop::new(term.clone(), listener.clone(), pty, false, false)
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        let tx = el.channel();
        listener.bind_channel(tx.clone());
        spawn(move || el.spawn().join());

        if !probe.buffered_input.is_empty() {
            let _ = tx.send(Msg::Input(probe.buffered_input.into()));
        }

        Ok(Self {
            cmd_name,
            layout,
            out,
            _guard: guard,
            term,
            listener,
            tx,
            events: EventStream::new(),
            life,
            life_prev,
            term_prev,
            palette_prev,
            life_stepper: LifeStepper::new(),
            dirty: DirtyFlags::REDRAW | DirtyFlags::BORDER,
            focus: Focus::active(args.delay),
            base_delay_ms: args.delay,
        })
    }

    fn build_shell(cmd: &[String]) -> Shell {
        if cmd.len() == 1 && cmd[0].contains(' ') {
            tty::Shell::new("sh".into(), vec!["-c".into(), cmd[0].clone()])
        } else {
            tty::Shell::new(cmd[0].clone(), cmd[1..].to_vec())
        }
    }
}

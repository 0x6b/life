mod state;

use std::{
    collections::HashMap,
    env::current_dir,
    io::{Result, Stdout, Write, stdout},
    sync::{Arc, atomic::Ordering},
    thread::spawn,
};

use alacritty_terminal::{
    event::WindowSize,
    event_loop::{EventLoop, EventLoopSender, Msg},
    sync::FairMutex,
    term::{Config, Term, color::COUNT, test::TermSize},
    tty,
    vte::ansi::Rgb,
};
use crossterm::{
    cursor::{Hide, MoveTo, SetCursorStyle, Show},
    event::{Event, EventStream, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute, queue,
    terminal::{Clear, ClearType, size},
};
use futures::StreamExt;
use state::{DirtyFlags, Focus, FocusDelays, LifeStepper};
use tokio::{select, time::sleep};

use crate::{
    args::Args,
    color::ColorProbe,
    input::encode_key,
    layout::Layout,
    life::{Life, StepOutcome},
    render::{
        TermCell, palette_changed, render_border_footer, render_border_frame, render_life,
        render_status, render_term,
    },
    term::{TermListener, TermGuard},
};

pub struct App {
    cmd_name: String,
    layout: Layout,
    out: Stdout,
    _guard: TermGuard,

    term: Arc<FairMutex<Term<TermListener>>>,
    listener: TermListener,
    tx: EventLoopSender,
    events: EventStream,

    life: Life,
    life_prev: Box<[(char, u8)]>,
    term_prev: Box<[TermCell]>,
    palette_prev: Box<[Option<Rgb>]>,

    life_stepper: LifeStepper,
    dirty: DirtyFlags,
    focus: Focus,
    delays: FocusDelays,
}

impl App {
    pub fn new(args: Args) -> Result<Self> {
        let cmd_name = args.cmd.join(" ");
        let probe = ColorProbe::run();
        let (tw, th) = size()?;
        let layout = Layout::from_size(tw, th);

        let life = Life::new_randomized(layout.life_cell_w(), layout.life_cell_h());
        let life_prev: Box<[(char, u8)]> = vec![(' ', 0); layout.life_w * layout.life_h].into();
        let term_prev: Box<[TermCell]> =
            vec![TermCell::default(); layout.term_w * layout.term_h].into();
        let palette_prev: Box<[Option<Rgb>]> = vec![None; COUNT].into();

        let guard = TermGuard::new()?;
        let out = stdout();

        let listener = TermListener::with_colors(probe.defaults);
        let term = Arc::new(FairMutex::new(Term::new(
            Config::default(),
            &TermSize::new(layout.term_w, layout.term_h),
            listener.clone(),
        )));

        let shell = if args.cmd.len() == 1 && args.cmd[0].contains(' ') {
            tty::Shell::new("sh".into(), vec!["-c".into(), args.cmd[0].clone()])
        } else {
            tty::Shell::new(args.cmd[0].clone(), args.cmd[1..].to_vec())
        };
        let win = WindowSize {
            num_cols: layout.term_w as u16,
            num_lines: layout.term_h as u16,
            cell_width: 1,
            cell_height: 1,
        };
        let extra_env = HashMap::from([("TERM".into(), "xterm-256color".into())]);
        let cfg = tty::Options {
            shell: Some(shell),
            working_directory: current_dir().ok(),
            drain_on_exit: false,
            env: extra_env,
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

        let delays = FocusDelays::new(args.delay);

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
            focus: Focus::Active,
            delays,
        })
    }

    pub async fn run(mut self) -> Result<i32> {
        loop {
            select! {
                _ = sleep(self.focus.delay(&self.delays)) => {
                    if self.listener.exited.load(Ordering::Relaxed) {
                        break;
                    }
                    self.on_tick()?;
                }
                ev = self.events.next() => {
                    if let Some(Ok(ev)) = ev
                        && self.on_event(ev)? {
                            return Ok(0);
                        }
                }
            }
        }
        Ok(self.listener.exit_code.load(Ordering::Relaxed))
    }

    fn on_tick(&mut self) -> Result<()> {
        if self.listener.term_dirty.swap(false, Ordering::Relaxed) {
            self.dirty |= DirtyFlags::TERM;
        }
        if palette_changed(&self.term.lock(), &mut self.palette_prev) {
            self.dirty |= DirtyFlags::REDRAW;
        }

        let mut life_dirty = false;
        if self.life_stepper.tick() {
            life_dirty = true;
            if matches!(self.life.step(), StepOutcome::Stale) {
                self.life.randomize();
                self.dirty |= DirtyFlags::REDRAW;
            }
        }

        let needs_draw = self.dirty.contains(DirtyFlags::REDRAW)
            || self.dirty.contains(DirtyFlags::TERM)
            || life_dirty;

        if needs_draw {
            self.draw(life_dirty)?;
        }

        Ok(())
    }

    fn draw(&mut self, life_dirty: bool) -> Result<()> {
        let force = self.dirty.contains(DirtyFlags::REDRAW);
        let draw_term = force || self.dirty.contains(DirtyFlags::TERM);
        let draw_life = force || life_dirty;

        queue!(self.out, Hide)?;

        if draw_term {
            render_term(
                &mut self.out,
                &self.term.lock(),
                &mut self.term_prev,
                self.layout.term_w,
                self.layout.term_h,
                force,
            )?;
        }

        if draw_life {
            if self.dirty.contains(DirtyFlags::BORDER) {
                render_border_frame(
                    &mut self.out,
                    self.layout.life_x(),
                    self.layout.life_w,
                    self.layout.box_h,
                )?;
                render_status(
                    &mut self.out,
                    self.layout.life_x(),
                    self.layout.box_h as u16,
                    self.layout.life_w,
                    &self.cmd_name,
                )?;
                self.dirty.remove(DirtyFlags::BORDER);
            }
            render_border_footer(
                &mut self.out,
                self.layout.life_x(),
                self.layout.life_w,
                self.layout.box_h,
                self.life.generation,
            )?;
            render_life(
                &mut self.out,
                &self.life,
                &mut self.life_prev,
                self.layout.life_x(),
                self.layout.life_w,
                self.layout.life_h,
                force,
            )?;
        }

        let cursor = self.term.lock().grid().cursor.point;
        queue!(
            self.out,
            MoveTo(cursor.column.0 as u16, cursor.line.0 as u16),
            SetCursorStyle::SteadyBar,
            Show
        )?;

        self.dirty.remove(DirtyFlags::REDRAW | DirtyFlags::TERM);
        self.out.flush()
    }

    fn on_event(&mut self, ev: Event) -> Result<bool> {
        match ev {
            Event::Key(k) if k.kind == KeyEventKind::Press => {
                return self.on_key(k);
            }
            Event::Resize(w, h) => {
                self.on_resize(w, h)?;
            }
            Event::FocusGained => {
                self.focus = Focus::Active;
                self.dirty |= DirtyFlags::REDRAW;
            }
            Event::FocusLost => {
                self.focus = Focus::Inactive;
            }
            _ => {}
        }
        Ok(false)
    }

    fn on_key(&mut self, k: KeyEvent) -> Result<bool> {
        match k.code {
            KeyCode::Char('q') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                return Ok(true);
            }
            KeyCode::F(5) => {
                self.life.randomize();
                self.dirty |= DirtyFlags::REDRAW;
            }
            _ => {
                if let Some(bytes) = encode_key(&k) {
                    let _ = self.tx.send(Msg::Input(bytes.into()));
                }
            }
        }
        Ok(false)
    }

    fn on_resize(&mut self, w: u16, h: u16) -> Result<()> {
        self.layout = Layout::from_size(w, h);

        let win = WindowSize {
            num_cols: self.layout.term_w as u16,
            num_lines: self.layout.term_h as u16,
            cell_width: 1,
            cell_height: 1,
        };
        let _ = self.tx.send(Msg::Resize(win));
        self.term
            .lock()
            .resize(TermSize::new(self.layout.term_w, self.layout.term_h));

        self.life = Life::new_randomized(self.layout.life_cell_w(), self.layout.life_cell_h());
        self.life_prev = vec![(' ', 0); self.layout.life_w * self.layout.life_h].into();
        self.term_prev = vec![TermCell::default(); self.layout.term_w * self.layout.term_h].into();

        execute!(self.out, Clear(ClearType::All))?;
        self.dirty = DirtyFlags::REDRAW | DirtyFlags::BORDER;
        Ok(())
    }
}

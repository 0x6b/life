mod args;
mod color;
mod color_probe;
mod life;
mod render;
mod term;

use std::{
    collections::HashMap,
    env::current_dir,
    io::{Result, Write, stdout},
    process::ExitCode,
    sync::atomic::Ordering,
    thread::spawn,
    time::Duration,
};

use alacritty_terminal::{
    event::{EventListener, WindowSize},
    event_loop::{EventLoop, Msg},
    sync::FairMutex,
    term::{Config, Term, color::COUNT, test::TermSize},
    tty,
    tty::new,
    vte::ansi::Rgb,
};
use args::Args;
use color_probe::ColorProbe;
use crossterm::{
    cursor::{Hide, MoveTo, SetCursorStyle, Show},
    event::{Event as CtEvent, EventStream, KeyCode, KeyEventKind, KeyModifiers},
    execute, queue,
    terminal::{Clear, ClearType, size},
};
use futures::StreamExt;
use life::Life;
use render::{
    TermCell, render_border_footer, render_border_frame, render_life, render_status, render_term,
};
use term::{Listener, TermGuard};
use tokio::{
    select,
    time::sleep,
};

fn palette_changed<T: EventListener>(term: &Term<T>, prev: &mut [Option<Rgb>]) -> bool {
    let colors = term.colors();
    let mut changed = false;
    for i in 0..COUNT {
        let cur = colors[i];
        if prev[i] != cur {
            prev[i] = cur;
            changed = true;
        }
    }
    changed
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    match run().await {
        Ok(code) => ExitCode::from(code as u8),
        Err(_) => ExitCode::FAILURE,
    }
}

async fn run() -> Result<i32> {
    let args = Args::parse();
    let cmd_name = args.cmd.join(" ");
    let probe = ColorProbe::run();
    let extra_env = HashMap::from([("TERM".into(), "xterm-256color".into())]);
    let color_defaults = probe.defaults;
    let initial_input = probe.buffered_input;
    let (tw, th) = size()?;
    let (mut lw, mut rw, mut ph) =
        (tw as usize * 3 / 4, tw as usize - tw as usize * 3 / 4, th as usize);
    let (mut box_h, mut life_w, mut life_h) =
        (ph.saturating_sub(1), rw.saturating_sub(3), ph.saturating_sub(3));

    let mut life = Life::new(life_w * 2, life_h * 4);
    life.randomize();
    let mut life_prev: Box<[(char, u8)]> = vec![(' ', 0); life_w * life_h].into();
    let mut term_prev: Box<[TermCell]> = vec![TermCell::default(); lw * ph].into();
    let mut palette_prev: Box<[Option<Rgb>]> = vec![None; COUNT].into();

    let _guard = TermGuard::new()?;
    let mut out = stdout();

    let listener = Listener::with_colors(color_defaults);
    let term = std::sync::Arc::new(FairMutex::new(Term::new(
        Config::default(),
        &TermSize::new(lw, ph),
        listener.clone(),
    )));

    let shell = if args.cmd.len() == 1 && args.cmd[0].contains(' ') {
        tty::Shell::new("sh".into(), vec!["-c".into(), args.cmd[0].clone()])
    } else {
        tty::Shell::new(args.cmd[0].clone(), args.cmd[1..].to_vec())
    };
    let win = WindowSize {
        num_cols: lw as u16,
        num_lines: ph as u16,
        cell_width: 1,
        cell_height: 1,
    };
    let cfg = tty::Options {
        shell: Some(shell),
        working_directory: current_dir().ok(),
        drain_on_exit: false,
        env: extra_env,
    };
    let pty = new(&cfg, win, 0).map_err(|e| std::io::Error::other(e.to_string()))?;
    let el = EventLoop::new(term.clone(), listener.clone(), pty, false, false)
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    let tx = el.channel();
    listener.set_channel(tx.clone());
    spawn(move || el.spawn().join());
    if !initial_input.is_empty() {
        let _ = tx.send(Msg::Input(initial_input.into()));
    }

    let focused_delay = Duration::from_millis(args.delay);
    let unfocused_delay = Duration::from_millis(args.delay.saturating_mul(5));
    let mut events = EventStream::new();
    let mut redraw = true;
    let mut life_step = 0u8;
    let mut frame_dirty = true;
    let mut focused = true;

    loop {
        select! {
            _ = sleep(if focused { focused_delay } else { unfocused_delay }) => {
                if listener.exited.load(Ordering::Relaxed) { break; }
                let term_dirty = listener.term_dirty.swap(false, Ordering::Relaxed);
                let palette_dirty = {
                    let term = term.lock();
                    palette_changed(&term, &mut palette_prev)
                };
                let mut life_dirty = false;
                life_step = life_step.wrapping_add(1);
                if life_step.is_multiple_of(3) {
                    life_dirty = true;
                    if life.step() {
                        life.randomize();
                        redraw = true;
                    }
                }
                if palette_dirty {
                    redraw = true;
                }
                let draw_term = redraw || term_dirty;
                let draw_life = redraw || life_dirty;
                if draw_term || draw_life {
                    queue!(out, Hide)?;
                    if draw_term {
                        render_term(&mut out, &term.lock(), &mut term_prev, lw, ph, redraw)?;
                    }
                    if draw_life {
                        if frame_dirty {
                            render_border_frame(&mut out, lw as u16 + 1, life_w, box_h)?;
                            render_status(&mut out, lw as u16 + 1, box_h as u16, life_w, &cmd_name)?;
                            frame_dirty = false;
                        }
                        render_border_footer(&mut out, lw as u16 + 1, life_w, box_h, life.generation)?;
                        render_life(
                            &mut out,
                            &life,
                            &mut life_prev,
                            lw as u16 + 1,
                            life_w,
                            life_h,
                            redraw,
                        )?;
                    }
                    let cursor = term.lock().grid().cursor.point;
                    queue!(
                        out,
                        MoveTo(cursor.column.0 as u16, cursor.line.0 as u16),
                        SetCursorStyle::SteadyBar
                    )?;
                    queue!(out, Show)?;
                    redraw = false;
                    out.flush()?;
                }
            }
            ev = events.next() => {
                if let Some(Ok(ev)) = ev {
                    match ev {
                        CtEvent::Key(k) if k.kind == KeyEventKind::Press => {
                            let alt = k.modifiers.contains(KeyModifiers::ALT);
                            let with_alt = |mut bytes: Vec<u8>| {
                                if alt {
                                    let mut out = Vec::with_capacity(bytes.len() + 1);
                                    out.push(0x1b);
                                    out.append(&mut bytes);
                                    out
                                } else {
                                    bytes
                                }
                            };
                            let input: Option<Vec<u8>> = match k.code {
                                KeyCode::Char('q') if k.modifiers.contains(KeyModifiers::CONTROL) => return Ok(0),
                                KeyCode::F(5) => { life.randomize(); redraw = true; None }
                                KeyCode::Char(c) => {
                                    if k.modifiers.contains(KeyModifiers::CONTROL) {
                                        let ctrl = (c as u8).wrapping_sub(b'a').wrapping_add(1);
                                        Some(vec![ctrl])
                                    } else if c == '\n' || c == '\r' {
                                        Some(with_alt(vec![b'\r']))
                                    } else {
                                        let mut buf = [0u8; 4];
                                        Some(with_alt(c.encode_utf8(&mut buf).as_bytes().to_vec()))
                                    }
                                }
                                KeyCode::Enter => Some(with_alt(vec![b'\r'])),
                                KeyCode::Backspace => Some(with_alt(vec![0x7f])),
                                KeyCode::Tab => Some(with_alt(vec![b'\t'])),
                                KeyCode::BackTab => Some(with_alt(b"\x1b[Z".to_vec())),
                                KeyCode::Esc => Some(vec![0x1b]),
                                KeyCode::Up => Some(b"\x1b[A".to_vec()),
                                KeyCode::Down => Some(b"\x1b[B".to_vec()),
                                KeyCode::Right => Some(b"\x1b[C".to_vec()),
                                KeyCode::Left => Some(b"\x1b[D".to_vec()),
                                KeyCode::Home => Some(b"\x1b[H".to_vec()),
                                KeyCode::End => Some(b"\x1b[F".to_vec()),
                                KeyCode::Delete => Some(b"\x1b[3~".to_vec()),
                                _ => None,
                            };
                            if let Some(bytes) = input {
                                let _ = tx.send(Msg::Input(bytes.into()));
                            }
                        }
                        CtEvent::Resize(w, h) => {
                            lw = w as usize * 3 / 4;
                            rw = w as usize - lw;
                            ph = h as usize;
                            box_h = ph.saturating_sub(1);
                            life_w = rw.saturating_sub(3);
                            life_h = ph.saturating_sub(3);
                            let win = WindowSize { num_cols: lw as u16, num_lines: ph as u16, cell_width: 1, cell_height: 1 };
                            let _ = tx.send(Msg::Resize(win));
                            term.lock().resize(TermSize::new(lw, ph));
                            life = Life::new(life_w * 2, life_h * 4);
                            life.randomize();
                            life_prev = vec![(' ', 0); life_w * life_h].into();
                            term_prev = vec![TermCell::default(); lw * ph].into();
                            execute!(out, Clear(ClearType::All))?;
                            redraw = true;
                            frame_dirty = true;
                        }
                        CtEvent::FocusGained => {
                            focused = true;
                            redraw = true;
                        }
                        CtEvent::FocusLost => {
                            focused = false;
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    Ok(listener.exit_code.load(Ordering::Relaxed))
}

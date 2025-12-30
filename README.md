# Life

A terminal wrapper that displays Conway's Game of Life in a sidebar while you work.

The simulation runs in the right quarter of your terminal, rendered using Unicode Braille characters for 8x resolution (each character cell displays a 2×4 grid of cells). Living cells fade from white to gray as they age. When the simulation becomes stagnant, it automatically reseeds.

## Usage

```
life <command> [args...]
```

### Examples

```console
$ life fish
$ life nvim
$ life htop
$ life -d 50 "cargo build"
```

## Options

- `-d, --delay <ms>` — Life simulation frame delay in milliseconds (default: 100)
- `-h, --help` — Show help

## Controls

- <kbd>F5</kbd> — Reseed the simulation
- <kbd>Ctrl+Q</kbd> — Quit

All other input is forwarded to the command.

## Environment

- `LIFE_FG`, `LIFE_BG`, `LIFE_CURSOR` — Override default colors used to answer OSC color queries (`#RRGGBB` or `RRGGBB`).
- `COLORFGBG` — If present, its foreground/background indices are used as defaults.
- If `LIFE_*` are unset, `life` queries the host terminal (OSC 10/11/12) at startup and uses those values.

## License

MIT. See [LICENSE](LICENSE) for details.

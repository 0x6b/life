# Life

A terminal wrapper that runs your command with a Conway's Game of Life sidebar rendered in Braille characters.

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

- <kbd>Ctrl+R</kbd> — Reseed the simulation
- <kbd>Ctrl+Q</kbd> — Quit

All other input is forwarded to the command.

## License

MIT. See [LICENSE](LICENSE) for details.

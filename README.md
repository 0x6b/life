# Life

Terminal-based Conway's Game of Life using Braille characters for 2×4 sub-cell resolution.

## Run

```
cargo run --release -- [OPTIONS]
```

## Options

- `-s, --seed <0.0-1.0>` — Initial cell density (default: 0.3)
- `-t, --threshold <0.0-1.0>` — Reset when alive ratio falls below this (default: 0.05)
- `-d, --delay <ms>` — Frame delay in milliseconds (default: 100)
- `-h, --help` — Show help

## Controls

Press `q` or `Esc` to quit.

## License

MIT. See [LICENSE](LICENSE) for details.

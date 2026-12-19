<p align="center"><img src="docs/logo.svg" width="72" alt=""></p>

<h1 align="center">calmrun</h1>

<p align="center">Run any command and hear its progress once per 10 percent, not once per frame.</p>

<p align="center"><img src="docs/report.png" width="860" alt="calmrun report page: 377 spoken updates became 142 lines across eight runs"></p>

Progress bars and spinners redraw one terminal row many times a second. A screen reader such as NVDA speaks every one of those redraws, so a long `npm install` or an agent's ticking timer turns into a stream of near-identical speech. Some people mute speech before every long task and work blind until it ends.

calmrun runs the command inside a pseudo-terminal, so the tool still thinks it is talking to a real terminal and keeps its colours and bars. It watches which rows get overwritten, and prints plain new lines instead:

- a progress row is said again only when it crosses a new 10 percent step
- a row with no percent, such as a spinner or timer, is said when its words change, never when only its numbers tick
- every line that is only appended to, and every error, is printed whole
- full-screen programs like `vim` or `htop` are passed through untouched

```
$ calmrun git clone --progress https://github.com/tqdm/tqdm.git
Cloning into 'tqdm'...
remote: Enumerating objects: 11100, done.
Receiving objects: 10% (1110/11100), 640.01 KiB | 1.14 MiB/s
Receiving objects: 20% (2220/11100), 1.30 MiB | 1.24 MiB/s
...
Receiving objects: 100% (11100/11100), 6.17 MiB | 1.94 MiB/s, done.
Resolving deltas: 100% (7977/7977), done.
```

## Install

```
cargo install --git https://github.com/divyamarora595/build-day-09
```

Works on Windows (ConPTY), macOS and Linux.

## Use

```
calmrun npm install
calmrun --stats cargo build          # also print the counts on stderr
calmrun --report run.json pip install torch
```

The exit code is the command's own, so calmrun drops into scripts and CI unchanged. Keystrokes are forwarded, so `[y/N]` prompts still work, and a line that waits for input is said after 1.5 seconds of quiet.

## Results

Every number below comes from `bench/run.sh`, which runs real tools through calmrun on Windows 11 and writes one JSON report per run to [`runs/`](runs). "Spoken updates" counts each time a visible row changed, which is what a screen reader reads aloud. The [report page](docs/index.html) shows the same runs with the full transcript of what calmrun said.

| Command | Kind | Spoken updates | calmrun lines | Errors kept whole | Exit |
|---|---|---:|---:|---:|---:|
| `git clone --progress https://github.com/BurntSushi/ripgrep.git b` | real | 104 | 25 | 0 | 0 |
| `git clone --progress https://github.com/tqdm/tqdm.git a` | real | 95 | 23 | 0 | 0 |
| `cargo build` | real | 55 | 42 | 0 | 0 |
| `python examples/train.py` | scripted | 46 | 24 | 0 | 0 |
| `python -m pip download --no-deps --no-cache-dir -d pipdl numpy` | real | 32 | 18 | 0 | 0 |
| `python examples/agent_timer.py` | scripted | 21 | 1 | 0 | 0 |
| `npm install --no-fund --no-audit express typescript eslint` | real | 15 | 1 | 0 | 0 |
| `npm install this-package-does-not-exist-calmrun-404` | real | 9 | 8 | 8 | 1 |

Across the eight runs, 377 spoken updates became 142 lines. The biggest cuts are where a tool only animates: npm's spinner (15 to 1, and 112 to 1 on a cold cache) and an agent status timer (21 to 1). Where a tool prints real lines, as `cargo build` does with each `Compiling` line, calmrun keeps them, so the cut is small on purpose. The failed install kept all 8 of npm's error lines whole.

These counts are a floor. Windows ConPTY already merges frames that arrive faster than it repaints, so a terminal on Linux or macOS sees more redraws than these.

## How it works

1. The command runs in a PTY (`portable-pty`), 200 columns wide.
2. A small line model, driven by the `vte` escape parser, keeps every row the program drew and counts how often each row is overwritten. Carriage returns, cursor-up, erase-line and absolute cursor moves are all handled, so multi-line bars work.
3. A row that is never overwritten is real output. It is printed once, when the cursor leaves it.
4. An overwritten row is a redraw. Its bar glyphs and spinner characters are stripped, its percent is read from `45%` or `12MB/40MB`, and it is printed only at each new 10 percent step.

The hard part is telling a redraw from real output. calmrun does not guess from the text: the screen model shows which rows were written over.

## Tests

`cargo test` covers a tqdm bar (101 frames to 11 lines), a ticking timer that must stay quiet, a multi-row bar drawn with cursor-up, error lines that must stay whole, and percent parsing from fractions.

## Limits

- Rows never wrap in the model, so a single line wider than 200 columns stays one line.
- A tool that rewrites a row to show real content, not progress, has those rewrites treated as progress. Errors in such rows are still said in full.
- Full-screen programs are passed through as they are, with no calming.

## Why

A Claude Code user on NVDA reported that every elapsed second of the status line is spoken, so they mute speech before each task. GitHub CLI and Claude Code have each built their own accessible mode. calmrun is one switch that works for any tool.

MIT licence.

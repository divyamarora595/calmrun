//! A line-oriented terminal model. It keeps every row the program has drawn,
//! counts how often each row is overwritten, and decides what to say aloud.
//!
//! A row that is only ever appended to is real output: it is printed once, whole.
//! A row that gets overwritten is a redraw (a bar, a spinner, a timer): it is
//! printed again only when its percent crosses a new 10 percent step.

use regex::Regex;
use std::collections::BTreeSet;
use std::sync::LazyLock;
use vte::{Params, Parser, Perform};

static PCT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d{1,3}(?:\.\d+)?)\s?%").unwrap());
static FRAC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\d+(?:\.\d+)?)\s?([kKMGT]i?B)?\s?/\s?(\d+(?:\.\d+)?)\s?([kKMGT]i?B)?").unwrap()
});
// Bar fill, spinner glyphs and bracketed ASCII bars carry no words.
static NOISE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\[[=#>\-<~.\s]{3,}\]|\|[█▉▊▋▌▍▎▏ ]{2,}\||[█▉▊▋▌▍▎▏░▒▓■□━─╸╺]{2,}|[\u{2800}-\u{28FF}]|^[|/\\-]\s")
        .unwrap()
});
static ERR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(error|err!|fatal|failed|failure|panic(ked)?|traceback|exception)\b").unwrap()
});

#[derive(Default, Clone)]
struct Line {
    cells: Vec<char>,
    rewrites: u32,
    said: String,
    said_any: bool,
    bucket: i32,
    heard: String,
}

impl Line {
    fn new() -> Self {
        Line { bucket: -1, ..Default::default() }
    }
    fn text(&self) -> String {
        self.cells.iter().collect::<String>().trim_end().to_string()
    }
}

/// Words left once bars, spinners and extra spaces are gone.
pub fn clean(raw: &str) -> String {
    let s = NOISE.replace_all(raw.trim(), " ");
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The percent a progress row shows, from "45%" or from "12MB/40MB".
pub fn percent(raw: &str) -> Option<f64> {
    if let Some(c) = PCT.captures_iter(raw).last() {
        return c[1].parse().ok().filter(|p: &f64| *p <= 100.0);
    }
    let c = FRAC.captures(raw)?;
    let unit = |u: Option<regex::Match>| match u.map(|m| m.as_str().chars().next().unwrap()) {
        Some('k' | 'K') => 1e3,
        Some('M') => 1e6,
        Some('G') => 1e9,
        Some('T') => 1e12,
        _ => 1.0,
    };
    let done: f64 = c[1].parse::<f64>().ok()? * unit(c.get(2).or(c.get(4)));
    let total: f64 = c[3].parse::<f64>().ok()? * unit(c.get(4));
    (total > 0.0 && done <= total).then(|| done / total * 100.0)
}

fn skeleton(s: &str) -> String {
    s.chars().filter(|c| !c.is_ascii_digit()).collect()
}

pub struct Screen {
    lines: Vec<Line>,
    row: usize,
    col: usize,
    top: usize,
    rows: usize,
    saved: (usize, usize),
    touched: BTreeSet<usize>,
    out: Vec<String>,
    parser: Parser,
    /// Times a visible row changed: what a screen reader would have spoken.
    pub raw_frames: u64,
    pub calm_lines: u64,
    pub errors_kept: u64,
    pub alt_screen: bool,
    /// Answers the terminal owes the program, such as the cursor position ConPTY asks for at start.
    pub replies: Vec<u8>,
}

impl Screen {
    pub fn new(rows: usize) -> Self {
        Screen {
            lines: vec![Line::new()],
            row: 0,
            col: 0,
            top: 0,
            rows,
            saved: (0, 0),
            touched: BTreeSet::new(),
            out: vec![],
            parser: Parser::new(),
            raw_frames: 0,
            calm_lines: 0,
            errors_kept: 0,
            alt_screen: false,
            replies: vec![],
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        let mut parser = std::mem::take(&mut self.parser);
        parser.advance(self, bytes);
        self.parser = parser;
        for i in std::mem::take(&mut self.touched) {
            let text = self.lines[i].text();
            if text != self.lines[i].heard && !text.trim().is_empty() {
                self.raw_frames += 1;
                self.lines[i].heard = text;
            }
            if self.lines[i].rewrites > 0 {
                self.progress(i, false);
            }
        }
    }

    /// Lines ready to print, oldest first.
    pub fn take(&mut self) -> Vec<String> {
        std::mem::take(&mut self.out)
    }

    /// No output for a while: say an unfinished line, such as a prompt.
    pub fn idle(&mut self) {
        let i = self.row;
        if self.lines[i].rewrites == 0 {
            self.say_plain(i);
        }
    }

    /// The program ended: say every row's last state once.
    pub fn finish(&mut self) {
        for i in 0..self.lines.len() {
            if self.lines[i].rewrites == 0 {
                self.say_plain(i);
            } else {
                let c = clean(&self.lines[i].text());
                let done = self.lines[i].bucket == 10;
                if !c.is_empty() && !done && skeleton(&c) != skeleton(&self.lines[i].said) {
                    self.say(i, c);
                }
            }
        }
    }

    fn say(&mut self, i: usize, text: String) {
        if ERR.is_match(&text) {
            self.errors_kept += 1;
        }
        self.calm_lines += 1;
        self.out.push(text.clone());
        let l = &mut self.lines[i];
        l.said = text;
        l.said_any = true;
    }

    /// Real output: printed whole, never shortened.
    fn say_plain(&mut self, i: usize) {
        let text = self.lines[i].text();
        let l = &self.lines[i];
        let new = if !l.said_any {
            text.as_str()
        } else {
            text.strip_prefix(l.said.as_str()).unwrap_or("")
        };
        if new.trim().is_empty() {
            return;
        }
        let new = new.trim().to_string();
        self.say(i, new);
        self.lines[i].said = text; // keep the whole row so a later suffix is found
    }

    fn progress(&mut self, i: usize, leaving: bool) {
        let raw = self.lines[i].text();
        let c = clean(&raw);
        if c.is_empty() || c == self.lines[i].said {
            return;
        }
        if ERR.is_match(&c) {
            return self.say(i, c);
        }
        if let Some(p) = percent(&raw) {
            let b = ((p / 10.0).floor() as i32).min(10);
            if b > self.lines[i].bucket {
                self.lines[i].bucket = b;
                let c = if PCT.is_match(&c) { c } else { format!("{}% {c}", p.round()) };
                self.say(i, c);
            }
        } else if leaving && skeleton(&c) != skeleton(&self.lines[i].said) {
            // shortcut: a row with no percent is said when the cursor leaves it with new words; timers alone stay quiet
            self.say(i, c);
        }
    }

    fn ensure(&mut self, i: usize) {
        while self.lines.len() <= i {
            self.lines.push(Line::new());
        }
    }

    fn line_feed(&mut self) {
        let i = self.row;
        if self.lines[i].rewrites == 0 {
            self.say_plain(i);
        } else {
            self.progress(i, true);
        }
        self.row += 1;
        self.ensure(self.row);
        if self.row - self.top >= self.rows {
            self.top = self.row + 1 - self.rows;
        }
    }

    fn goto_row(&mut self, r: usize) {
        self.row = r.max(self.top);
        self.ensure(self.row);
    }

    /// Blank cells from..to on the current row; erasing words counts as a redraw.
    fn erase(&mut self, i: usize, from: usize, to: usize) {
        let l = &mut self.lines[i];
        let to = to.min(l.cells.len());
        if from < to && l.cells[from..to].iter().any(|c| *c != ' ') {
            l.rewrites += 1;
            l.cells[from..to].iter_mut().for_each(|c| *c = ' ');
            self.touched.insert(i);
        }
    }

    fn clear_screen(&mut self) {
        for i in self.top..self.lines.len() {
            if self.lines[i].rewrites == 0 {
                self.say_plain(i);
            }
            self.lines[i] = Line::new();
        }
    }
}

fn arg(p: &Params, i: usize, default: usize) -> usize {
    p.iter().nth(i).and_then(|v| v.first().copied()).filter(|v| *v > 0).map_or(default, |v| v as usize)
}

impl Perform for Screen {
    fn print(&mut self, c: char) {
        // shortcut: rows never wrap, so very long lines stay one row; fine at the 200 columns we give the PTY
        let (i, col) = (self.row, self.col);
        let l = &mut self.lines[i];
        if l.cells.len() <= col {
            l.cells.resize(col + 1, ' ');
        } else if l.cells[col] != ' ' && l.cells[col] != c {
            l.rewrites += 1;
        }
        l.cells[col] = c;
        self.col += 1;
        self.touched.insert(i);
    }

    fn execute(&mut self, b: u8) {
        match b {
            b'\n' | 0x0b | 0x0c => self.line_feed(),
            b'\r' => self.col = 0,
            0x08 => self.col = self.col.saturating_sub(1),
            b'\t' => self.col = (self.col / 8 + 1) * 8,
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, p: &Params, inter: &[u8], _ignore: bool, action: char) {
        let i = self.row;
        match action {
            'h' => {
                if inter == b"?" && p.iter().any(|v| matches!(v.first(), Some(1049 | 1047 | 47))) {
                    self.alt_screen = true;
                }
            }
            'A' => self.goto_row(self.row.saturating_sub(arg(p, 0, 1))),
            'B' => self.goto_row(self.row + arg(p, 0, 1)),
            'E' => {
                self.goto_row(self.row + arg(p, 0, 1));
                self.col = 0
            }
            'F' => {
                self.goto_row(self.row.saturating_sub(arg(p, 0, 1)));
                self.col = 0
            }
            'C' => self.col += arg(p, 0, 1),
            'D' => self.col = self.col.saturating_sub(arg(p, 0, 1)),
            'G' | '`' => self.col = arg(p, 0, 1) - 1,
            'd' => self.goto_row(self.top + arg(p, 0, 1) - 1),
            'H' | 'f' => {
                self.goto_row(self.top + arg(p, 0, 1) - 1);
                self.col = arg(p, 1, 1) - 1;
            }
            'K' => match arg(p, 0, 0) {
                0 => self.erase(i, self.col, usize::MAX),
                1 => self.erase(i, 0, self.col + 1),
                _ => self.erase(i, 0, usize::MAX),
            },
            'X' => self.erase(i, self.col, self.col + arg(p, 0, 1)),
            'J' => match arg(p, 0, 0) {
                2 | 3 => self.clear_screen(),
                _ => self.erase(i, self.col, usize::MAX),
            },
            'n' if arg(p, 0, 0) == 6 => {
                let r = format!("\x1b[{};{}R", self.row - self.top + 1, self.col + 1);
                self.replies.extend_from_slice(r.as_bytes());
            }
            's' => self.saved = (self.row, self.col),
            'u' => {
                self.goto_row(self.saved.0);
                self.col = self.saved.1
            }
            _ => {}
        }
    }

    fn esc_dispatch(&mut self, _inter: &[u8], _ignore: bool, b: u8) {
        match b {
            b'D' => self.line_feed(),
            b'E' => {
                self.col = 0;
                self.line_feed()
            }
            b'M' => self.goto_row(self.row.saturating_sub(1)),
            b'7' => self.saved = (self.row, self.col),
            b'8' => {
                self.goto_row(self.saved.0);
                self.col = self.saved.1
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(chunks: &[&str]) -> (Vec<String>, Screen) {
        let mut s = Screen::new(40);
        let mut out = vec![];
        for c in chunks {
            s.feed(c.as_bytes());
            out.extend(s.take());
        }
        s.finish();
        out.extend(s.take());
        (out, s)
    }

    #[test]
    fn tqdm_bar_becomes_one_line_per_ten_percent() {
        let frames: Vec<String> =
            (0..=100).map(|p| format!("\rtrain: {p:3}%|{:<10}| {p}/100", "█".repeat(p / 10))).collect();
        let mut chunks: Vec<&str> = frames.iter().map(|s| s.as_str()).collect();
        chunks.push("\n");
        let (out, s) = run(&chunks);
        assert_eq!(out.len(), 11, "{out:#?}"); // the first redraw at 1%, then 10% to 100%
        assert_eq!(out.last().unwrap(), "train: 100% 100/100");
        assert!(s.raw_frames >= 100);
    }

    #[test]
    fn errors_and_plain_lines_stay_whole() {
        let (out, _) = run(&["Cloning into 'x'...\n", "\r 10% working", "\r 20% working", "\nnpm ERR! code E404 404 Not Found - GET https://registry.npmjs.org/nope\n"]);
        assert_eq!(out[0], "Cloning into 'x'...");
        assert_eq!(out.last().unwrap(), "npm ERR! code E404 404 Not Found - GET https://registry.npmjs.org/nope");
    }

    #[test]
    fn ticking_timer_stays_quiet() {
        let ticks: Vec<String> = (1..=60).map(|t| format!("\r⠋ Thinking… ({t}s)")).collect();
        let mut chunks: Vec<&str> = ticks.iter().map(|s| s.as_str()).collect();
        chunks.push("\ndone\n");
        let (out, s) = run(&chunks);
        assert_eq!(out, vec!["Thinking… (60s)", "done"]);
        assert_eq!(s.raw_frames, 61);
    }

    #[test]
    fn multi_bar_with_cursor_up() {
        let mut chunks = vec![];
        for p in (0..=100).step_by(5) {
            chunks.push(format!("a.tar {p}%\r\nb.tar {}%\r\n\x1b[2A", p / 2));
        }
        chunks.push("\x1b[2B".into());
        let refs: Vec<&str> = chunks.iter().map(|s| s.as_str()).collect();
        let (out, _) = run(&refs);
        assert!(out.len() < 25, "{out:#?}");
        assert!(out.iter().any(|l| l == "a.tar 100%"));
    }

    #[test]
    fn fraction_percent() {
        assert_eq!(percent("Downloading [==>   ] 10MB/40MB").map(|p| p.round()), Some(25.0));
        assert_eq!(percent("Receiving objects:  45% (450/1000)"), Some(45.0));
    }
}

mod screen;

use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use screen::Screen;
use std::io::{Read, Write};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const USAGE: &str = "calmrun: run a command and hear its progress once per 10 percent

usage: calmrun [--report FILE] [--stats] [--] COMMAND [ARGS...]

  --report FILE   write raw and calm line counts as JSON
  --stats         print the counts on stderr when the command ends

Real output and errors are printed whole. Full-screen programs pass through untouched.
";

const ROWS: u16 = 40;

fn main() -> anyhow::Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let (mut report, mut stats) = (None, false);
    while let Some(a) = args.first().cloned() {
        match a.as_str() {
            "--report" if args.len() > 1 => {
                report = Some(args.remove(1));
                args.remove(0);
            }
            "--stats" => {
                stats = true;
                args.remove(0);
            }
            "--" => {
                args.remove(0);
                break;
            }
            "-h" | "--help" => return Ok(print!("{USAGE}")),
            "-V" | "--version" => return Ok(println!("calmrun {}", env!("CARGO_PKG_VERSION"))),
            _ => break,
        }
    }
    if args.is_empty() {
        eprint!("{USAGE}");
        std::process::exit(2);
    }

    let pty = native_pty_system().openpty(PtySize { rows: ROWS, cols: 200, pixel_width: 0, pixel_height: 0 })?;
    let mut cmd = command(&args);
    cmd.cwd(std::env::current_dir()?);
    let mut child = pty.slave.spawn_command(cmd)?;
    drop(pty.slave);

    let mut reader = pty.master.try_clone_reader()?;
    let writer = Arc::new(Mutex::new(pty.master.take_writer()?));
    let keys = writer.clone();
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut buf = [0u8; 16384];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    // Keystrokes go to the program, so prompts still work.
    std::thread::spawn(move || {
        let mut buf = [0u8; 1024];
        let mut stdin = std::io::stdin();
        while let Ok(n) = stdin.read(&mut buf) {
            if n == 0 || keys.lock().unwrap().write_all(&buf[..n]).is_err() {
                break;
            }
        }
    });

    let start = Instant::now();
    let mut screen = Screen::new(ROWS as usize);
    let mut out = std::io::stdout().lock();
    let (mut last, mut raw_bytes, mut status) = (Instant::now(), 0usize, None);
    let mut passthrough = false;
    loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(chunk) => {
                raw_bytes += chunk.len();
                last = Instant::now();
                if passthrough {
                    out.write_all(&chunk)?;
                } else {
                    screen.feed(&chunk);
                    if !screen.replies.is_empty() {
                        writer.lock().unwrap().write_all(&std::mem::take(&mut screen.replies))?;
                    }
                    if screen.alt_screen {
                        passthrough = true;
                        eprintln!("calmrun: full-screen program, passing output through");
                        out.write_all(&chunk)?;
                    }
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) if last.elapsed() > Duration::from_millis(1500) => screen.idle(),
            Err(_) => {}
        }
        for line in screen.take() {
            writeln!(out, "{line}")?;
        }
        out.flush()?;
        if status.is_none() {
            status = child.try_wait()?;
        }
        // ConPTY keeps the pipe open after the child exits, so stop once output goes quiet.
        if status.is_some() && last.elapsed() > Duration::from_millis(400) {
            break;
        }
    }
    let status = match status {
        Some(s) => s,
        None => child.wait()?,
    };
    screen.finish();
    for line in screen.take() {
        writeln!(out, "{line}")?;
    }
    out.flush()?;

    let secs = start.elapsed().as_secs_f64();
    if stats {
        eprintln!("calmrun: {} redraws became {} lines, {} errors kept whole", screen.raw_frames, screen.calm_lines, screen.errors_kept);
    }
    if let Some(path) = report {
        let json = format!(
            "{{\n  \"command\": \"{}\",\n  \"raw_frames\": {},\n  \"calm_lines\": {},\n  \"errors_kept\": {},\n  \"raw_bytes\": {},\n  \"seconds\": {:.1},\n  \"exit_code\": {}\n}}\n",
            json_escape(&args.join(" ")),
            screen.raw_frames,
            screen.calm_lines,
            screen.errors_kept,
            raw_bytes,
            secs,
            status.exit_code()
        );
        std::fs::write(path, json)?;
    }
    std::process::exit(status.exit_code() as i32);
}

fn json_escape(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '"' => "\\\"".into(),
            '\\' => "\\\\".into(),
            c if (c as u32) < 0x20 => format!("\\u{:04x}", c as u32),
            c => c.to_string(),
        })
        .collect()
}

/// On Windows, `npm` must resolve to `npm.cmd`, and batch files run through cmd.exe.
#[cfg(windows)]
fn command(args: &[String]) -> CommandBuilder {
    let has_ext = std::path::Path::new(&args[0]).extension().is_some();
    let found = (!has_ext)
        .then(|| {
            let path = std::env::var_os("PATH").unwrap_or_default();
            std::env::split_paths(&path)
                .flat_map(|d| [".exe", ".cmd", ".bat", ".com"].map(|e| d.join(format!("{}{e}", args[0]))))
                .find(|p| p.is_file())
        })
        .flatten();
    let prog = found.map_or(args[0].clone(), |p| p.to_string_lossy().into_owned());
    let batch = prog.to_ascii_lowercase().ends_with(".cmd") || prog.to_ascii_lowercase().ends_with(".bat");
    let mut cmd = if batch {
        let mut c = CommandBuilder::new("cmd.exe");
        c.args(["/d", "/c"]);
        c.arg(&prog);
        c
    } else {
        CommandBuilder::new(&prog)
    };
    cmd.args(&args[1..]);
    cmd
}

#[cfg(not(windows))]
fn command(args: &[String]) -> CommandBuilder {
    let mut cmd = CommandBuilder::new(&args[0]);
    cmd.args(&args[1..]);
    cmd
}

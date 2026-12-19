"""Builds docs/index.html from the run reports in runs/. Usage: python bench/report.py"""
import html
import json
import pathlib

root = pathlib.Path(__file__).resolve().parent.parent
runs = []
for f in sorted((root / "runs").glob("*.json")):
    d = json.loads(f.read_text(encoding="utf-8"))
    calm = f.parent / (f.stem + ".calm.txt")
    lines = [l for l in calm.read_text(encoding="utf-8", errors="replace").splitlines() if not l.startswith("calmrun:")] if calm.exists() else []
    d["name"], d["lines"] = f.stem, lines
    d["scripted"] = "examples/" in d["command"].replace("\\", "/")
    runs.append(d)
assert runs, "no reports in runs/, run bench/run.sh first"

raw = sum(r["raw_frames"] for r in runs)
calm = sum(r["calm_lines"] for r in runs)
peak = max(r["raw_frames"] for r in runs)


def ticks(n, cls):
    return "".join(f'<i class="{cls}"></i>' for _ in range(n))


rows = []
for r in sorted(runs, key=lambda r: -r["raw_frames"]):
    cmd = r["command"].replace("\\", "/")
    tag = "scripted" if r["scripted"] else "real"
    errs = f'<span class="err">{r["errors_kept"]} error lines kept whole</span>' if r["errors_kept"] else ""
    transcript = html.escape("\n".join(r["lines"])) or "(no lines)"
    rows.append(f"""
<article class="run">
  <header>
    <code class="cmd">{html.escape(cmd)}</code>
    <span class="tag">{tag}</span>
  </header>
  <div class="tape" aria-hidden="true">
    <div class="raw" style="--n:{r['raw_frames']};--peak:{peak}">{ticks(r['raw_frames'], 'r')}</div>
    <div class="calm">{ticks(r['calm_lines'], 'c')}</div>
  </div>
  <p class="counts"><b>{r['raw_frames']}</b> spoken updates without calmrun, <b class="teal">{r['calm_lines']}</b> with it {errs}</p>
  <details><summary>What calmrun said</summary><pre>{transcript}</pre></details>
</article>""")

page = f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>calmrun report: what a screen reader hears</title>
<link rel="icon" href="logo.svg">
<link rel="preconnect" href="https://fonts.googleapis.com">
<link href="https://fonts.googleapis.com/css2?family=Atkinson+Hyperlegible+Mono:wght@400;500&family=Atkinson+Hyperlegible+Next:wght@400;500;600&display=swap" rel="stylesheet">
<style>
:root {{
  --bg: #0b1112; --glass: rgba(22, 32, 34, .62); --line: rgba(220, 240, 238, .08);
  --text: #e4ecea; --text-2: #a3b3b0; --muted: #6c7d7a; --teal: #5eead4; --err: #f0a08a;
  --mono: "Atkinson Hyperlegible Mono", ui-monospace, monospace;
}}
* {{ box-sizing: border-box; }}
body {{ margin: 0; background: var(--bg); color: var(--text); font: 16px/1.55 "Atkinson Hyperlegible Next", system-ui, sans-serif; }}
body::before {{ content: ""; position: fixed; inset: 0; z-index: -1;
  background: radial-gradient(60rem 30rem at 85% -10%, rgba(200, 240, 235, .05), transparent 70%); }}
main {{ max-width: 1120px; margin: 0 auto; padding: 48px 32px 96px; }}
.brand {{ display: flex; align-items: center; gap: 12px; font-weight: 500; font-size: 18px; }}
.brand img {{ width: 32px; height: 32px; }}
.brand span {{ color: var(--muted); font-weight: 400; font-size: 14px; margin-left: 8px; }}
h1 {{ font-size: 48px; line-height: 1.1; font-weight: 500; margin: 72px 0 16px; max-width: 18ch; letter-spacing: -.01em; }}
h1 .teal {{ color: var(--teal); }}
.lede {{ color: var(--text-2); max-width: 60ch; margin: 0 0 48px; font-size: 18px; }}
.lede code, .cmd, pre {{ font-family: var(--mono); }}
.legend {{ display: flex; gap: 24px; color: var(--muted); font-size: 14px; margin-bottom: 16px; }}
.legend i {{ display: inline-block; width: 2px; height: 12px; margin-right: 8px; vertical-align: -1px; }}
.run {{ background: var(--glass); backdrop-filter: blur(14px); border: 1px solid var(--line); border-radius: 16px;
  padding: 20px 24px; margin-bottom: 12px; }}
.run header {{ display: flex; justify-content: space-between; gap: 16px; align-items: baseline; }}
.cmd {{ font-size: 14px; color: var(--text); overflow-wrap: anywhere; }}
.tag {{ font-family: var(--mono); font-size: 12px; color: var(--muted); }}
.tape {{ margin: 16px 0 12px; display: grid; gap: 6px; }}
.tape div {{ display: flex; gap: 2px; height: 20px; align-items: stretch; flex-wrap: nowrap; overflow: hidden; }}
i.r, .legend .r {{ width: 2px; flex: none; background: var(--text-2); opacity: .45; }}
i.c, .legend .c {{ width: 2px; flex: none; background: var(--teal); }}
.counts {{ margin: 0; color: var(--text-2); font-size: 15px; font-variant-numeric: tabular-nums; }}
.counts b {{ color: var(--text); font-weight: 600; }} .counts b.teal {{ color: var(--teal); }}
.err {{ color: var(--err); margin-left: 8px; }}
details {{ margin-top: 12px; }}
summary {{ cursor: pointer; color: var(--muted); font-size: 14px; }}
summary:hover {{ color: var(--text-2); }}
summary:focus-visible, a:focus-visible {{ outline: 2px solid var(--teal); outline-offset: 2px; border-radius: 4px; }}
pre {{ font-size: 13px; color: var(--text-2); background: rgba(0,0,0,.25); border-radius: 8px; padding: 12px 16px;
  white-space: pre-wrap; margin: 8px 0 0; max-height: 320px; overflow: auto; }}
footer {{ margin-top: 48px; color: var(--muted); font-size: 14px; }}
a {{ color: var(--teal); }}
@media (max-width: 640px) {{ h1 {{ font-size: 32px; margin-top: 48px; }} main {{ padding: 32px 16px 64px; }} }}
</style>
</head>
<body>
<main>
  <div class="brand"><img src="logo.svg" alt="">calmrun<span>report</span></div>
  <h1>{raw:,} spoken updates became <span class="teal">{calm:,} lines</span></h1>
  <p class="lede">Each run below went through <code>calmrun</code> in a real Windows terminal. The grey ticks are the times a visible row changed,
  which a screen reader like NVDA reads aloud. The teal ticks are the lines calmrun printed instead: one per 10 percent, and every real line and error kept whole.</p>
  <div class="legend" aria-hidden="true"><span><i class="r"></i>spoken without calmrun</span><span><i class="c"></i>said by calmrun</span></div>
  {''.join(rows)}
  <footer>{len(runs)} runs, {sum(not r['scripted'] for r in runs)} of them real tools. Made with <a href="https://github.com/divyamarora595/build-day-09">calmrun</a>.</footer>
</main>
</body>
</html>
"""
(root / "docs").mkdir(exist_ok=True)
(root / "docs" / "index.html").write_text(page, encoding="utf-8")
print(f"docs/index.html: {len(runs)} runs, {raw} raw, {calm} calm")

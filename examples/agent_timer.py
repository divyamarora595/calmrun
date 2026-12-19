# Scripted demo: an agent status line that ticks every second, like the one
# a Claude Code user on NVDA reported hearing aloud on every tick.
import sys, time

for t in range(1, 21):
    sys.stdout.write(f"\r\u280b Thinking\u2026 ({t}s \u00b7 esc to interrupt)")
    sys.stdout.flush()
    time.sleep(0.25)
sys.stdout.write("\r\x1b[K")
print("Edited src/main.rs: 3 lines changed")

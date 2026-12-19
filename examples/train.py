# Scripted demo: a tqdm loop like a model training run.
import time
from tqdm import tqdm

for epoch in range(1, 3):
    for _ in tqdm(range(200), desc=f"epoch {epoch}"):
        time.sleep(0.01)
    print(f"epoch {epoch} loss {0.9 / epoch:.3f}")

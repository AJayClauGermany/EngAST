"""Download the transcript text of DisfluencySpeech (no audio) into eval/.cache."""
import concurrent.futures as cf
import json
import pathlib
import time
import urllib.request

OUT = pathlib.Path(__file__).resolve().parent / ".cache/disfluencyspeech.json"
URL = ("https://datasets-server.huggingface.co/rows?dataset=amaai-lab%2FDisfluencySpeech"
       "&config=default&split={}&offset={}&length=100")


def page(job):
    split, offset = job
    for wait in (2, 5, 15, 30, 30, 30, None):
        try:
            with urllib.request.urlopen(URL.format(split, offset), timeout=60) as r:
                rows = json.load(r)["rows"]
            return [{"split": split, "row": x["row_idx"], **{k: v for k, v in x["row"].items() if k != "audio"}} for x in rows]
        except OSError:
            if wait is None:
                raise
            time.sleep(wait)


if __name__ == "__main__" and not OUT.exists():
    jobs = [(s, o) for s, n in (("train", 4500), ("validation", 250), ("test", 250)) for o in range(0, n, 100)]
    with cf.ThreadPoolExecutor(3) as pool:
        rows = [r for p in pool.map(page, jobs) for r in p]
    OUT.write_text(json.dumps(rows, ensure_ascii=False))
    print(len(rows), "transcripts")

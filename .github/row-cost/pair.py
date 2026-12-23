"""Build the two PressCost apps with and without the list fit patch."""
import json, os, sys
from pathlib import Path

RECIPE = Path(__file__).resolve().parent
sys.path.insert(0, str(RECIPE))
import build
from build import SDK, TEMP, run

results = TEMP / "results"
PLAIN, FIT = (os.environ[n] for n in ("BASE", "PRODUCT"))
PLAIN_TREE, FIT_TREE = (os.environ[n] for n in ("BASE_TREE", "TREE"))


def same_app(name):
    def receipt(side, kind):
        return json.loads((results / side / name / (kind+".json")).read_bytes())

    def both(kind):
        return (receipt(side, kind) for side in ("clean", "fit"))

    a, b = both("link")
    assert a["argv"] == b["argv"] and a["cwd"] == b["cwd"]
    a, b = both("receipt")
    for field in ("inputs", "platform", "bundle", "executable", "identifier"):
        assert a[field] == b[field], field
    exe = a["executable"]
    assert a["contents"][exe]["sha256"] != b["contents"][exe]["sha256"], "same executable"
    left, right = a["contents"], b["contents"]
    assert left.keys() == right.keys() and "hello.plan" in left
    for path in left.keys() - {exe, "_CodeSignature/CodeResources"}:
        assert left[path] == right[path], path


def main(side):
    pin, tree = {"clean": (PLAIN, PLAIN_TREE), "fit": (FIT, FIT_TREE)}[side]
    build.OUT = results / side / "tools"
    build.OUT.mkdir(parents=True)
    assert Path.cwd() == SDK and os.environ["RUNNER_ENVIRONMENT"] == "github-hosted"
    assert not run("clean", "git", "status", "--porcelain", "-uall")
    run("select", "git", "checkout", "--quiet", "--detach", pin)
    os.environ.update(PRODUCT=pin, TREE=tree)
    source, cli, apple = build.prepare()
    for name in ("presses", "windowed"):
        print(f"{side}: {name}", flush=True)
        build.OUT = results / side / name
        build.OUT.mkdir()
        app = build.sample(name) if side == "clean" else TEMP / name
        build.build("simulator", app, cli, apple, source)
        if side == "fit":
            same_app(name)


if __name__ == "__main__":
    main(sys.argv[1])

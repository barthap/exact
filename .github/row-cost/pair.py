"""Build the two PressCost apps with and without times for each stage of the open."""
import json, os, sys
from pathlib import Path

RECIPE = Path(__file__).resolve().parent
sys.path.insert(0, str(RECIPE))
import build
from build import SDK, TEMP, run

results = TEMP / "results"
PLAIN, MARKED = (os.environ[n] for n in ("BASE", "PRODUCT"))
PLAIN_TREE, MARKED_TREE = (os.environ[n] for n in ("BASE_TREE", "TREE"))


def create_marked_source():
    # Keep this short-lived commit in this clone. Its tree must contain just
    # the release and the two Swift files named in the patch.
    assert Path.cwd() == SDK and os.environ["RUNNER_ENVIRONMENT"] == "github-hosted"
    assert not run("clean", "git", "status", "--porcelain", "-uall")
    assert run("initial", "git", "show", "-s", "--format=%H %T").decode().split() == [PLAIN, PLAIN_TREE]
    run("mark", "git", "apply", "--index", RECIPE / "rows.patch")
    paths = ["apple/swift/ApplierApply.swift", "apple/swift/ApplierTake.swift"]
    assert run("marked-paths", "git", "diff", "--cached", "--name-only").decode().splitlines() == paths
    assert run("marked-tree", "git", "write-tree").decode().strip() == MARKED_TREE
    commit = run("commit", "git", "hash-object", "-t", "commit", "-w", RECIPE / "rows.commit")
    assert commit.decode().strip() == MARKED
    assert run("marked", "git", "show", "-s", "--format=%P %T", MARKED).decode().split() == [PLAIN, MARKED_TREE]
    run("syntax", "xcrun", "swiftc", "-frontend", "-parse", *paths)
    run("profilee", "git", "checkout", "--quiet", "--detach", MARKED)


def same_app(name):
    def receipt(side, kind):
        return json.loads((results / side / name / (kind+".json")).read_bytes())

    def both(kind):
        return (receipt(side, kind) for side in ("clean", "marked"))

    a, b = both("link")
    assert a["argv"] == b["argv"] and a["cwd"] == b["cwd"]
    a, b = both("receipt")
    for field in ("inputs", "platform", "bundle", "executable", "identifier"):
        assert a[field] == b[field], field
    exe = a["executable"]
    assert a["contents"][exe]["sha256"] != b["contents"][exe]["sha256"], "same executable"


def main(side):
    pin, tree = {"clean": (PLAIN, PLAIN_TREE), "marked": (MARKED, MARKED_TREE)}[side]
    build.OUT = results / side / "tools"
    build.OUT.mkdir(parents=True)
    if side == "clean":
        create_marked_source()
    run("select", "git", "checkout", "--quiet", "--detach", pin)
    os.environ.update(PRODUCT=pin, TREE=tree)
    source, cli, apple = build.prepare()
    for name in ("presses", "windowed"):
        print(f"{side}: {name}", flush=True)
        build.OUT = results / side / name
        build.OUT.mkdir()
        app = build.sample(name) if side == "clean" else TEMP / name
        build.build("simulator", app, cli, apple, source)
        if side == "marked":
            same_app(name)


if __name__ == "__main__":
    main(sys.argv[1])

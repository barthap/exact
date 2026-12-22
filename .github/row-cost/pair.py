"""Build release apps for issue 5361 on one SDK and one simulator target."""
import json
import os
import sys
import traceback
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import build

CASES = ("reported", "navrichboth", "navlateboth", "still", "navlatebandboth")


def calendar(name):
    assert name in CASES
    app = build.TEMP / name
    app.mkdir()
    template = "navlateboth" if name == "still" else name
    source = (HERE / (template + ".contract")).read_text()
    if name == "still":
        binding = " scroll=position scrollend=commit"
        assert source.count(binding) == 1
        source = source.replace(binding, "")
    (app / "app.contract").write_text(source)
    manifest = dict(app=dict(id="com.example." + name, name="Visit " + name), host=dict(ios={}))
    (app / "app.json").write_text(json.dumps(manifest))
    return app


def main():
    results = build.OUT
    build.OUT = results / "tools"
    build.OUT.mkdir()
    sdk, cli, apple = build.prepare()
    failures = {}
    for name in CASES:
        print("Building", name, flush=True)
        build.OUT = results / name
        build.OUT.mkdir()
        try:
            build.build("simulator", calendar(name), cli, apple, sdk)
        except Exception:
            failures[name] = traceback.format_exc()
            print(failures[name], flush=True)
    (results / "failures.json").write_text(json.dumps(failures, indent=2))
    assert not failures, list(failures)


if __name__ == "__main__":
    assert os.environ["RUNNER_ENVIRONMENT"] == "github-hosted"
    main()

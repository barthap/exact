"""Swipe the signed 91-day calendars from run 51194364130 on an open Duo."""
import json
import os
from pathlib import Path
import re
import shutil
import subprocess as sp
import sys
import traceback
import uuid

sys.path.insert(0, str(Path(__file__).resolve().parent))
import duo
from duo import HERE, SIM, logged, read, sha, tree, write

RESULTS = HERE.parent / "cold-results"


def verify(name, sdk, pin):
    source = HERE / "products" / name
    receipt = source / "receipt.json"
    assert sha(receipt) == pin["receipt"]
    seal = json.loads(receipt.read_bytes())
    assert seal["sdk"] == sdk and seal["archive"] == pin["archive"]
    with (source / "sealed.json").open("xb") as f:
        f.write(receipt.read_bytes())
    ident = "com.example." + name
    app = duo.unpack(source, HERE / "apps" / name, ident)
    logged(RESULTS / f"{name}.log", "codesign", "--verify", "--deep", "--strict", app, timeout=60)
    return ident, app


def export(result, out):
    if result.is_dir():
        tool = ("xcrun", "xcresulttool")
        logged(out / "pictures.log", *tool, "export", "attachments", "--path", result,
               "--output-path", out / "pictures", timeout=120)
        for view in ("summary", "tests"):
            data = read(*tool, "get", "test-results", view, "--path", result)
            write(out / f"{view}.json", json.loads(data))


def swipe(udid, flags, ident, app, pin, tests, out):
    logged(out / "install.log", *SIM, "install", udid, app, timeout=180)
    try:
        installed = Path(read(*SIM, "get_app_container", udid, ident, "app")).resolve(strict=True)
        expected, actual = tree(app), tree(installed)
        write(out / "installed.json", dict(id=ident, expected=expected, installed=actual, udid=udid))
        assert expected == actual
        result = HERE / f"{out.name}.xcresult"
        stops = [1, 0] * 6
        if pin["middle"]:
            stops += [*range(1, 47), *([45, 46] * 3)]
        env = dict(CALENDAR_APP=out.name, STOPS=" ".join(map(str, stops)), SPEED=700)
        try:
            with duo.record(udid, flags, out):
                logged(out / "tests.log", "env", *[f"TEST_RUNNER_{k}={v}" for k, v in env.items()],
                       *tests, "-only-testing:Observe/Observe/testSwipe", "-resultBundlePath",
                       result, timeout=1800)
        finally:
            export(result, out)
    finally:
        logged(out / "remove.log", *SIM, "uninstall", udid, ident, timeout=120)


def check_process(error, out):
    log = b"\n".join(p.read_bytes() for p in out.rglob("*.log"))
    killed = re.search(rb"\b(SIGKILL|killed|signal 9|exit (code|status) 137)\b", log, re.I)
    paths = {HERE / "hinge"}
    while error is not None:
        if isinstance(error, sp.CalledProcessError):
            killed = killed or error.returncode in (-9, 137)
            paths.update(Path(p) for i in error.cmd if (p := shutil.which(str(i))))
        error = error.__context__
    if not killed or not shutil.which("santactl"):
        return
    paths.update(p for p in HERE.rglob("*") if p.is_file() and p.parent.suffix in (".app", ".xctest"))
    paths.update(Path(os.fsdecode(p)) for p in re.findall(rb"(/Applications/Xcode_[^\s'\"()]+/bin/[\w-]+)", log))
    rules = {}
    for p in sorted({str(p.resolve()) for p in paths if p.is_file() and os.access(p, os.X_OK)}):
        rule = sp.run(["santactl", "fileinfo", "--key", "Rule", p], capture_output=True, timeout=30)
        query = 'process BEGINSWITH[c] "santa" AND eventMessage CONTAINS ' + json.dumps(p)
        events = sp.run(["log", "show", "--last", "10m", "--style", "compact", "--predicate", query],
                        capture_output=True, timeout=60)
        denial = re.search(rb"\b(deny|denied|block(?:ed)?)\b", events.stdout, re.I)
        rules[p] = dict(file=rule.returncode, rule=rule.stdout.decode(errors="replace").strip()[:160],
                        log=events.returncode, matchingDenial=bool(denial))
    write(out / "process-rules.json", rules)
    raise SystemExit("A process was killed. See process-rules.json.")


def main(setup):
    assert not any(k.endswith("DYLD_INSERT_LIBRARIES") for k in os.environ)
    pins = json.loads((HERE / "pins.json").read_bytes())
    apps = {k: verify(k, pins["sdk"], v) for k, v in pins["apps"].items()}
    helper = "scripts/duo/hinge_helper.m"
    assert pins["hinge"] == read("git", "hash-object", "--no-filters", helper)
    write(setup / "plan.json", dict(pins=pins, recipe=(HERE / "recipe").read_text().strip(),
          sources={p.name: sha(p) for p in HERE.iterdir() if p.is_file()},
          project=sha(HERE / "Observe.xcodeproj/project.pbxproj"),
          xcode=read("xcodebuild", "-version"), os=read("sw_vers"), cpu=read("sysctl", "-n", "machdep.cpu.brand_string")))
    shutil.copyfile(HERE / "Observe.swift", setup / "Formatted.swift")
    runtime = duo.runtime(pins, setup)
    hinge = duo.signed_hinge(setup)
    build = ["xcodebuild", "-project", HERE / "Observe.xcodeproj", "-scheme", "Observe",
             "-derivedDataPath", HERE / "tests", "-jobs", "1", "-parallel-testing-enabled", "NO",
             "ARCHS=arm64", "CODE_SIGNING_ALLOWED=NO"]
    logged(setup / "build.log", *build, "-destination", "generic/platform=iOS Simulator",
           "build-for-testing", timeout=360)
    used = {uuid.UUID(d["udid"]) for group in duo.devices().values() for d in group}
    failures = {}
    with duo.fresh_phone(setup / "phone", runtime, used) as udid, duo.opened(udid, hinge, setup) as flags:
        tests = [*build, "-destination", "id=" + udid, "test-without-building"]
        logged(setup / "runner.log", *tests, "-only-testing:Observe/Observe/testRunner", timeout=300)
        for name, (ident, app) in apps.items():
            print("Swiping", name, flush=True)
            out = RESULTS / name
            out.mkdir()
            try:
                swipe(udid, flags, ident, app, pins["apps"][name], tests, out)
            except Exception as error:
                failures[name] = traceback.format_exc()
                print(failures[name], flush=True)
                check_process(error, out)
    write(RESULTS / "failures.json", failures)
    assert not failures, list(failures)


if __name__ == "__main__":
    setup = RESULTS / "setup"
    setup.mkdir(parents=True)
    try:
        main(setup)
    except Exception as error:
        check_process(error, RESULTS)
        raise

"""Tap a link once, then look for the last row above the bar."""
import json, os, shutil, traceback, uuid
from pathlib import Path
from native import ID, open_build
from visit import HERE, PHONE, SIM, devices, fresh_phone, logged, read, sha, tree, write


def runtime(out):
    choices = json.loads(read(*SIM, "list", "runtimes", "-j"))["runtimes"]
    write(out / "runtimes.json", choices)
    match, = [r for r in choices if r["identifier"].startswith("com.apple.CoreSimulator.SimRuntime.iOS-")
              and r["isAvailable"] and (r["version"], r["buildversion"]) == ("26.5", "23F77")
              and "arm64" in r["supportedArchitectures"]
              and PHONE in [p["identifier"] for p in r["supportedDeviceTypes"]]]
    return match["identifier"]


def tests_from(nodes):
    for node in nodes:
        if node["nodeType"] == "Test Case":
            yield node["nodeIdentifier"], node["result"]
        yield from tests_from(node.get("children", []))


def checked_phone(udid, routes, tests, summary):
    phone, = tests["devices"]
    keys = "deviceId modelName platform osVersion osBuildNumber architecture".split()
    assert [phone[k] for k in keys] == [udid, "iPhone 17 Pro", "iOS Simulator", "26.5", "23F77", "arm64"]
    config, = summary["devicesAndConfigurations"]
    assert config["device"] == phone
    for report in summary, config:
        assert report["passedTests"] == len(routes)
        assert not any(report[k] for k in ("failedTests", "skippedTests", "expectedFailures"))
    actual = sorted(tests_from(tests["testNodes"]))
    assert actual == sorted(("Observe/" + selector(route) + "()", "Passed") for route in routes), actual


def selector(route):
    return "test" + route.title().replace("-", "")


def visit(common, udid, out, routes):
    out.mkdir()
    cases = ["-only-testing:Observe/Observe/" + selector(route) for route in routes]
    result = HERE / (udid + "-" + out.name + ".xcresult")
    assert not result.exists()
    reports = {}
    try:
        logged(out / "tests.log", *common, "-destination", "id=" + udid, "test-without-building",
               "-resultBundlePath", result, *cases, timeout=600 if routes == ["runner"] else 1800)
    finally:
        if result.exists():
            tool = ["xcrun", "xcresulttool"]
            logged(out / "attachments.log", *tool, "export", "attachments", "--path", result,
                   "--output-path", out / "pictures", timeout=120)
            for page in "summary", "tests":
                reports[page] = json.loads(read(*tool, "get", "test-results", page, "--path", result))
                write(out / (page + ".json"), reports[page])
    checked_phone(udid, routes, **reports)


def install(udid, app, out):
    logged(out / "install.log", *SIM, "install", udid, app, timeout=180)
    path = Path(read(*SIM, "get_app_container", udid, ID, "app")).resolve(strict=True)
    actual, expected = tree(path), tree(app)
    write(out / "installed.json", dict(path=str(path), expected=expected, actual=actual))
    assert actual == expected


def main():
    root = HERE.parent / "first-opens"
    out = root / "setup"
    out.mkdir(parents=True)
    plan = json.loads((HERE / "opens.json").read_text())
    write(out / "plan.json", dict(press=plan, tip=read("git", "log", "-1", "--format=%H %T"),
          sources={p.name:sha(p) for p in HERE.iterdir() if p.is_file()}, free=shutil.disk_usage(HERE).free,
          xcode=read("xcodebuild", "-version"), os=read("sw_vers"), arch=read("uname", "-m")))
    shutil.copyfile(HERE / "Observe.swift", out / "Formatted.swift")
    assert "DYLD_INSERT_LIBRARIES" not in os.environ
    assert read("git", "rev-parse", "HEAD") == os.environ["GITHUB_SHA"]
    apps = open_build(plan["packages"])
    assert sorted(apps) == sorted(plan["order"].values())
    rid = runtime(out)
    common = ["xcodebuild", "-project", HERE / "Observe.xcodeproj", "-scheme", "Observe",
              "-derivedDataPath", HERE / "tests", "-jobs", "1", "-parallel-testing-enabled", "NO",
              "ARCHS=arm64", "CODE_SIGNING_ALLOWED=NO"]
    logged(out / "compile.log", *common, "-destination", "generic/platform=iOS Simulator",
           "build-for-testing", timeout=300)
    used = {uuid.UUID(d["udid"]) for group in devices().values() for d in group}
    failures = {}
    with fresh_phone(out / "template", rid, used) as template:
        visit(common, template, out / "ready", ["runner"])
        logged(out / "shutdown.log", *SIM, "shutdown", template, timeout=300)
        for which, name in plan["order"].items():
            print(name, flush=True)
            folder = root / which
            try:
                with fresh_phone(folder, rid, used, template) as udid:
                    visit(common, udid, folder / "ready", ["runner"])
                    install(udid, apps[name], folder)
                    visit(common, udid, folder / "opened", plan["links"])
            except Exception:
                failures[which] = traceback.format_exc()
                print(failures[which], flush=True)
    write(out / "failures.json", failures)
    assert not failures, list(failures)


if __name__ == "__main__":
    main()

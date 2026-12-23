"""Film the exact hit test and clip on an unfolded Duo with a small UIKit scene."""
import json, os, plistlib, shutil, sys, time, traceback, uuid
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import duo
from duo import HERE, SIM, logged, read, sha, tree, write
from home import RESULTS, check_process

ID = "org.example.indicator"


def replace(source, before, after):
    assert source.count(before) == 1, before
    return source.replace(before, after)


def build(out):
    app = HERE / "Rail.app"
    app.mkdir()
    scene = dict(UIApplicationSupportsMultipleScenes=False, UISceneConfigurations=dict(UIWindowSceneSessionRoleApplication=[
        dict(UISceneConfigurationName="Default", UISceneDelegateClassName="Rail.Scene")]))
    info = dict(CFBundleExecutable="Rail", CFBundleIdentifier=ID, CFBundleName="Rail", CFBundlePackageType="APPL",
                CFBundleVersion="1", MinimumOSVersion="18.0", CFBundleSupportedPlatforms=["iPhoneSimulator"],
                UIDeviceFamily=[1, 2], LSRequiresIPhoneOS=True, UILaunchScreen={}, UIApplicationSceneManifest=scene)
    (app / "Info.plist").write_bytes(plistlib.dumps(info))
    style, harness, tables = [HERE / f"{p}.swift" for p in ("Style", "Harness", "Tables")]
    # Use the repository's hit-test scene tables and supply a clip rect for the list.
    stub, _ = harness.read_text().split("@main")
    stub = replace(stub, "  var ranks:", "  var clips: [UInt32: ExactSceneClipRect] = [:]\n  var ranks:")
    tables.write_text(replace(stub, "    table == .paintorder", "    if table == .cliprect { return clips[id] as? T }\n    return table == .paintorder"))

    swift = ("xcrun", "--sdk", "iphonesimulator", "swiftc", "-parse-as-library",
             "-swift-version", "5", "-target", "arm64-apple-ios18.0-simulator")
    logged(out / "list.log", *swift, "-module-name", "Rail", style, tables, HERE / "List.swift", "-o", app / "Rail", timeout=180)
    # Only the standalone harness needs the comparison switch from wave1_host_fixes.
    compare = HERE / "Compare.swift"
    compare.write_text(replace(style.read_text(), "if !mayHit(child, p, event)",
                               "if prunesHits(view) && !mayHit(child, p, event)"))
    check = HERE / "compare"
    logged(out / "harness.log", *swift, compare, harness, "-o", check, timeout=180)
    for product in (app, check):
        read("codesign", "--force", "--sign", "-", product)
        read("codesign", "--verify", "--strict", product)
    return app, check


@contextmanager
def turns(phone, helper, folder):
    container = read(*SIM, "get_app_container", phone, "org.exact.observe.xctrunner", "data")
    channel = Path(container, "Documents").resolve(strict=True) / "turn"
    os.mkfifo(channel, 0o600)
    with channel.open("r+b", buffering=0) as requests, ThreadPoolExecutor(1) as pool:
        def answer():
            for expected, pose in ((b"T", "landscape-left"), (b"B", "portrait")):
                got = requests.read(1)
                if got == b"!":  # The test ended early.
                    return
                assert got == expected, got
                logged(folder / f"turn-{pose}.log", *SIM, "spawn", phone, helper, "orient", pose, timeout=30)

        turning = pool.submit(answer)
        try:
            yield
        finally:
            requests.write(b"!")
            turning.result()


def main(out):
    assert not any(k.endswith("DYLD_INSERT_LIBRARIES") for k in os.environ)
    write(out / "plan.json", dict(commits=(HERE / "recipe").read_text().splitlines(),
          sources={p.name: sha(p) for p in HERE.iterdir() if p.is_file()},
          project=tree(HERE / "Observe.xcodeproj"), hinge=sha(Path("scripts/duo/hinge_helper.m")),
          xcode=read("xcodebuild", "-version"), os=read("sw_vers"), arch=read("uname", "-m")))
    for src in ("Observe.swift", "List.swift"):
        read("xcrun", "swift-format", "format", "-i", HERE / src)
        read("xcrun", "swift-format", "lint", "--strict", HERE / src)
        shutil.copyfile(HERE / src, out / src)

    duo.aim_at_inner_panel(out)
    app, check = build(out)
    helper = duo.signed_hinge(out)
    write(out / "products.json", dict(app=tree(app), harness=sha(check), helper=sha(helper),
          sources={p.name: sha(p) for p in HERE.glob("*.swift")}))
    args = ["xcodebuild", "-project", HERE / "Observe.xcodeproj", "-scheme", "Observe",
            "-derivedDataPath", HERE / "tests", "-jobs", "1", "-parallel-testing-enabled", "NO",
            "-disableAutomaticPackageResolution", "ARCHS=arm64", "CODE_SIGNING_ALLOWED=NO"]
    logged(out / "build.log", *args, "-destination", "generic/platform=iOS Simulator", "build-for-testing", timeout=360)
    pins = json.loads((HERE / "pins.json").read_bytes())
    runtime = duo.runtime(pins, out)
    used = {uuid.UUID(d["udid"]) for group in duo.devices().values() for d in group}
    failures = {}
    only = "-only-testing:Observe/Observe/test"
    with duo.fresh_phone(out / "template", runtime, used) as template:
        logged(out / "shutdown.log", *SIM, "shutdown", template, timeout=300)
        for mode in ("List", "Content", "Inset", "Open"):
            print("Reading", mode)
            folder = RESULTS / mode
            try:
                with duo.fresh_phone(folder, runtime, used, template) as phone:
                    logged(folder / "install.log", *SIM, "install", phone, app, timeout=180)
                    actual = tree(Path(read(*SIM, "get_app_container", phone, ID, "app")).resolve(strict=True))
                    write(folder / "installed-app.json", dict(contents=actual))
                    assert actual == tree(app)
                    warm = folder / "cover"
                    warm.mkdir()
                    duo.test(phone, [*args, only + "Runner"], warm)
                    with turns(phone, helper, folder), duo.opened(phone, helper, folder) as flags:
                        hits = folder / "hits.log"
                        logged(hits, *SIM, "spawn", phone, check, timeout=180)
                        assert "STYLE_ZPOSITION_HITTEST_PASSED" in hits.read_text()
                        with duo.record(phone, flags, folder):
                            duo.test(phone, [*args, only + mode], folder)
            except Exception as error:
                failures[mode] = traceback.format_exc()
                check_process(error, folder)
    write(RESULTS / "failures.json", failures)
    assert not failures, list(failures)


def command(event, args):
    if event == "subprocess.Popen":
        with (RESULTS / "commands.jsonl").open("a") as f:
            print(json.dumps([time.time(), *map(os.fsdecode, args[1])]), file=f)


if __name__ == "__main__":
    out = RESULTS / "setup"
    out.mkdir(parents=True)
    sys.addaudithook(command)
    try:
        main(out)
    except Exception as error:
        check_process(error, RESULTS)
        raise

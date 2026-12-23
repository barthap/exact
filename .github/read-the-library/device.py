"""Press the reader's own button on a fresh Android device."""
from hashlib import sha256
import json
import re
import struct
import subprocess
import time
import xml.etree.ElementTree as ET

SERIAL = "emulator-5554"
BUTTON = "Read library data"
EXPECTED = {
    "stale": "Wrong bytes for com_android_billingclient_registration_info in fr-FR",
    "read": "Shop read both Play files. All 12 checks passed.",
}


class Device:
    def __init__(self, sdk, trace, *, software):
        self.path = sdk / "platform-tools/adb"
        self.timeout = 300 if software else 90
        self.trace = trace
        self.start = time.monotonic()

    def record(self, **event):
        event["seconds"] = time.monotonic() - self.start
        print(json.dumps(event), file=self.trace, flush=True)

    def adb(self, *args, timeout=None):
        verb = args[1] if args[0] in {"shell", "exec-out", "emu"} else args[0]
        if args[:2] == ("shell", "pm"):
            verb += " " + args[2]
        limit = self.timeout if timeout is None else timeout
        self.record(start=verb, timeout=limit)
        ok = False
        try:
            output = subprocess.check_output([self.path, "-s", SERIAL, *args], timeout=limit)
            ok = True
            return output
        finally:
            self.record(end=verb, ok=ok)

    def shell(self, *args):
        return self.adb("shell", *args).decode().strip()

    def views(self, package):
        path = "/data/local/tmp/reader.xml"
        self.shell("rm", "-f", path)  # A failed dump must never reuse the last screen.
        message = self.shell("uiautomator", "dump", path)
        if path not in message:
            return []
        root = ET.fromstring(self.adb("exec-out", "cat", path))
        return [n.attrib for n in root.iter("node") if n.get("package") == package]

    @staticmethod
    def match(nodes, label):
        return [n for n in nodes if any(" ".join(n.get(k, "").split()) == label
                                        for k in ("text", "content-desc"))]

    def capture(self, package, label, dest):
        start = time.monotonic()
        while time.monotonic() - start < self.timeout:
            first = self.views(package)
            if first:
                image = self.adb("exec-out", "screencap", "-p")
                assert image[:16] == bytes.fromhex("89504e470d0a1a0a0000000d49484452")
                last = self.views(package)
                frame = dict(before=first, after=last, image=sha256(image).hexdigest())
                dest.with_suffix(".png").write_bytes(image)
                dest.with_suffix(".json").write_text(json.dumps(frame, indent=2))
                if all(self.match(v, label) and self.match(v, BUTTON) for v in (first, last)):
                    return self.match(last, BUTTON), struct.unpack_from(">II", image, 16)
            time.sleep(0.5)
        raise TimeoutError(f"Did not see {label!r}")

    @staticmethod
    def point(buttons, size):
        w, h = size
        targets = [b for b in buttons if b.get("clickable") == "true"] or buttons
        bounds, = {b["bounds"] for b in targets}
        pattern = r"\[(\d+),(\d+)\]\[(\d+),(\d+)\]"
        x, y, right, bottom = map(int, re.fullmatch(pattern, bounds).groups())
        assert 0 <= x < right <= w and 0 <= y < bottom <= h
        return str((x + right) // 2), str((y + bottom) // 2)

    def read(self, name, work, proof):
        receipt = json.loads((proof / f"{name}.json").read_bytes())
        apk = work / name / "reader.apk"
        package = receipt["package"]
        assert package == "dev.exact.nativecallsfixture"
        assert re.fullmatch(r"[A-Za-z0-9_.]+", receipt["activity"])
        assert sha256(apk.read_bytes()).hexdigest() == receipt["apk"]
        assert not self.shell("pm", "list", "packages", package)
        staged = f"/data/local/tmp/{name}.apk"
        self.adb("push", str(apk), staged)
        assert self.shell("pm", "install", staged) == "Success"
        try:
            path = self.shell("pm", "path", package).removeprefix("package:")
            assert re.fullmatch(r"/data/app/[A-Za-z0-9_./+=~-]+/base\.apk", path)
            assert sha256(self.adb("exec-out", "cat", path)).hexdigest() == receipt["apk"]
            installed = self.shell("dumpsys", "package", package)
            assert "primaryCpuAbi=arm64-v8a" in installed
            assert re.search(r"\btargetSdk=36\b", installed)
            for launch in ("first", "again"):
                dest = proof / f"{name}-{launch}"
                dest.mkdir()
                self.shell("am", "force-stop", package)
                self.shell("input", "keyevent", "KEYCODE_WAKEUP")
                self.shell("wm", "dismiss-keyguard")
                screen = package + "/" + receipt["activity"]
                opened = self.shell("am", "start", "-W", "-n", screen)
                print(name, launch, opened, flush=True)
                assert re.search(r"(?m)^Status: ok\s*$", opened)
                tap = self.point(*self.capture(package, "Waiting", dest / "opened"))
                self.shell("input", "tap", *tap)
                result = EXPECTED[name]
                self.capture(package, result, dest / "response")
                (dest / "tap.json").write_text(json.dumps(dict(
                    apk=receipt["apk"], component=screen, launch=opened, point=tap, result=result)))
                print(result, flush=True)
        finally:
            assert b"Success" in self.adb("uninstall", package)
        assert not self.shell("pm", "list", "packages", package)

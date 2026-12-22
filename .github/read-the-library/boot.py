"""Boot the stock Google APIs image with Android's ARM translation."""
import grp
from hashlib import sha256
import json
import os
from pathlib import Path
import stat
import subprocess
import sys
import time

IMAGE = "system-images;android-30;google_apis;x86_64"
BUILD_PROP = "beaeee04d595c9775faab0dc9797c0e507b9f56168529da7f388e829338401fc"


def boot_command(sdk):
    emulator = [str(sdk / "emulator/emulator"), "-avd", "Reader", "-port", "5554",
                "-no-window", "-no-audio", "-no-snapshot", "-no-boot-anim", "-no-metrics",
                "-accel", "on", "-gpu", "swiftshader"]
    user = os.getuid()
    assert user and user == os.geteuid()
    kvm = Path("/dev/kvm")
    assert stat.S_ISCHR(kvm.stat().st_mode)
    if not os.access(kvm, os.R_OK | os.W_OK):
        assert grp.getgrgid(kvm.stat().st_gid).gr_name == "kvm"
        # Run only this process with the device's existing group, as the same user.
        names = ("HOME", "USER", "PATH", "LANG", "ANDROID_HOME", "ANDROID_AVD_HOME")
        env = [f"{k}={os.environ[k]}" for k in names]
        emulator = ["sudo", "-n", "-u", f"#{user}", "-g", "kvm", "--", "env", "-i", *env, *emulator]
    return emulator


def main(sdk, work, proof):
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from device import Device
    home = work / "avds"
    home.mkdir()
    os.environ.update(ANDROID_HOME=str(sdk), ANDROID_AVD_HOME=str(home))
    cmd = boot_command(sdk)
    tools = sdk / "cmdline-tools/latest/bin"
    subprocess.run([tools / "sdkmanager", f"--sdk_root={sdk}", "--install", IMAGE, "emulator"],
                   stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, check=True)
    prop = sdk.joinpath(*IMAGE.split(";"), "build.prop")
    assert sha256(prop.read_bytes()).hexdigest() == BUILD_PROP
    subprocess.run([tools / "avdmanager", "create", "avd", "-n", "Reader", "-k", IMAGE,
                    "-d", "pixel_2", "-p", home / "Reader.avd"], input=b"no\n", check=True)
    d = Device(sdk)
    subprocess.run([d.path, "start-server"], check=True)
    with (work / "boot.log").open("w+b") as log, subprocess.Popen(
            cmd, stdin=subprocess.DEVNULL, stdout=log, stderr=log) as phone:
        try:
            deadline = time.monotonic() + 480
            while True:
                assert phone.poll() is None and time.monotonic() < deadline, "Phone did not boot"
                try:
                    d.adb("wait-for-device", timeout=5)
                except subprocess.TimeoutExpired:
                    continue
                if d.shell("getprop", "sys.boot_completed") == "1":
                    break
                time.sleep(2)

            keys = ["ro.build.version.sdk", "ro.product.cpu.abilist",
                    "ro.dalvik.vm.native.bridge", "ro.build.fingerprint"]
            api, abis, bridge, fingerprint = [d.shell("getprop", k) for k in keys]
            assert api == "30" and "arm64-v8a" in abis.split(",") and bridge.endswith(".so")
            (proof / "device.json").write_text(json.dumps(dict(
                api=api, abis=abis, bridge=bridge, build=fingerprint, prop=BUILD_PROP)))
            d.shell("input", "keyevent", "KEYCODE_WAKEUP")
            d.shell("wm", "dismiss-keyguard")
            for name in ("stale", "read"):
                d.read(name, work, proof)
        finally:
            if phone.poll() is None:
                subprocess.run([d.path, "-s", "emulator-5554", "emu", "kill"], timeout=20)
                try:
                    phone.wait(30)
                except subprocess.TimeoutExpired:
                    phone.kill()
            if phone.poll():
                log.seek(0)
                print(log.read()[-2048:].decode(errors="replace"))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))

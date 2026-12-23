"""Boot the stock Google APIs image with Android's ARM translation."""
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
import time

IMAGE = "system-images;android-30;google_apis;x86_64"
BUILD_PROP = "beaeee04d595c9775faab0dc9797c0e507b9f56168529da7f388e829338401fc"


def boot_command(sdk):
    assert os.getuid() == os.geteuid() != 0
    kvm = Path("/dev/kvm")
    env = {k: os.environ[k] for k in ("HOME", "USER", "PATH", "LANG", "ANDROID_HOME", "ANDROID_AVD_HOME")}
    if os.access(kvm, os.R_OK | os.W_OK):
        assert stat.S_ISCHR(kvm.stat().st_mode)
        accel, cores = "on", "2"
    else:
        accel, cores = "off", "1"
        env["ANDROID_I_WANT_MY_TCG"] = "yes"
    return [str(sdk / "emulator/emulator"), "-avd", "Reader", "-port", "5554",
            "-no-window", "-no-audio", "-no-snapshot", "-no-boot-anim", "-no-metrics",
            "-accel", accel, "-cores", cores, "-gpu", "swiftshader"], env, accel == "off"


def boot_errors(log):
    for raw in log:
        line = raw.decode(errors="replace").strip()
        if (re.search(r"\b(error|panic|fatal)\b", line, re.I)
                and not re.search(r"key|token|secret|password|auth|cert|bearer|cookie|://", line, re.I)):
            yield line[:256]


def wait_for_boot(device, phone, log, progress):
    start = time.monotonic()
    last = None
    while True:
        elapsed = time.monotonic() - start
        if (code := phone.poll()) is not None or elapsed > 45 * 60:
            with log.open("rb") as stream:
                errors = list(boot_errors(stream))[-8:]
            record = dict(status="exited" if code is not None else "timed out",
                          exit=code, seconds=elapsed, errors=errors)
            print(json.dumps(record), file=progress, flush=True)
            raise RuntimeError(record)
        try:
            state = "booting"
            if device.adb("wait-for-device", "shell", "getprop", "sys.boot_completed", timeout=10).strip() == b"1":
                user = device.adb("shell", "am", "get-started-user-state", "0", timeout=60)
                state = "booted" if user.strip() == b"RUNNING_UNLOCKED" else "waiting for user 0"
        except subprocess.TimeoutExpired:
            state = "waiting for adb"
        except subprocess.CalledProcessError as error:
            state = f"adb exited with code {error.returncode}"
        if last != state:
            record = dict(status=state, seconds=time.monotonic() - start)
            print(json.dumps(record), flush=True)
            print(json.dumps(record), file=progress, flush=True)
            if state == "booted":
                return
            last = state
        time.sleep(2)


def main(sdk, work, proof):
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from device import Device
    home = work.with_name("reader-avds")
    home.mkdir()
    os.environ.update(ANDROID_HOME=str(sdk), ANDROID_AVD_HOME=str(home))
    cmd, env, software = boot_command(sdk)
    tools = sdk / "cmdline-tools/latest/bin"
    subprocess.run([tools / "sdkmanager", f"--sdk_root={sdk}", "--install", IMAGE, "emulator"],
                   stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, check=True)
    prop = sdk.joinpath(*IMAGE.split(";"), "build.prop")
    assert sha256(prop.read_bytes()).hexdigest() == BUILD_PROP
    build = Path(__file__).with_name("build.py")
    subprocess.run([sys.executable, "-I", "-B", build, sdk, work, proof], check=True)
    subprocess.run([tools / "avdmanager", "create", "avd", "-n", "Reader", "-k", IMAGE,
                    "-d", "pixel_2", "-p", home / "Reader.avd"], input=b"no\n", check=True)
    log = home / "boot.log"
    with (
        (proof / "boot.jsonl").open("x") as progress,
        (proof / "commands.jsonl").open("x") as trace,
        log.open("xb") as stream,
    ):
        d = Device(sdk, trace, software=software)
        subprocess.run([d.path, "start-server"], check=True)
        print(json.dumps(dict(status="starting", emulator=cmd[1:])), file=progress, flush=True)
        with subprocess.Popen(cmd, env=env, stdin=subprocess.DEVNULL, stdout=stream, stderr=stream) as phone:
            try:
                wait_for_boot(d, phone, log, progress)
                keys = ["ro.build.version.sdk", "ro.product.cpu.abilist",
                        "ro.dalvik.vm.native.bridge", "ro.build.fingerprint"]
                api, abis, bridge, fingerprint = [d.shell("getprop", k) for k in keys]
                assert api == "30" and "arm64-v8a" in abis.split(",") and bridge.endswith(".so")
                (proof / "device.json").write_text(json.dumps(dict(
                    api=api, abis=abis, bridge=bridge, build=fingerprint, prop=BUILD_PROP)))
                for name in ("stale", "read"):
                    d.read(name, work, proof)
            finally:
                if phone.poll() is None:
                    try:
                        d.adb("emu", "kill", timeout=20)
                        phone.wait(30)
                    except (subprocess.TimeoutExpired, subprocess.CalledProcessError):
                        phone.kill()


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))

"""Build an intact reader and one that should name a bad file on screen."""
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import zipfile

kit = Path(__file__).resolve().parent


def build(name, sdk, work, proof):
    from app import build_app
    import raw

    folder = work / name
    folder.mkdir()
    app = folder / "reader"
    apk = folder / "reader.apk"
    data = raw.from_billing(kit)
    checks = build_app(app, data)
    if name == "stale":
        key = "res/raw/com_android_billingclient_registration_info.binarypb"
        file = data[key]
        data[key] = file[:-1] + bytes([file[-1] ^ 1])
        module = app / "modules/counter/android"
        (module / "billing-data.aar").unlink()
        raw.write_aar(module, data)

    assert not any(p.is_symlink() for p in app.rglob("*"))
    inputs = {p.relative_to(app).as_posix(): sha256(p.read_bytes()).hexdigest()
              for p in app.rglob("*") if p.is_file()}
    assert checks == 12 and inputs == json.loads((kit / "readers.json").read_bytes())[name]
    subprocess.run(["sh", "android/hybrid/build.sh", app, "--out", apk,
                    "--profile", "host-dev", "--core"], check=True)

    with zipfile.ZipFile(apk) as z:
        assert len(set(z.namelist())) == len(z.namelist())
        assert any(k.startswith("lib/arm64-v8a/") and k.endswith(".so") for k in z.namelist())
        assert data == {k: z.read(k) for k in z.namelist() if k.startswith("res/raw")}

    def tool(name, *args):
        return subprocess.check_output(
            [sdk / "build-tools/37.0.0" / name, *args, apk], text=True)

    signatures = tool("apksigner", "verify", "--print-certs")
    package = tool("aapt2", "dump", "badging")
    assert re.search(rf"(?m)^package: name='{re.escape(raw.PACKAGE)}'", package)
    assert re.search(r"(?m)^targetSdkVersion:'36'$", package)
    activity, = re.findall(r"(?m)^launchable-activity: name='([A-Za-z0-9_.]+)'", package)
    resources = tool("aapt2", "dump", "resources")
    ids = re.findall(r"(?m)^\s*resource (0x[0-9a-f]+) raw/(\S+)", resources)
    assert len(dict(ids)) == len(ids) and sorted(v for _, v in ids) == sorted(raw.names(data))
    record = dict(package=raw.PACKAGE, activity=activity, checks=checks, inputs=inputs,
                  resources={k: sha256(v).hexdigest() for k, v in data.items()}, ids=ids,
                  signer=signatures, apk=sha256(apk.read_bytes()).hexdigest())
    (proof / f"{name}.json").write_text(json.dumps(record, indent=2))


def main(installed, work, proof):
    sys.path.insert(0, str(kit))
    work.mkdir()
    sdk = work / "sdk"
    # The SDK otherwise takes the newest preview platform on the machine.
    ndks = ["ndk/27.3.13750724", "ndk/27.1.12297006"]
    ndk = next(n for n in ndks if (installed / n).is_dir())
    tools = [ndk, "platforms/android-36", "build-tools/37.0.0"]
    (proof / "build-tools.json").write_text(json.dumps(tools))
    for piece in tools:
        (sdk / piece).parent.mkdir(parents=True, exist_ok=True)
        (sdk / piece).symlink_to((installed / piece).resolve(strict=True))
    os.environ.update(ANDROID_HOME=str(sdk), ANDROID_SDK_ROOT=str(sdk),
                      ANDROID_NDK_HOME=str(sdk / ndk),
                      CLANG_PATH=str(sdk / ndk / "toolchains/llvm/prebuilt/linux-x86_64/bin"),
                      KOTLINC=str(Path(shutil.which("kotlinc")).resolve()))
    for name in ("stale", "read"):
        print(f"Building {name}", flush=True)
        build(name, sdk, work, proof)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))

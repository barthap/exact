"""The files and locale variants the reader should open."""
from hashlib import sha256
import json
from pathlib import Path
import zipfile

PACKAGE = "dev.exact.nativecallsfixture"
AAR_PACKAGE = "example.billing.data"


def from_billing(kit):
    # Use just the data. Loading the Billing client would need a full SDK test.
    pin = json.loads((kit / "billing.json").read_bytes())
    source = kit / "billing-9.1.0.aar"
    assert source.stat().st_size == pin["size"]
    assert sha256(source.read_bytes()).hexdigest() == pin["sha256"]
    with zipfile.ZipFile(source) as z:
        assert len(set(z.namelist())) == len(z.namelist())
        files = [
            "res/raw/com_android_billingclient_heterodyne_info",
            "res/raw/com_android_billingclient_registration_info.binarypb",
        ]
        data = {name: z.read(name) for name in files}
        for ext in ("json", "txt"):
            data[f"res/raw/license_{ext}.{ext}"] = z.read(f"third_party_licenses.{ext}")
    return data | {
        "res/raw/timetable.pb": bytes(range(256))*24,
        "res/raw-en/timetable.binarypb": b"English\0"*500,
        "res/raw-en-rGB/timetable": b"UK\x00\xff",
        "res/raw/line_end.txt": b"Western terminal",
        "res/raw/tram_stop": b"\x00King\x00River\x00",
        "res/raw/fare.json": b'{"cost":12}',
        "res/raw-v35/fare.pb": b"\x08\x0c",
        "res/raw/none": b""
    }


def write_aar(module, data):
    manifest = (
        '<manifest xmlns:a="http://schemas.android.com/apk/res/android" '
        f'package="{AAR_PACKAGE}"><uses-sdk a:minSdkVersion="23"/><application/></manifest>'
    )
    with zipfile.ZipFile(module / "billing-data.aar", "x") as z:
        for name, value in [("AndroidManifest.xml", manifest), *sorted(data.items())]:
            z.writestr(zipfile.ZipInfo(name), value)


def names(data):
    return {Path(p).stem: p for p in data if Path(p).parent.name == "raw"}


def selected(data, name, api, locale):
    if name == "timetable" and locale.startswith("en"):
        return "res/raw-en-rGB/timetable" if locale == "en-GB" else "res/raw-en/timetable.binarypb"
    if name == "fare" and api >= 35:
        return "res/raw-v35/fare.pb"
    return names(data)[name]

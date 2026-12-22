"""Assemble the Android manifest shared by the hybrid APK and Play input."""
import json
import os
from pathlib import Path
import re
import sys
from xml.sax.saxutils import quoteattr


def settings(path):
    config = json.loads(path.read_bytes()) if path.is_file() else {}
    if not isinstance(config, dict):
        raise ValueError("app.json must be an object")

    def section(parent, key, name):
        value = parent.get(key)
        if value is None:
            return {}
        if not isinstance(value, dict):
            raise ValueError(f"{name} must be an object")
        return value

    app = section(config, "app", "app")
    host = section(config, "host", "host")
    return config, app, section(host, "android", "host.android")


def apk_version(app, android):
    name = os.environ.get("EXACT_VERSION", app.get("version"))
    code = os.environ.get("EXACT_BUILD_NUMBER", android.get("buildNumber", app.get("buildNumber")))
    if name is None and code is None:
        return ""
    if name is not None and (not isinstance(name, str) or not re.fullmatch(r"[0-9]+(\.[0-9]+){0,2}", name)):
        raise ValueError("Set EXACT_VERSION or app.version to a numeric version with one to three parts.")
    if code is None:
        code = "1"  # app.buildNumber default
    if not isinstance(code, str) or not re.fullmatch(r"[1-9][0-9]{0,9}", code) or int(code) > 2100000000:
        raise ValueError("Set EXACT_BUILD_NUMBER or host.android.buildNumber to an integer from 1 to 2100000000.")
    return f"{code}:{name or ''}"


def launch_theme(settings):
    if "launchTheme" not in settings:
        return None
    theme = settings["launchTheme"]
    if not isinstance(theme, str) or not re.fullmatch(r"@style/[a-zA-Z_]\w*(?:\.\w+)*", theme, re.ASCII):
        raise ValueError("host.android.launchTheme must name a local @style resource")
    return theme


def stage(source, output, package, label, game, cleartext, icon, app):
    xml = Path(source).read_text().replace('"EXACT_PACKAGE"', quoteattr(package))
    if game:
        xml = xml.replace('android:minSdkVersion="29"', 'android:minSdkVersion="33"')
        xml = xml.replace('<application', '<uses-feature android:name="android.hardware.vulkan.version" android:version="0x401000" android:required="true" />\n    <application', 1)
    if icon:
        xml = xml.replace('<application', '<application android:icon=' + quoteattr(icon), 1)
    if cleartext == '1':
        xml = xml.replace('<application', '<application android:usesCleartextTraffic="true"', 1)
    _, _, android = settings(Path(app))
    theme = launch_theme(android)
    if theme:
        launch = 'android:name="exact.android.ExactActivity"'
        if xml.count(launch) != 1:
            raise ValueError("expected a single Exact launch activity")
        xml = xml.replace(launch, launch + " android:theme=" + quoteattr(theme))
    Path(output).write_text(xml.replace('"EXACT_APP_NAME"', quoteattr(label)))
    return theme


def main(args):
    if len(args) == 2:
        option, path = args
        config, app, android = settings(Path(path))
        if option == "--apk-version":
            return apk_version(app, android)
        if option in ("--id", "--name"):
            key = option[2:]
            return app.get(key) or config.get(key) or ("org.exact.app" if key == "id" else "Exact")
        raise ValueError(f"unknown manifest setting {option}")
    return stage(*args) or ""


if __name__ == "__main__":
    try:
        print(main(sys.argv[1:]))
    except ValueError as error:
        sys.exit(str(error))

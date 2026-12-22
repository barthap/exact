"""Assemble the Android manifest shared by the hybrid APK and Play input."""
import json
from pathlib import Path
import re
import sys
from xml.sax.saxutils import quoteattr


def launch_theme(app):
    if not app.is_file():
        return None
    settings = json.loads(app.read_text()).get("host", {}).get("android", {})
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
    theme = launch_theme(Path(app))
    if theme:
        launch = 'android:name="exact.android.ExactActivity"'
        if xml.count(launch) != 1:
            raise ValueError("expected a single Exact launch activity")
        xml = xml.replace(launch, launch + " android:theme=" + quoteattr(theme))
    Path(output).write_text(xml.replace('"EXACT_APP_NAME"', quoteattr(label)))
    return theme


if __name__ == "__main__":
    print(stage(*sys.argv[1:]) or "")

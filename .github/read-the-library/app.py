"""Make the demo button open each file by its linked ID."""
from hashlib import sha256
import json
from pathlib import Path
import re
import shutil

from raw import AAR_PACKAGE, names, selected, write_aar


def requested_files(data):
    for locale in ("fr-FR", "en-US", "en-GB", "fr-CA"):
        for name in sorted(names(data)):
            if locale != "fr-FR" and name != "timetable":
                continue
            paths = [selected(data, name, api, locale) for api in (34, 35)]
            old, new = [json.dumps(sha256(data[p]).hexdigest()) for p in paths]
            expected = old
            if new != old:
                expected = f"if (android.os.Build.VERSION.SDK_INT >= 35) {new} else {old}"
            assert re.fullmatch("[a-z][a-z0-9_]*", name)
            yield f'        Sample("{locale}", "{name}", R.raw.{name}, {expected})'


def build_app(dest, data):
    original = Path("android/hybrid/tests/fixtures/native-calls-demo")
    shutil.copytree(original, dest)
    module = dest / "modules/counter/android"
    write_aar(module, data)

    code = module / "CounterBoxModule.kt"
    source = code.read_text()
    greeting = 'suspend fun read(context: ExactModuleContext, label: String): String = "Hello $label"'
    context = "import exact.android.ExactModuleContext"
    assert source.count(greeting) == source.count(context) == 1
    imports = f"""
import {AAR_PACKAGE}.R
import android.content.res.Configuration
import java.util.Locale
import java.security.MessageDigest"""
    samples = list(requested_files(data))
    reader = """private data class Sample(val locale: String, val name: String, val id: Int, val sha: String)

suspend fun read(context: ExactModuleContext, label: String): String {
    val activity = checkNotNull(context.androidContext)
    val samples = listOf(
""" + ",\n".join(samples) + """
    )
    for ((locale, group) in samples.groupBy { it.locale }) {
        val config = Configuration(activity.resources.configuration)
        config.setLocale(Locale.forLanguageTag(locale))
        val resources = activity.createConfigurationContext(config).resources
        for (sample in group) {
            val bytes = resources.openRawResource(sample.id).use { it.readBytes() }
            val sha = MessageDigest.getInstance("SHA-256").digest(bytes)
                .joinToString("") { "%02x".format(Locale.ROOT, it.toInt() and 255) }
            if (sha != sample.sha) return "Wrong bytes for ${sample.name} in $locale"
        }
    }
    return "$label read both Play files. All ${samples.size} checks passed."
}"""
    code.write_text(source.replace(greeting, reader).replace(context, context + imports))
    view = dest / "app.contract"
    view.write_text(view.read_text().replace('button "Activate"', 'button "Read library data"'))
    return len(samples)

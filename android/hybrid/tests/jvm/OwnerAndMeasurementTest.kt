package exact.android

import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

internal fun testWindowScheme() {
    for (initial in listOf(false, true)) {
        val scheme = WindowScheme(initial)
        scheme.commit { error("repeated initial scheme") }
        check(scheme.takeTheme(ready = true) == null)
        scheme.requested = !initial
        scheme.commit {
            check(it != initial)
            false
        }
        check(scheme.pending && scheme.takeTheme(ready = true) == null)

        // A pending flight and its command-only follow-up still display the old scene.
        val wakes = mutableListOf<Runnable>()
        val results = OwnerResults { wakes.add(it) }
        var chrome = initial
        var scene = initial
        results.post { check(chrome == scene) }
        scheme.commit { true }
        check(!scheme.pending)
        check(scheme.takeTheme(ready = false) == null)
        results.beforeDraw()
        check(scheme.takeTheme(ready = false) == null)
        val theme = scheme.takeTheme(ready = true)
        results.post {
            scene = !initial
            chrome = checkNotNull(theme)
        }
        check(chrome == initial && scene == initial)
        wakes.forEach { it.run() }
        check(chrome != initial && chrome == scene)
        check(scheme.takeTheme(ready = true) == null)

        scheme.requested = initial
        scheme.commit { false }
        scheme.requested = !initial
        check(!scheme.pending)
        scheme.commit { error("replayed a withdrawn request") }
        check(scheme.takeTheme(ready = true) == null)
        scheme.commit(paletteChanged = true) { error("palette change requested a resize") }
        check(scheme.takeTheme(ready = true) == !initial)

        scheme.requested = initial
        scheme.commit { true }
        scheme.requested = !initial
        scheme.commit { true }
        check(scheme.takeTheme(ready = true) == !initial)
        check(scheme.takeTheme(ready = true) == null)
    }
}

internal fun testOwnerGateCommands() {
    val owner = OwnerGate("commands")
    val seen = mutableListOf<Int>()
    val closed = CountDownLatch(1)
    val first = Runnable { seen.add(1) }
    try {
        check(owner.post(first))
        owner.execute { seen.add(2) }
        check(owner.post { seen.add(3) })
    } finally {
        owner.close {
            seen.add(4)
            closed.countDown()
        }
    }
    check(!owner.post(first))
    check(owner.submitSync { 5 } == null)
    check(closed.await(5, TimeUnit.SECONDS))
    requireHybridEquals(listOf(1, 2, 3, 4), seen, "owner commands before teardown")
}

// JNI looks these methods up by name. R8 sees no caller in a plain app.
internal fun testMeasurementKeepRules(source: String) {
    val rules = source.lineSequence().joinToString(" ") { it.substringBefore('#') }
    fun checkMethod(owner: Class<*>, name: String) {
        val method = owner.declaredMethods.single { it.name == name }
        val arguments = method.parameterTypes.joinToString { it.typeName }
        val signature = "public void $name($arguments);"
        val members = rules.substringAfter("class ${owner.name} {", "").substringBefore('}')
        requireHybridTrue(signature.filterNot(Char::isWhitespace) in members.filterNot(Char::isWhitespace)) {
            "R8 must keep $signature in ${owner.name}"
        }
    }
    checkMethod(TextMeasurer::class.java, "measure")
    checkMethod(PlanTextMeasurer::class.java, "measureRuns")
}

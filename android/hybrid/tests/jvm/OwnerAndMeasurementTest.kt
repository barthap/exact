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
        val colours = ExactThemeState()
        val original = colours.lightPrimary
        val first = ExactDynamicPalette.baseline().apply { this[0] = 0xff246813.toInt() }
        val second = ExactDynamicPalette.baseline().apply { this[0] = 0xff135724.toInt() }
        fun update(words: IntArray) {
            val changed = colours.stage(words) { it === words }
            scheme.commit(changed) { error("palette change requested a resize") }
        }
        update(first)
        check(scheme.takeTheme(ready = false) == null)
        check(colours.lightPrimary == original)
        val posted = colours.capture(checkNotNull(scheme.takeTheme(ready = true)))
        update(second)
        check(!colours.stage(second.copyOf()) { error("repeated palette crossed JNI") })
        check(colours.lightPrimary == original)
        check(colours.present(posted) == !initial)
        check(colours.lightPrimary == first[0])

        // A refused scheme can still publish the new palette in the current scheme.
        scheme.requested = initial
        scheme.commit { false }
        val accepted = colours.capture(checkNotNull(scheme.takeTheme(ready = true)))
        check(colours.present(accepted) == !initial && scheme.pending)
        check(colours.lightPrimary == second[0])
        check(!colours.stage(first) { false })
        check(colours.present(colours.capture(initial)) == initial)
        check(colours.lightPrimary == second[0])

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

package exact.android;

import android.graphics.Canvas;
import static exact.android.SceneKt.*;

record CanvasCutoutTest(ExactCanvasView canvas, SceneState scene, SceneNode list) {
    private static void expect(boolean ok, String message) {
        if (!ok) throw new AssertionError(message);
    }

    void nativeCutoutInNestedScroll() {
        list.setY(12.25f);
        list.setChildren(new int[]{4});
        var inner = new SceneNode(4);
        inner.setParentId(3);
        inner.setKind(KIND_SCROLL);
        inner.setFlags(FLAG_SCROLLS);
        inner.setWidth(300);
        inner.setHeight(200);
        inner.setY(20.25f);
        inner.setChildren(new int[]{5});
        scene.getNodes().put(4, inner);
        var menu = new SceneNode(5);
        menu.setParentId(4);
        menu.setKind(KIND_NATIVE_VIEW);
        menu.setX(10.25f);
        menu.setY(13.25f);
        menu.setWidth(112.5f);
        menu.setHeight(24);
        scene.getNodes().put(5, menu);

        // The projected box spans x=10.25..122.75 and y=45.75..69.75.
        var placed = new NativeBinding(5, new ExactNativeContainer(canvas.getContext()), 0);
        placed.setLeftPx(10);
        placed.setTopPx(46);
        placed.setWidthPx(113);
        placed.setHeightPx(24);
        canvas.setNativeViewAncestorCheck$main(id -> id == 1 || id == 3 || id == 4);
        var clips = new BackdropClipOutScratch();
        canvas.setNativeViewPunchClipOut$main((target, id, density, w, h, rect) -> {
            expect(id == 5, "unexpected native cutout");
            if (rect != null) placed.localPunchBounds(rect, w, h);
            var plan = NativeViewBackdropKt.resolveNativeBackdropPlan(
                    scene, id, 0, null, 0, null, ignored -> true, canvas::gestureTransform$main);
            return clips.clipOutAll(target, plan.getCanvasPunchExclusions(), density, w, h);
        });
        checkMenuClear(true);
        // These offsets round to zero for drawing but change the native projection.
        list.setScrollY(0.125f);
        checkMenuClear(false);
        list.setScrollY(0);
        inner.setScrollX(0.125f);
        checkMenuClear(false);
        inner.setScrollX(0);
        list.setOpacity(0.5f);
        checkMenuClear(false);
        list.setOpacity(1);
        inner.setOpacity(0.5f);
        checkMenuClear(false);
        inner.setOpacity(1);
        placed.setScale(1.25f);
        checkMenuClear(false);
        placed.setScale(1);
        placed.setClipRect(new android.graphics.Rect(0, 0, 100, 24));
        checkMenuClear(false);
        placed.setClipRect(null);
        checkMenuClear(true);

        // The backdrop still groups a nearly opaque gesture that the canvas draws in place.
        canvas.gestureTransform$main(1).setOpacity(0.9985f);
        var cover = new SceneNode(6);
        cover.setParentId(4);
        cover.setX(74.25f);
        cover.setY(11.25f);
        cover.setWidth(60);
        cover.setHeight(32);
        cover.setBgColor(0xff202020);
        scene.getNodes().put(6, cover);
        inner.setChildren(new int[]{5, 6});
        var ops = checkMenuClear(true).ops;
        int clear = ops.indexOf(ops.stream().filter(op -> op.isClear).findFirst().orElseThrow());
        var clip = ops.get(clear - 1);
        expect(clip.op.equals("clipOutRect") && clip.l == 64 && clip.r == 124 &&
                ops.get(clear + 1).op.equals("restore"), "expected the right side clipped during CLEAR " + ops);
    }

    private Canvas checkMenuClear(boolean aligned) {
        var target = new Canvas();
        canvas.draw(target);
        var cuts = target.ops.stream().filter(op -> op.isClear).toList();
        expect(cuts.size() == 1, "expected one cutout " + target.ops);
        var cut = cuts.get(0);
        if (aligned) {
            expect(cut.l == -0.25f && cut.t == 0.25f && cut.r == 112.75f && cut.b == 24.25f,
                    "clear must end on the placed edges " + cut);
        } else {
            expect(cut.l == 0 && cut.t == 0 && cut.r == 112.5f && cut.b == 24,
                    "keep the local cutout " + cut);
        }
        return target;
    }
}

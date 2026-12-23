//! The browser propagates the body's background to the canvas, past a short page
//! and behind the status bar. Only the first root can supply that color (LLP 1115 D2).
use crate::census::Census;
use crate::expr::{finite, Scope};
use crate::projection::styles::{self, Printer};
use crate::{bindings, mode, plan::Plan};
use exact_kernel_style::style::{ColorValue, Dimension, RowValue};
use exact_kernel_style::{
    PropId,
    StyleId::{self, *},
    StyleProps,
};
use exact_plan::{bytecode::is_literal, BindingKind, BindingsId, BindingsRow, NodesId, Value};
use exact_plan_kernel_helpers::bridge;

/// A painted root must cover the width of the page without exposing the canvas.
fn covers(id: StyleId, style: &StyleProps) -> bool {
    let value = style.get(id);
    match id {
        Width | MaxWidth => value == RowValue::Dimension(Dimension::Percent(100.)),
        MarginTop | MarginRight | MarginBottom | MarginLeft | Top | Right | Bottom | Left => {
            value == RowValue::Dimension(Dimension::Points(0.))
        }
        PositionType => value != RowValue::Enum("absolute"),
        Display => value != RowValue::Enum("none"),
        InsetBlockStart
        | InsetBlockEnd
        | InsetInlineStart
        | InsetInlineEnd
        | Translate
        | TranslatePercent
        | Scale
        | Rotate
        | Animation
        | AspectRatio
        | BorderRadiusTopLeft
        | BorderRadiusTopRight
        | BorderRadiusBottomRight
        | BorderRadiusBottomLeft
        | Opacity
        | Visibility
        | Filter
        | ClipPath
        | MaskImage
        | BackgroundClip
        | PressScale
        | PressOpacity
        | PressOpacityTo
        | PressBackgroundColor => false,
        _ => true,
    }
}

#[derive(Default)]
pub(crate) struct Ground {
    pub(crate) css: String,
    pub(crate) script: String,
}

/// Exclude controls, images and inline elements that the browser sizes by content.
fn wide(tag: &str) -> bool {
    matches!(
        tag,
        "div"
            | "main"
            | "section"
            | "article"
            | "aside"
            | "nav"
            | "header"
            | "footer"
            | "form"
            | "ul"
            | "ol"
            | "li"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
    )
}

/// The styles that an element has only while it is hovered or focused.
fn looks<'a>(plan: &'a Plan, site: NodesId) -> impl Iterator<Item = BindingsRow> + 'a {
    let own = plan.looks.iter().filter(move |look| look.node == site);
    own.flat_map(|look| look.bindings.iter())
        .map(|id| plan.binding(id))
}

/// A clear arm can clear the canvas too, unless a transition passes through partial opacity.
fn whole(style: &StyleProps, allow_clear: bool) -> Option<ColorValue> {
    let RowValue::ColorValue(color) = style.get(BackgroundColor) else {
        return None;
    };
    let [light, dark] = [false, true].map(|dark| color.resolve(dark).a());
    (light == dark && (light == 255 || light == 0 && allow_clear)).then_some(color)
}

/// Whether each value that a style can have passes, in each of the modes.
fn always(
    plan: &Plan,
    row: &BindingsRow,
    tuples: &mode::Tuples,
    mut passes: impl FnMut(Option<&StyleProps>) -> bool,
) -> bool {
    let mut scope = Scope::default();
    scope.string_choices = true;
    scope.optional_style = true;
    scope.root_background = row.id == BackgroundColor as u16;
    let mut leaf = |value: &Value| {
        let value = match value {
            Value::Option(None) => return passes(None).then(String::new).ok_or("unset".into()),
            Value::Option(Some(payload)) => payload.as_ref(),
            value => value,
        };
        for &tuple in tuples {
            let (style, _) = mode::read(plan, row, value, tuple)?;
            passes(Some(&style)).then_some(()).ok_or("another value")?;
        }
        Ok(String::new())
    };
    finite(plan, row.expr, &scope, &mut leaf).is_ok()
}

/// A class can contain the same literal color in the markup or the same token in the live rows.
fn shares_color(plan: &Plan, site: NodesId, tuples: &mode::Tuples, style: &StyleProps) -> bool {
    plan.view_nodes()
        .filter(|(other, _)| *other != site.0 as usize)
        .filter_map(|(_, row)| mode::style(plan, &row, BackgroundColor))
        .filter(|b| is_literal(plan, plan.code(b.expr)))
        .any(|b| {
            !always(plan, &b, tuples, |other| {
                other.is_none_or(|s| s.get(BackgroundColor) != style.get(BackgroundColor))
            })
        })
}

/// An in-place edit must preserve the root background's opacity in every mode.
pub(crate) fn takes(plan: &Plan, binding: usize, value: &Value) -> Vec<bool> {
    let id = BindingsId(binding as u32);
    let row = plan.binding(id);
    if row.id != BackgroundColor as u16
        || !plan.nodes.iter().any(|node| {
            node.parent.is_none() && node.arm.is_none() && node.bindings.iter().any(|own| own == id)
        })
    {
        return Vec::new();
    }
    let takes = |tuple| {
        mode::read(plan, &row, value, tuple).is_ok_and(|(style, _)| whole(&style, false).is_some())
    };
    (0..bridge::tuples(plan)).map(takes).collect()
}

pub(crate) fn of(
    plan: &Plan,
    site: NodesId,
    style: &StyleProps,
    live: bool,
    census: &mut Census,
    tag: &str,
    shared: bool,
) -> Result<Ground, String> {
    let node = plan.node(site);
    if census.embed.is_some()
        || census.fragment.is_some()
        || census.sdui_document
        || census.pointer.marks(site.0)
        || node.arm.is_some()
        || crate::plan::first_prop(plan, &node, PropId::Popover).is_some()
        || !wide(tag)
    {
        return Ok(Ground::default());
    }
    let declared = |id| mode::style(plan, &node, id);
    let allow_clear = declared(Transition).is_none();
    let (Some(background), Some(initial)) = (declared(BackgroundColor), whole(style, allow_clear))
    else {
        return Ok(Ground::default());
    };
    let fixed = |b: &BindingsRow| {
        is_literal(plan, plan.code(b.expr))
            || bindings::fixed_value(plan, b.expr).is_some()
            || bindings::constant_value(plan, b.expr).is_some()
    };
    let tuples = mode::control_tuples(plan, site);
    let modes = tuples.len() > 1;
    let moves = |b: &BindingsRow| modes || live && !fixed(b);
    let always_covers = |b: &BindingsRow, id| {
        always(plan, b, &tuples, |other| {
            other.is_none_or(|s| covers(id, s))
        })
    };
    // The body would show through a translucent root, and where a smaller one ends.
    let fills = crate::plan::bindings(plan, &node).all(|b| {
        let id = StyleId::from_bit(b.id.into()).filter(|_| b.kind == BindingKind::Style);
        id.is_none_or(|id| {
            id == BackgroundColor || covers(id, style) && (!moves(&b) || always_covers(&b, id))
        })
    }) && looks(plan, site).all(|b| {
        StyleId::from_bit(b.id.into())
            .is_some_and(|id| id != BackgroundColor && always_covers(&b, id))
    });
    if !fills {
        return Ok(Ground::default());
    }
    let mut changing = false;
    if moves(&background)
        && !always(plan, &background, &tuples, |other| {
            let Some(other) = other else {
                changing = true;
                return allow_clear;
            };
            whole(other, allow_clear).is_some_and(|color| {
                changing |= color != initial;
                true
            })
        })
    {
        return Ok(Ground::default());
    }
    if !changing && initial.resolve(false).a() == 0 {
        return Ok(Ground::default());
    }
    let pinned = modes && mode::has_pin(plan, site);
    // A split template can move a literal declaration into another document's class.
    let state = live && !fixed(&background);
    let split = census.tx_split || census.split_regions;
    let scheme = declared(ColorScheme);
    let follows_scheme = scheme.as_ref().is_some_and(|b| live && !fixed(b));
    let follows_pin = pinned && changing;
    if shared
        && !state
        && (split && (follows_pin || follows_scheme)
            || follows_pin && shares_color(plan, site, &tuples, style))
    {
        return Ok(Ground::default());
    }
    // Window variables already live on the body. Share the root's declaration
    // even when a single button changes the mode without a live template.
    let window = crate::plan::style_literal(plan, background.expr)
        .filter(|_| changing && !state && !pinned && !census.development);
    let mut follow = String::new();
    let paint = if let Some(value) = window {
        let (css, _) = mode::leaf(plan, &background, &value, &tuples, census)?;
        css.text
    } else if changing || census.development {
        // Set only private variables inline so a later app stylesheet still wins.
        follow.push_str("let c=e.style.backgroundColor;");
        if pinned {
            // Resolve the pin's variable in its own scope, keeping light-dark() live in CSS.
            follow.push_str(
                "if(c.startsWith('var(--exact-mode-'))c=getComputedStyle(e).getPropertyValue(c.slice(4,-1));",
            );
        }
        follow.push_str("r.style.setProperty('--exact-ground',c||'transparent');");
        if census.development {
            "background-color:var(--exact-ground)".into()
        } else {
            let color = styles::value(style, BackgroundColor, Printer::Color, plan)?;
            format!("background-color:var(--exact-ground,{color})")
        }
    } else {
        styles::declaration(style, BackgroundColor, plan)?
    };
    let scheme = match scheme {
        None => String::new(),
        Some(_) if census.development || follows_scheme => {
            follow
                .push_str("r.style.setProperty('--exact-scheme',e.style.colorScheme||'inherit');");
            if census.development {
                "color-scheme:var(--exact-scheme);".into()
            } else {
                let initial = styles::value(style, ColorScheme, Printer::Keyword, plan)?;
                format!("color-scheme:var(--exact-scheme,{initial});")
            }
        }
        Some(_) => styles::declaration(style, ColorScheme, plan)?,
    };
    let css = format!("body{{{scheme}{}}}", paint.trim_end_matches(';'));
    let mut script = String::new();
    if !follow.is_empty() {
        let attrs = if pinned {
            "'style','data-exact-mode'"
        } else {
            "'style'"
        };
        script = format!("<script>{{const r=document.body,e=r.querySelector(':scope>:not(script)'),f=()=>{{{follow}}};f();new MutationObserver(f).observe(e,{{attributeFilter:[{attrs}]}});document.currentScript.remove();}}</script>");
    }
    Ok(Ground { css, script })
}

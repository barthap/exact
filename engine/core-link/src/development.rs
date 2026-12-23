use crate::dynamic;
use exact_core_plan::{
    tabs, Links, SourceLinks, StyleColumn, DYNAMIC_SOURCES, FULL_THEME, IMAGES, IMAGE_ERRORS, TABS,
};
use exact_plan::Plan;

pub(super) const DATA: SourceLinks = DYNAMIC_SOURCES
    .with_viewport()
    .with_geometry()
    .with_host_facts()
    .with_page();

pub(super) fn layout_readers(
    selectors: &mut String,
    plan: &Plan,
    admission: &exact_core_plan::Admission,
) {
    if plan.reads_split() {
        selectors.push_str(".with_split_reads()");
    } else if admission.used.contains_key("resource.exactViewport") {
        selectors.push_str(".with_viewport()");
    }
    if admission.used.contains_key("resource.exactGeometry")
        || admission.used.contains_key("resource.exactNativeChain")
    {
        selectors.push_str(".with_geometry()");
    }
}

pub(super) const fn dynamic_theme(
    mut theme: exact_core_plan::ThemeLink,
) -> exact_core_plan::ThemeLink {
    theme.batch = Some(crate::style::theme_batch::run);
    theme
}

/// The desktop window presents split routes and can load a different plan on each launch.
pub const fn desktop(images: bool) -> Links {
    Links {
        data: Some(&const { DATA.with_split_reads() }),
        ..if images {
            crate::dynamic_images(StyleColumn::Neutral)
        } else {
            dynamic(StyleColumn::Neutral)
        }
    }
}

/// Select the synchronous readers for a dynamic host that presents split routes.
pub fn split_readers(mut links: Links, plan: &Plan, accounts: bool) -> Links {
    links.data = Some(match (plan.reads_split(), accounts) {
        (true, true) => &const { DATA.with_accounts().with_split_reads() },
        (true, false) => &const { DATA.with_split_reads() },
        (false, true) => &const { DATA.with_accounts() },
        (false, false) => &DATA,
    });
    links
}

/// Use the same links for preview admission and session startup (LLP 1258.003).
pub fn development(plan: &Plan, column: StyleColumn, accounts: bool) -> Links {
    let base = split_readers(dynamic(column), plan, accounts);
    Links {
        theme: Some(dynamic_theme(FULL_THEME)),
        property_mask: (base.property_mask & !TABS) | tabs(plan) | IMAGES | IMAGE_ERRORS,
        ..base
    }
}

#[cfg(test)]
#[path = "development_tests.rs"]
mod tests;

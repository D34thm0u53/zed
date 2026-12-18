//! Documentation asides: the panel of extra information shown next to a
//! hovered or selected entry in a context menu or picker.
//!
//! Placement and layout live here so every menu-like component positions
//! asides the same way. Callers measure their menu, the entry that owns the
//! aside and (for submenus) the parent menu, then hand everything to
//! [`render_with_documentation_aside`].

use std::rc::Rc;

use gpui::{AnyElement, App, Bounds, Pixels, Rems, Window, canvas, point, px, rems};

use crate::{prelude::*, utils::WithRemSize};

/// Which side of its menu an aside prefers to appear on.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum DocumentationSide {
    Left,
    Right,
}

impl DocumentationSide {
    pub fn opposite(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

/// Extra information rendered beside a menu entry while it is hovered or
/// selected.
#[derive(Clone)]
pub struct DocumentationAside {
    /// The preferred side. The aside moves elsewhere when that side lacks room.
    pub side: DocumentationSide,
    pub render: Rc<dyn Fn(&mut App) -> AnyElement>,
}

impl DocumentationAside {
    pub fn new(side: DocumentationSide, render: Rc<dyn Fn(&mut App) -> AnyElement>) -> Self {
        Self { side, render }
    }
}

// All sizes are in rems and resolved against the UI font size, so asides
// scale with the user's configuration.

/// An aside only goes beside the menu when the distance from the menu to the
/// window edge on that side is at least this much.
const MIN_BESIDE_ROOM: Rems = rems(20.);
/// Narrowest an aside beside the menu gets, so short text keeps a stable box.
const MIN_ASIDE_WIDTH: Rems = rems(18.);
/// Widest an aside beside the menu gets.
const MAX_ASIDE_WIDTH: Rems = rems(24.);
/// Space between the menu and the aside.
const ASIDE_GAP: Rems = rems(0.25);
/// Space kept between the aside and the visible window edge.
const WINDOW_EDGE_MARGIN: Rems = rems(0.5);
/// Padding inside the aside's box.
const ASIDE_PADDING: Rems = rems(0.5);

/// Narrowest the editor's completion documentation aside gets.
pub const COMPLETION_ASIDE_MIN_WIDTH: Rems = rems(16.25);
/// Widest the editor's completion documentation aside gets.
pub const COMPLETION_ASIDE_MAX_WIDTH: Rems = rems(31.25);
/// Total horizontal padding of the editor's completion documentation aside.
pub const COMPLETION_ASIDE_X_PADDING: Rems = rems(1.);

/// Everything placement needs to know, in window coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DocumentationAsideGeometry {
    /// The menu (or picker) the aside belongs to.
    pub menu: Bounds<Pixels>,
    /// The entry the aside describes.
    pub item: Bounds<Pixels>,
    /// The visible window content, from [`documentation_aside_window_bounds`].
    pub window: Bounds<Pixels>,
    /// For submenus, the menu that opened them. Asides never cover it.
    pub parent_menu: Option<Bounds<Pixels>>,
}

impl DocumentationAsideGeometry {
    pub fn new(
        menu: Bounds<Pixels>,
        item: Bounds<Pixels>,
        parent_menu: Option<Bounds<Pixels>>,
        window: &Window,
    ) -> Self {
        Self {
            menu,
            item,
            window: documentation_aside_window_bounds(window),
            parent_menu,
        }
    }
}

/// Where a documentation aside is rendered relative to its menu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DocumentationAsidePlacement {
    /// Beside the menu, wrapping to at most `max_width`.
    Beside {
        side: DocumentationSide,
        max_width: Pixels,
    },
    /// Above the menu, at most `max_height` tall.
    Above { max_height: Pixels },
    /// Below the menu, at most `max_height` tall.
    Below { max_height: Pixels },
}

/// The visible window content.
///
/// With client-side decorations the viewport includes a transparent shadow
/// around the window, which asides must not extend into.
pub fn documentation_aside_window_bounds(window: &Window) -> Bounds<Pixels> {
    let inset = window.client_inset().unwrap_or(px(0.));
    let viewport = window.viewport_size();
    Bounds::from_corners(
        point(inset, inset),
        point(viewport.width - inset, viewport.height - inset),
    )
}

/// Chooses where to place an aside.
///
/// Top-level menus try the `preferred` side, then the opposite side.
/// Submenus only try the side facing away from their parent menu, so the
/// aside never covers it. When no side has room, the aside goes above or
/// below the menu, whichever has more room (above on a tie), and is clipped
/// to fit.
pub fn documentation_aside_placement(
    preferred: DocumentationSide,
    geometry: &DocumentationAsideGeometry,
    rem_size: Pixels,
) -> DocumentationAsidePlacement {
    let DocumentationAsideGeometry {
        menu,
        window,
        parent_menu,
        ..
    } = geometry;
    let gap = ASIDE_GAP.to_pixels(rem_size);
    let margin = WINDOW_EDGE_MARGIN.to_pixels(rem_size);

    let room_beside = |side| match side {
        DocumentationSide::Left => menu.left() - window.left(),
        DocumentationSide::Right => window.right() - menu.right(),
    };
    let sides = match parent_menu {
        Some(parent_menu) => {
            let away_from_parent = if parent_menu.center().x <= menu.center().x {
                DocumentationSide::Right
            } else {
                DocumentationSide::Left
            };
            [Some(away_from_parent), None]
        }
        None => [Some(preferred), Some(preferred.opposite())],
    };
    let min_beside_room = MIN_BESIDE_ROOM.to_pixels(rem_size);
    if let Some(side) = sides
        .into_iter()
        .flatten()
        .find(|side| room_beside(*side) >= min_beside_room)
    {
        return DocumentationAsidePlacement::Beside {
            side,
            max_width: (room_beside(side) - gap - margin).min(MAX_ASIDE_WIDTH.to_pixels(rem_size)),
        };
    }

    let room_above = menu.top() - window.top();
    let room_below = window.bottom() - menu.bottom();
    let max_height = |room: Pixels| (room - gap - margin).max(px(0.));
    // Placement is decided before the aside is measured, so take the side
    // that clips the least rather than one that merely fits a couple of lines.
    if room_above >= room_below {
        DocumentationAsidePlacement::Above {
            max_height: max_height(room_above),
        }
    } else {
        DocumentationAsidePlacement::Below {
            max_height: max_height(room_below),
        }
    }
}

/// A zero-cost element that reports its parent's bounds (in window
/// coordinates) every frame. Add it as a child of the element to measure.
pub fn bounds_tracker(on_bounds: impl FnOnce(Bounds<Pixels>) + 'static) -> impl IntoElement {
    canvas(
        move |bounds, _window, _cx| on_bounds(bounds),
        |_bounds, _state, _window, _cx| {},
    )
    .size_full()
    .absolute()
    .top_0()
    .left_0()
}

/// Renders `menu` with `aside` attached to it.
///
/// The aside is absolutely positioned against the menu, so it never changes
/// the menu's own layout or anchoring. `geometry` is measured on the previous
/// frame; until it is known, only the menu is rendered, which avoids a flash
/// of a misplaced aside. `style` lets callers add their own text styling to
/// the aside's box.
///
/// Beside the menu, the aside starts level with its item and slides up to
/// stay above the menu's bottom. Once it reaches the window's top it extends
/// downward instead, up to the window's bottom, and is clipped there.
pub fn render_with_documentation_aside(
    menu: impl IntoElement,
    aside: Option<&DocumentationAside>,
    geometry: Option<DocumentationAsideGeometry>,
    ui_font_size: Pixels,
    style: impl FnOnce(WithRemSize) -> WithRemSize,
    cx: &mut App,
) -> Div {
    let container = div().relative().child(menu);
    let (Some(aside), Some(geometry)) = (aside, geometry) else {
        return container;
    };

    let placement = documentation_aside_placement(aside.side, &geometry, ui_font_size);
    let gap = ASIDE_GAP.to_pixels(ui_font_size);
    let margin = WINDOW_EDGE_MARGIN.to_pixels(ui_font_size);
    let DocumentationAsideGeometry {
        menu: menu_bounds,
        item,
        window,
        parent_menu,
    } = geometry;

    let aside_box = style(WithRemSize::new(ui_font_size))
        .occlude()
        .elevation_2(cx)
        .p(ASIDE_PADDING)
        .overflow_hidden()
        .child((aside.render)(cx));
    let positioned = div().debug_selector(|| "documentation-aside".into());

    let aside = match placement {
        DocumentationAsidePlacement::Beside { side, max_width } => {
            // A column spanning from the window's top margin to the menu's
            // bottom. The leading spacer holds the aside level with its item
            // and shrinks to let it slide up; once it is gone, any remaining
            // height overflows downward (clipped at the window's bottom).
            let column_top = (window.top() + margin).min(item.top());
            let column_bottom = menu_bounds.bottom().max(column_top);
            let max_height = (window.bottom() - margin - column_top).max(px(0.));
            v_flex()
                .absolute()
                .top(column_top - menu_bounds.top())
                .h(column_bottom - column_top)
                .w(max_width + gap)
                .map(|this| match side {
                    DocumentationSide::Left => this.right_full().pr(gap).items_end(),
                    DocumentationSide::Right => this.left_full().pl(gap).items_start(),
                })
                .child(
                    div()
                        .flex_shrink(1.)
                        .min_h_0()
                        .h((item.top() - column_top).max(px(0.))),
                )
                .child(
                    positioned
                        .flex_none()
                        .min_w(MIN_ASIDE_WIDTH.to_pixels(ui_font_size))
                        .max_w_full()
                        .child(aside_box.max_h(max_height)),
                )
                .child(div().flex_grow(1.).flex_shrink_0().flex_basis(px(0.)))
                .into_any_element()
        }
        DocumentationAsidePlacement::Above { max_height }
        | DocumentationAsidePlacement::Below { max_height } => {
            // Submenus overlap their parent slightly, and the parent may
            // extend above or below the submenu, so keep the aside clear of
            // the parent horizontally.
            let (left_inset, right_inset) = match parent_menu {
                Some(parent) if parent.center().x <= menu_bounds.center().x => (
                    (parent.right() + gap - menu_bounds.left()).max(px(0.)),
                    px(0.),
                ),
                Some(parent) => (
                    px(0.),
                    (menu_bounds.right() - parent.left() + gap).max(px(0.)),
                ),
                None => (px(0.), px(0.)),
            };
            positioned
                .absolute()
                .left(left_inset)
                .w((menu_bounds.size.width - left_inset - right_inset).max(px(0.)))
                .map(|this| match placement {
                    DocumentationAsidePlacement::Above { .. } => this.bottom_full().mb(gap),
                    _ => this.top_full().mt(gap),
                })
                .child(aside_box.max_h(max_height))
                .into_any_element()
        }
    };

    container.child(aside)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    const REM: Pixels = px(16.);

    fn bounds(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
    }

    fn geometry(menu: Bounds<Pixels>, window: Bounds<Pixels>) -> DocumentationAsideGeometry {
        DocumentationAsideGeometry {
            menu,
            item: Bounds::new(menu.origin, size(menu.size.width, px(24.))),
            window,
            parent_menu: None,
        }
    }

    fn place(
        preferred: DocumentationSide,
        geometry: DocumentationAsideGeometry,
    ) -> DocumentationAsidePlacement {
        documentation_aside_placement(preferred, &geometry, REM)
    }

    fn beside(side: DocumentationSide, max_width: f32) -> DocumentationAsidePlacement {
        DocumentationAsidePlacement::Beside {
            side,
            max_width: px(max_width),
        }
    }

    // 4px gap + 8px window margin at a 16px rem.
    const GAP_AND_MARGIN: f32 = 12.;

    #[test]
    fn keeps_preferred_side_and_caps_width_when_there_is_room() {
        let placement = place(
            DocumentationSide::Left,
            geometry(bounds(800., 100., 300., 200.), bounds(0., 0., 1600., 900.)),
        );
        assert_eq!(placement, beside(DocumentationSide::Left, 24. * 16.));
    }

    #[test]
    fn exactly_twenty_rems_of_room_is_enough_and_fits_the_minimum_width() {
        let placement = place(
            DocumentationSide::Left,
            geometry(bounds(320., 100., 300., 200.), bounds(0., 0., 1000., 900.)),
        );
        assert_eq!(
            placement,
            beside(DocumentationSide::Left, 320. - GAP_AND_MARGIN)
        );
        assert!(px(320. - GAP_AND_MARGIN) >= MIN_ASIDE_WIDTH.to_pixels(REM));
    }

    #[test]
    fn flips_side_when_preferred_side_has_less_than_twenty_rems() {
        let placement = place(
            DocumentationSide::Left,
            geometry(bounds(319., 100., 300., 200.), bounds(0., 0., 1200., 900.)),
        );
        assert_eq!(placement, beside(DocumentationSide::Right, 24. * 16.));
    }

    #[test]
    fn measures_room_from_the_visible_window_edges() {
        // With a 10px decoration shadow, the menu at x=325 only has 315px of
        // visible room on the left, so the aside goes right.
        let placement = place(
            DocumentationSide::Left,
            geometry(bounds(325., 100., 300., 200.), bounds(10., 10., 980., 880.)),
        );
        assert_eq!(
            placement,
            beside(DocumentationSide::Right, 990. - 625. - GAP_AND_MARGIN)
        );
    }

    #[test]
    fn goes_above_when_neither_side_has_room() {
        let placement = place(
            DocumentationSide::Right,
            geometry(bounds(300., 400., 300., 200.), bounds(0., 0., 900., 900.)),
        );
        assert_eq!(
            placement,
            DocumentationAsidePlacement::Above {
                max_height: px(400. - GAP_AND_MARGIN)
            }
        );
    }

    #[test]
    fn goes_below_when_there_is_no_room_above() {
        let placement = place(
            DocumentationSide::Right,
            geometry(bounds(300., 30., 300., 200.), bounds(0., 0., 900., 900.)),
        );
        assert_eq!(
            placement,
            DocumentationAsidePlacement::Below {
                max_height: px(900. - 230. - GAP_AND_MARGIN)
            }
        );
    }

    #[test]
    fn goes_below_a_menu_near_the_top_even_when_a_few_lines_fit_above() {
        // A narrow window with the menu near its top: 120px above is enough
        // for a couple of lines, but the 500px below clips far less.
        let placement = place(
            DocumentationSide::Right,
            geometry(bounds(190., 120., 220., 180.), bounds(0., 0., 430., 800.)),
        );
        assert_eq!(
            placement,
            DocumentationAsidePlacement::Below {
                max_height: px(800. - 300. - GAP_AND_MARGIN)
            }
        );
    }

    #[test]
    fn prefers_above_when_both_sides_have_equal_room() {
        let placement = place(
            DocumentationSide::Right,
            geometry(bounds(300., 350., 300., 200.), bounds(0., 0., 900., 900.)),
        );
        assert_eq!(
            placement,
            DocumentationAsidePlacement::Above {
                max_height: px(350. - GAP_AND_MARGIN)
            }
        );
    }

    #[test]
    fn uses_the_larger_vertical_room_in_a_tiny_window() {
        // A menu filling most of a tiny window: 30px above, 20px below.
        let placement = place(
            DocumentationSide::Right,
            geometry(bounds(10., 30., 580., 150.), bounds(0., 0., 600., 200.)),
        );
        assert_eq!(
            placement,
            DocumentationAsidePlacement::Above {
                max_height: px(30. - GAP_AND_MARGIN)
            }
        );

        let placement = place(
            DocumentationSide::Right,
            geometry(bounds(10., 20., 580., 150.), bounds(0., 0., 600., 200.)),
        );
        assert_eq!(
            placement,
            DocumentationAsidePlacement::Below {
                max_height: px(30. - GAP_AND_MARGIN)
            }
        );
    }

    #[test]
    fn submenus_place_the_aside_away_from_their_parent() {
        let window = bounds(0., 0., 1600., 900.);
        let parent = bounds(400., 100., 300., 300.);
        let submenu = bounds(698., 150., 250., 200.);
        let placement = documentation_aside_placement(
            DocumentationSide::Left,
            &DocumentationAsideGeometry {
                parent_menu: Some(parent),
                ..geometry(submenu, window)
            },
            REM,
        );
        assert_eq!(placement, beside(DocumentationSide::Right, 24. * 16.));

        // A submenu that snapped to its parent's left uses its left side.
        let submenu = bounds(500., 150., 250., 200.);
        let parent = bounds(748., 100., 300., 300.);
        let placement = documentation_aside_placement(
            DocumentationSide::Right,
            &DocumentationAsideGeometry {
                parent_menu: Some(parent),
                ..geometry(submenu, window)
            },
            REM,
        );
        assert_eq!(placement, beside(DocumentationSide::Left, 24. * 16.));
    }

    #[test]
    fn submenus_never_flip_toward_their_parent() {
        // Plenty of room on the left (where the parent is), none on the right.
        let window = bounds(0., 0., 1200., 900.);
        let parent = bounds(600., 400., 300., 300.);
        let submenu = bounds(898., 450., 250., 200.);
        let placement = documentation_aside_placement(
            DocumentationSide::Left,
            &DocumentationAsideGeometry {
                parent_menu: Some(parent),
                ..geometry(submenu, window)
            },
            REM,
        );
        assert_eq!(
            placement,
            DocumentationAsidePlacement::Above {
                max_height: px(450. - GAP_AND_MARGIN)
            }
        );
    }

    #[test]
    fn sizes_scale_with_the_ui_font_size() {
        let rem = px(20.);
        // 20rem of room at a 20px rem is 400px; 399px is not enough.
        let window = bounds(0., 0., 2000., 900.);
        let placement = documentation_aside_placement(
            DocumentationSide::Left,
            &geometry(bounds(399., 100., 300., 200.), window),
            rem,
        );
        assert_eq!(placement, beside(DocumentationSide::Right, 24. * 20.));

        let placement = documentation_aside_placement(
            DocumentationSide::Left,
            &geometry(bounds(400., 100., 300., 200.), window),
            rem,
        );
        // 5px gap + 10px margin at a 20px rem.
        assert_eq!(placement, beside(DocumentationSide::Left, 400. - 15.));
    }
}

//! Keep headings and keyboard navigation tied to Iced's measured bounds.
//! This also works with wrapped content or multiple separated quota tables.
use super::*;
use iced::advanced::{
    Layout, Widget, layout,
    widget::{Id, Operation, Tree, operation},
};

pub(super) const HEADER: f32 = 26.;
pub(super) struct Table(pub [El<'static>; 2]);
impl Table {
    fn rows_cursor(l: Layout<'_>, cursor: mouse::Cursor, v: &Rectangle) -> mouse::Cursor {
        let b = l.bounds();
        let header = Rectangle {
            y: b.y + Self::offset(b, v),
            height: HEADER,
            ..b
        };
        if cursor.is_over(header) {
            mouse::Cursor::Unavailable
        } else {
            cursor
        }
    }
    fn offset(bounds: Rectangle, viewport: &Rectangle) -> f32 {
        (viewport.y - bounds.y).clamp(0., (bounds.height - HEADER).max(0.))
    }
}
impl Widget<Msg, Theme, Renderer> for Table {
    fn size(&self) -> Size<Length> {
        self.0[0].as_widget().size()
    }
    fn children(&self) -> Vec<Tree> {
        self.0.iter().map(Tree::new).collect()
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.0)
    }
    fn layout(&self, tree: &mut Tree, r: &Renderer, limits: &layout::Limits) -> layout::Node {
        let rows = self.0[0]
            .as_widget()
            .layout(&mut tree.children[0], r, limits);
        let head = self.0[1]
            .as_widget()
            .layout(&mut tree.children[1], r, limits);
        layout::Node::with_children(rows.size(), vec![rows, head])
    }
    fn operate(&self, tree: &mut Tree, l: Layout<'_>, r: &Renderer, op: &mut dyn Operation) {
        self.0[0]
            .as_widget()
            .operate(&mut tree.children[0], l.children().next().unwrap(), r, op)
    }
    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        l: Layout<'_>,
        r: &Renderer,
        translation: Vector,
    ) -> Option<iced::advanced::overlay::Element<'a, Msg, Theme, Renderer>> {
        self.0[0].as_widget_mut().overlay(
            &mut tree.children[0],
            l.children().next().unwrap(),
            r,
            translation,
        )
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        v: &Rectangle,
        r: &Renderer,
    ) -> mouse::Interaction {
        self.0[0].as_widget().mouse_interaction(
            &tree.children[0],
            l.children().next().unwrap(),
            Self::rows_cursor(l, cursor, v),
            v,
            r,
        )
    }
    fn draw(
        &self,
        tree: &Tree,
        r: &mut Renderer,
        t: &Theme,
        s: &iced::advanced::renderer::Style,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        v: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        let offset = Vector::new(0., Self::offset(l.bounds(), v));
        // Preserve the original scroll viewport for tiny-skia's scale correction.
        let mut children = l.children();
        self.0[0].as_widget().draw(
            &tree.children[0],
            r,
            t,
            s,
            children.next().unwrap(),
            Self::rows_cursor(l, cursor, v),
            v,
        );
        let heading = children.next().unwrap();
        // Isolate the heading so batched glyphs from the rows stay underneath.
        r.with_layer(heading.bounds() + offset, |r| {
            r.with_translation(offset, |r| {
                self.0[1].as_widget().draw(
                    &tree.children[1],
                    r,
                    t,
                    s,
                    heading,
                    mouse::Cursor::Unavailable,
                    &(*v - offset),
                )
            })
        });
    }
    fn on_event(
        &mut self,
        tree: &mut Tree,
        event: Event,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        r: &Renderer,
        clipboard: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, Msg>,
        v: &Rectangle,
    ) -> event::Status {
        self.0[0].as_widget_mut().on_event(
            &mut tree.children[0],
            event,
            l.children().next().unwrap(),
            Self::rows_cursor(l, cursor, v),
            r,
            clipboard,
            shell,
            v,
        )
    }
}

// Only traverse on a keyboard action. The focused cell may be a sub-row.
#[derive(Default)]
struct Reveal {
    viewport: Rectangle,
    y: f32,
    target: Option<f32>,
}
impl Operation<Msg> for Reveal {
    fn scrollable(
        &mut self,
        _: &mut dyn operation::Scrollable,
        id: Option<&Id>,
        bounds: Rectangle,
        _: Rectangle,
        translation: Vector,
    ) {
        if id == Some(&Id::new("dashboard")) {
            self.viewport = bounds;
            self.y = translation.y;
        }
    }
    fn container(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        children: &mut dyn FnMut(&mut dyn Operation<Msg>),
    ) {
        if id == Some(&Id::new("quota-focus")) {
            let top = bounds.y - self.viewport.y;
            let upper = (top - HEADER - 3.).max(0.);
            let lower = (top + bounds.height - self.viewport.height + 3.).clamp(0., upper);
            self.target = Some(self.y.clamp(lower, upper));
        } else {
            children(self)
        }
    }
    fn finish(&self) -> operation::Outcome<Msg> {
        if diagnostics() {
            eprintln!("Quota reveal {:?}", self.target);
        }
        match self.target {
            Some(y) => operation::Outcome::Some(Msg::RevealQuota(y)),
            None => operation::Outcome::None,
        }
    }
}
pub(crate) fn advance(a: &mut App, back: bool) -> Task<Msg> {
    let cells = subscriptions::targets(a, &visible(a));
    if cells.is_empty() {
        a.quota_focus = None;
        return Task::none();
    }
    let current = a
        .quota_focus
        .as_ref()
        .or(a.quota_hover.as_ref())
        .and_then(|c| cells.iter().position(|v| v == c));
    let i = if back {
        (current.unwrap_or(0) + cells.len() - 1) % cells.len()
    } else {
        current.map_or(0, |i| (i + 1) % cells.len())
    };
    a.quota_hover = None;
    a.quota_focus = Some(cells[i].clone());
    iced::advanced::widget::operate(Reveal::default())
}

#[test]
fn heading_stays_inside_its_own_table() {
    let table = Rectangle {
        x: 0.,
        y: 100.,
        width: 300.,
        height: 240.,
    };
    for (y, expected) in [(40., 0.), (115., 15.), (350., 214.)] {
        assert_eq!(Table::offset(table, &Rectangle { y, ..table }), expected);
    }
}

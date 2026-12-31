use crate::ui::GAP;
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, Pixels, Style, Window, point, px, relative,
};
use std::panic::Location;

type More = Box<dyn FnMut(usize) -> AnyElement>;

pub struct OneLine {
    items: Vec<AnyElement>,
    more: More,
    height: f32,
}

pub fn one_line(
    items: impl IntoIterator<Item = impl IntoElement>,
    height: f32,
    more: impl FnMut(usize) -> AnyElement + 'static,
) -> OneLine {
    OneLine {
        items: items
            .into_iter()
            .map(|item| item.into_any_element())
            .collect(),
        more: Box::new(more),
        height,
    }
}

impl Element for OneLine {
    type RequestLayoutState = ();
    type PrepaintState = Vec<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = px(self.height).into();
        (window.request_layout(style, None, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        let gap = px(GAP * 0.6);
        let room = AvailableSpace::min_size();
        let mut items: Vec<_> = self
            .items
            .drain(..)
            .map(|mut item| {
                let width = item.layout_as_root(room, window, cx).width;
                (item, width)
            })
            .collect();
        let length = |items: &[(AnyElement, Pixels)]| {
            items
                .iter()
                .fold(-gap, |sum, (_, width)| sum + gap + *width)
        };
        if length(&items) > bounds.size.width {
            loop {
                items.pop();
                let mut more = (self.more)(items.len());
                let width = more.layout_as_root(room, window, cx).width;
                if items.is_empty() || length(&items) + gap + width <= bounds.size.width {
                    items.push((more, width));
                    break;
                }
            }
        }
        let mut left = bounds.left();
        items
            .into_iter()
            .map(|(mut item, width)| {
                item.prepaint_at(point(left, bounds.top()), window, cx);
                left += width + gap;
                item
            })
            .collect()
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        items: &mut Vec<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        for item in items {
            item.paint(window, cx);
        }
    }
}

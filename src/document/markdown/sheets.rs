use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::mem;

use typst::foundations::{Label, Selector};
use typst::introspection::Introspector;
use typst::layout::{Abs, Frame, FrameItem, Point, Size};
use typst::utils::PicoStr;
use typst_layout::{Page, PagedDocument};

pub fn split(document: &PagedDocument, height: Abs) -> Vec<Page> {
    document
        .pages()
        .iter()
        .flat_map(|page| {
            let total = page.frame.height();
            let count = (total / height).ceil().max(1.0) as usize;
            (0..count).map(move |index| {
                let top = height * index as f64;
                Page {
                    frame: slice(&page.frame, top, height.min(total - top)),
                    ..page.clone()
                }
            })
        })
        .collect()
}

pub fn marks(document: &PagedDocument) -> Vec<f64> {
    let label = Label::new(PicoStr::intern("mirudoc-block")).expect("the label name is not empty");
    let tops: Vec<f64> = document
        .pages()
        .iter()
        .scan(0.0, |next, page| {
            let top = *next;
            *next += page.frame.height().to_pt();
            Some(top)
        })
        .collect();
    let introspector = document.introspector();
    introspector
        .query(&Selector::Label(label))
        .iter()
        .filter_map(|mark| introspector.position(mark.location()?))
        .map(|position| tops[position.page.get() - 1] + position.point.y.to_pt())
        .collect()
}

pub fn appearance(page: &Page) -> u128 {
    let mut state = DefaultHasher::new();
    page.fill.hash(&mut state);
    digest(&page.frame, &mut state);
    u128::from(state.finish())
}

fn slice(frame: &Frame, top: Abs, height: Abs) -> Frame {
    let mut sliced = Frame::hard(Size::new(frame.width(), height));
    let bottom = top + height;
    for (position, item) in frame.items() {
        let (upper, lower) = match item {
            FrameItem::Group(group) => {
                let size = group.frame.size();
                let corners = [
                    Point::zero(),
                    Point::with_x(size.x),
                    Point::with_y(size.y),
                    size.to_point(),
                ]
                .map(|corner| corner.transform(group.transform).y);
                corners
                    .iter()
                    .fold((Abs::inf(), -Abs::inf()), |(upper, lower), &y| {
                        (upper.min(y), lower.max(y))
                    })
            }
            FrameItem::Text(text) => (-text.size, text.size),
            FrameItem::Shape(shape, _) => {
                let bounds = shape.bbox(true);
                (bounds.min.y, bounds.max.y)
            }
            FrameItem::Image(_, size, _) | FrameItem::Link(_, size) => (Abs::zero(), size.y),
            FrameItem::Tag(_) => continue,
        };
        if position.y + lower > top && position.y + upper < bottom {
            sliced.push(Point::new(position.x, position.y - top), item.clone());
        }
    }
    sliced
}

fn digest(frame: &Frame, state: &mut impl Hasher) {
    frame.size().hash(state);
    for (position, item) in frame.items() {
        match item {
            FrameItem::Link(..) | FrameItem::Tag(_) => continue,
            FrameItem::Group(group) => {
                group.transform.hash(state);
                group.clip.hash(state);
                digest(&group.frame, state);
            }
            FrameItem::Text(text) => {
                text.font.hash(state);
                text.size.hash(state);
                text.fill.hash(state);
                text.stroke.hash(state);
                for glyph in &text.glyphs {
                    glyph.id.hash(state);
                    glyph.x_advance.hash(state);
                    glyph.x_offset.hash(state);
                    glyph.y_advance.hash(state);
                    glyph.y_offset.hash(state);
                }
            }
            FrameItem::Shape(shape, _) => shape.hash(state),
            FrameItem::Image(image, size, _) => {
                image.hash(state);
                size.hash(state);
            }
        }
        mem::discriminant(item).hash(state);
        position.hash(state);
    }
}

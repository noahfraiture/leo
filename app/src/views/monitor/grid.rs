//! Fit equally sized 16:9 camera previews in the available monitor space.

use dioxus::prelude::*;

const GAP: usize = 16;
const MIN_CARD_WIDTH: usize = 288;
// Two lines of camera details, their padding and the card border, in CSS pixels.
const CAPTION_HEIGHT: usize = 86;

/// Reflow the existing camera cards on resize, keeping an incomplete last row centered.
#[component]
pub fn CameraGrid(count: usize, children: Element) -> Element {
    let mut bounds = use_signal(|| None);
    let style = bounds().map(|(width, height)| {
        let Grid {
            columns,
            card_width,
        } = Grid::fit(count, width, height);
        let grid_width = columns * (card_width + GAP) - GAP;
        format!("max-width: {grid_width}px; --card-width: {card_width}px; gap: {GAP}px")
    });

    rsx! {
        // Keep a caption reachable even when a wrapped preview warning fills a short window.
        div {
            class: "min-h-24 flex-1 min-[851px]:overflow-y-auto",
            onresize: move |event| {
                if let Ok(size) = event.get_content_box_size() {
                    bounds.set(Some((size.width as usize, size.height as usize)));
                }
            },
            div {
                class: "camera-grid mx-auto flex flex-wrap items-start justify-center gap-4",
                style,
                {children}
            }
        }
    }
}

#[derive(Debug, PartialEq)]
struct Grid {
    columns: usize,
    card_width: usize,
}

impl Grid {
    fn fit(count: usize, width: usize, height: usize) -> Self {
        let capacity = ((width + GAP) / (MIN_CARD_WIDTH + GAP)).max(1);
        let max_columns = capacity.min(count);
        let column_width = |columns: usize| (width + GAP) / columns - GAP;
        let mut best = Self {
            columns: 1,
            card_width: 0,
        };

        // Keep the layout with fewer columns when two layouts give the same width.
        for columns in 1..=max_columns {
            let rows = count.div_ceil(columns);
            let video_height = ((height + GAP) / rows).saturating_sub(GAP + CAPTION_HEIGHT);
            let card_width = column_width(columns).min(video_height * 16 / 9);
            if card_width > best.card_width {
                best = Self {
                    columns,
                    card_width,
                };
            }
        }

        // If a full grid would be too small to read, use the available width and scroll.
        if best.card_width < MIN_CARD_WIDTH {
            let columns = max_columns.max(1);
            return Self {
                columns,
                card_width: column_width(columns),
            };
        }
        best
    }
}

#[cfg(test)]
#[path = "tests/grid.rs"]
mod tests;

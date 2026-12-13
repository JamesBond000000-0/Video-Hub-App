use dioxus::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub struct GridItem {
    pub key: String,
    pub title: String,
    pub image_url: String,
    pub video_url: Option<String>,
}

pub fn visible_range(total: usize, first_visible_row: usize, visible_rows: usize, columns: usize) -> (usize, usize) {
    let columns = columns.max(1);
    let start = (first_visible_row * columns).min(total);
    let end = ((first_visible_row + visible_rows) * columns).min(total);
    (start, end.max(start))
}

const ROW_H: usize = 170;
const VISIBLE_ROWS: usize = 5;

#[component]
pub fn ThumbGrid(items: Vec<GridItem>, columns: usize) -> Element {
    let mut first_row = use_signal(|| 0usize);
    let mut hovered = use_signal::<Option<String>>(|| None);
    let total = items.len();
    let first = *first_row.read();
    let (start, end) = visible_range(total, first, VISIBLE_ROWS, columns);
    let total_rows = total.div_ceil(columns.max(1));
    let visible_items: Vec<GridItem> = items[start..end].to_vec();

    rsx! {
        div {
            p { "rendering {start}..{end} of {total} (first row {first})" }
            div {
                onscroll: move |e: ScrollEvent| {
                    first_row.set((e.scroll_top() / ROW_H as f64) as usize);
                },
                style: "height:510px; overflow-y: scroll; border: 1px solid #999;",
                div {
                    style: format!("position:relative; height:{}px;", total_rows * ROW_H),
                    div {
                        style: format!(
                            "position:absolute; top:{}px; left:0; right:0; display:grid; grid-template-columns: repeat({}, 1fr);",
                            first * ROW_H,
                            columns
                        ),
                        for item in visible_items {
                            div {
                                key: "{item.key}",
                                onmouseenter: {
                                    let key = item.key.clone();
                                    move |_| hovered.set(Some(key.clone()))
                                },
                                onmouseleave: move |_| hovered.set(None),
                                if hovered.read().as_deref() == Some(item.key.as_str()) {
                                    if let Some(video_url) = item.video_url.clone() {
                                        video {
                                            src: video_url,
                                            autoplay: true,
                                            muted: true,
                                            loop: true,
                                            playsinline: true,
                                            style: "height:120px; width:100%; object-fit:cover;",
                                        }
                                    } else {
                                        img {
                                            src: item.image_url.clone(),
                                            style: "height:120px; width:100%; object-fit:cover;",
                                        }
                                    }
                                } else {
                                    img {
                                        src: item.image_url.clone(),
                                        style: "height:120px; width:100%; object-fit:cover;",
                                    }
                                }
                                p { "{item.title}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_range_mid_list() {
        assert_eq!(visible_range(5000, 10, 5, 4), (40, 60));
    }

    #[test]
    fn visible_range_clamps_at_end() {
        assert_eq!(visible_range(5000, 1249, 5, 4), (4996, 5000));
    }
}

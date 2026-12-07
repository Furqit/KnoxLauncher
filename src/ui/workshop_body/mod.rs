mod parse;
mod view;

use parse::parse;

pub(super) use parse::Block;
pub(super) use view::view;

pub(super) fn blocks(description: &str) -> Vec<Block> {
    if description.trim().is_empty() {
        parse("No description provided on the Workshop page.")
    } else {
        parse(description)
    }
}

pub(crate) fn image_urls(description: &str) -> Vec<String> {
    let mut urls = Vec::new();
    for block in parse(description) {
        if let Block::Image(url) = block
            && !urls.contains(&url)
        {
            urls.push(url);
        }
    }
    urls
}

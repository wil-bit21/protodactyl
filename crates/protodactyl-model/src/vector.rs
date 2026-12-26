use resvg::usvg::tiny_skia_path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct VectorGeometry {
    pub path: Path,
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidVectorPath;

pub fn vector_geometry(
    path_data: &str,
    has_stroke: bool,
) -> std::result::Result<VectorGeometry, InvalidVectorPath> {
    let segments = svgtypes::PathParser::from(path_data)
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|_| InvalidVectorPath)?;
    if segments.is_empty() {
        return Err(InvalidVectorPath);
    }
    let escaped = path_data
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;");
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1\" height=\"1\"><path d=\"{escaped}\" fill=\"#000000\"/></svg>"
    );
    let options = resvg::usvg::Options {
        image_href_resolver: resvg::usvg::ImageHrefResolver {
            resolve_data: resvg::usvg::ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(|_, _| None),
        },
        ..resvg::usvg::Options::default()
    };
    let tree =
        resvg::usvg::Tree::from_data(svg.as_bytes(), &options).map_err(|_| InvalidVectorPath)?;
    let source_path = tree
        .root()
        .children()
        .iter()
        .find_map(|node| match node {
            resvg::usvg::Node::Path(path) => Some(path),
            _ => None,
        })
        .ok_or(InvalidVectorPath)?;
    let path = source_path
        .data()
        .clone()
        .transform(source_path.abs_transform())
        .ok_or(InvalidVectorPath)?;
    let bounds = path.compute_tight_bounds().ok_or(InvalidVectorPath)?;
    if !has_stroke && (bounds.width() <= 0.0 || bounds.height() <= 0.0) {
        return Err(InvalidVectorPath);
    }
    Ok(VectorGeometry {
        left: bounds.left(),
        top: bounds.top(),
        width: bounds.width(),
        height: bounds.height(),
        path,
    })
}

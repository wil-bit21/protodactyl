mod colors;
mod dedupe;
mod matching;
mod measure;
mod normalize;
mod pixel;
mod report;
mod sampling;
mod style;
mod summary;
mod tokens;

use protodactyl_context::Tagging;
use protodactyl_model::{Capture, Project, Target};
use protodactyl_render::{Image, Rendered};

pub use colors::{Lab, ciede2000, ciede2000_lab, sample_fill, sample_text_color, srgb_to_lab};
pub use matching::{MatchHow, Matching, Pair, match_nodes};
pub use measure::{
    Finding, FindingKind, Severity, Side, SpacingSlot, effective_tolerances, measure_geometry,
};
pub use normalize::{NormElement, NormNode, Normalized, normalize};
pub use pixel::{
    PixelDiff, RegionScore, VisualOutcome, measure_visual, min_changed_pixels, pixel_diff,
};
pub use report::{
    INPUTS_SCHEMA, ReportImages, ReportInputs, SUMMARY_SCHEMA, SummaryFailure, compact_timestamp,
    comparison_images, report_dir_name, write_report, write_summary, write_summary_with,
};
pub use sampling::{FillMark, Sampled, sample_none_colours};
pub use style::measure_style;
pub use summary::{Comparison, REPORT_SCHEMA, Report, Summary, compare, compare_full, summarize};

pub struct CompareInput<'a> {
    pub project: &'a Project,
    pub rendered: &'a Rendered,
    pub capture: &'a Capture,
    pub capture_image: Option<&'a Image>,
    pub target: Target,
    pub tagging: &'a Tagging,
}

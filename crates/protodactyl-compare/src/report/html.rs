use super::Present;
use super::common::{GROUPS, in_group, kind_name, state_name, summary_line, with_token};
use crate::summary::Report;

const STYLE: &str = "\
:root{color-scheme:dark}\
*{box-sizing:border-box}\
body{margin:0;padding:24px;background:#0A0A0A;color:#EDEDED;font:14px/1.5 system-ui,sans-serif}\
h1{margin:0 0 4px;font-size:20px}\
h2{margin:0 0 12px;font-size:15px}\
h3{margin:0 0 8px;font-size:14px}\
.meta{margin:0 0 16px;color:#EDEDED;opacity:.7}\
.panel{background:#111111;border-radius:8px;padding:16px;margin:0 0 16px}\
.summary{font-weight:600;margin:0 0 16px}\
.pass{color:#6BF29A}\
.fail{color:#F26B6B}\
img{max-width:100%;height:auto;display:block}\
.stack{position:relative;display:inline-block}\
.stack img+img{position:absolute;top:0;left:0;opacity:.5}\
.slider{margin-top:12px}\
ul{list-style:none;margin:0 0 16px;padding:0}\
li.finding{padding:8px 12px;margin:0 0 8px;background:#0A0A0A;border-left:4px solid #EDEDED}\
li.error{border-left-color:#F26B6B}\
li.warn{border-left-color:#E8B04B}\
li.info{border-left-color:#6BA4F2}\
.sev{font-weight:600;text-transform:uppercase;margin-right:8px}\
li.error .sev{color:#F26B6B}\
li.warn .sev{color:#E8B04B}\
li.info .sev{color:#6BA4F2}\
code{font-family:ui-monospace,monospace}\
.hint{margin:4px 0 0;opacity:.8}";

const SCRIPT: &str = "\
var slider=document.getElementById('opacity');\
var layer=document.getElementById('overlay-top');\
slider.addEventListener('input',function(){layer.style.opacity=slider.value/100;});";

pub(super) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

pub(super) fn render(report: &Report, present: Present, files: &[String]) -> String {
    let state = state_name(report);
    let title = format!("{}@{}", escape(&report.screen), escape(state));
    let mut out = String::new();
    out.push_str("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n");
    out.push_str(&format!("<title>{title} · protodactyl report</title>\n"));
    out.push_str(&format!("<style>{STYLE}</style>\n</head>\n<body>\n"));
    out.push_str(&format!("<h1>{title}</h1>\n"));
    out.push_str(&format!(
        "<p class=\"meta\">{} · {} · mode {} · {}</p>\n",
        super::target_name(report),
        escape(&report.device),
        escape(report.mode.as_deref().unwrap_or("none")),
        escape(&report.created)
    ));
    out.push_str(&format!(
        "<p class=\"summary {}\">{}</p>\n",
        if report.summary.pass { "pass" } else { "fail" },
        escape(&summary_line(report))
    ));
    if present.comparisons {
        out.push_str(
            "<section class=\"panel\">\n<h2>Side by side</h2>\n<img src=\"side-by-side.png\" alt=\"mockup and capture side by side\">\n</section>\n",
        );
    }
    if present.capture {
        out.push_str("<section class=\"panel\">\n<h2>Overlay</h2>\n<div class=\"stack\">\n<img src=\"mockup.png\" alt=\"mockup\">\n<img id=\"overlay-top\" src=\"capture.png\" alt=\"capture\">\n</div>\n<div class=\"slider\"><label>Capture opacity <input id=\"opacity\" type=\"range\" min=\"0\" max=\"100\" value=\"50\"></label></div>\n</section>\n");
    }
    if present.comparisons {
        out.push_str(
            "<section class=\"panel\">\n<h2>Heatmap</h2>\n<img src=\"heatmap.png\" alt=\"changed pixels\">\n</section>\n",
        );
    }
    out.push_str("<section class=\"panel\">\n<h2>Findings</h2>\n");
    if report.findings.is_empty() {
        out.push_str("<p>No findings.</p>\n");
    }
    for (severity, class, title) in GROUPS {
        let group = in_group(report, severity);
        if group.is_empty() {
            continue;
        }
        out.push_str(&format!("<h3>{title} ({})</h3>\n<ul>\n", group.len()));
        for f in group {
            let node = f
                .node
                .as_deref()
                .map(|n| format!(" <code>{}</code>", escape(n)))
                .unwrap_or_default();
            let expected = with_token(&f.expected, f.token_expected.as_deref());
            let actual = with_token(&f.actual, f.token_actual.as_deref());
            out.push_str(&format!(
                "<li class=\"finding {class}\"><span class=\"sev\">{class}</span><span class=\"kind\">{}</span>{node} expected <code>{}</code> actual <code>{}</code><p class=\"hint\">{}</p></li>\n",
                escape(&kind_name(f)),
                escape(&expected),
                escape(&actual),
                escape(&f.hint)
            ));
        }
        out.push_str("</ul>\n");
    }
    out.push_str("</section>\n");
    if !report.notes.is_empty() {
        out.push_str("<section class=\"panel\">\n<h2>Notes</h2>\n<ul>\n");
        for note in &report.notes {
            out.push_str(&format!("<li>{}</li>\n", escape(note)));
        }
        out.push_str("</ul>\n</section>\n");
    }
    out.push_str("<section class=\"panel\">\n<h2>Files</h2>\n<ul>\n");
    for file in files {
        out.push_str(&format!("<li><a href=\"{0}\">{0}</a></li>\n", escape(file)));
    }
    out.push_str("</ul>\n</section>\n");
    if present.capture {
        out.push_str(&format!("<script>{SCRIPT}</script>\n"));
    }
    out.push_str("</body>\n</html>\n");
    out
}

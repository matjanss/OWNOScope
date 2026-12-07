//! A test report: the window's picture, the settings, the readings and the mask
//! test's counts as one web page that needs no other files. Pure, tested.

/// A heading with a table under it; the first row names the columns.
pub struct Section {
    pub heading: String,
    pub rows: Vec<Vec<String>>,
}

#[derive(Default)]
pub struct Report {
    pub title: String,
    /// When it was made.
    pub when: String,
    /// Warnings that belong above the figures, such as an overloaded channel.
    pub warnings: Vec<String>,
    pub sections: Vec<Section>,
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn base64(data: &[u8]) -> String {
    const SYMBOLS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = (0..3).fold(0u32, |n, i| n << 8 | *chunk.get(i).unwrap_or(&0) as u32);
        for i in 0..4 {
            // One more symbol than bytes; the rest is filled with "=".
            out.push(if i <= chunk.len() { SYMBOLS[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

const STYLE: &str = "body{font:14px sans-serif;color:#202830;margin:24px;max-width:1100px}\
h1{font-size:22px;margin:0}h2{font-size:16px;margin:20px 0 6px}.when{color:#606a76;margin:4px 0 16px}\
img{max-width:100%;border:1px solid #c8d0da}table{border-collapse:collapse}\
th,td{border:1px solid #c8d0da;padding:3px 8px;text-align:left}th{background:#eef1f5}\
.warning{color:#b01e19;font-weight:bold}.wide{overflow-x:auto}\
@media print{body{margin:0}h2{break-after:avoid}table,img{break-inside:avoid}}";

/// The page, with the picture of the window as PNG bytes.
pub fn html(r: &Report, picture: Option<&[u8]>) -> String {
    let mut out = format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>{0}</title>\
         <style>{STYLE}</style></head><body>\n<h1>{0}</h1>\n<p class=\"when\">{1}</p>\n",
        escaped(&r.title),
        escaped(&r.when)
    );
    for w in &r.warnings {
        out.push_str(&format!("<p class=\"warning\">{}</p>\n", escaped(w)));
    }
    if let Some(png) = picture {
        out.push_str(&format!("<img alt=\"The window\" src=\"data:image/png;base64,{}\">\n", base64(png)));
    }
    for s in &r.sections {
        out.push_str(&format!("<h2>{}</h2>\n<div class=\"wide\"><table>\n", escaped(&s.heading)));
        for (i, row) in s.rows.iter().enumerate() {
            let tag = if i == 0 { "th" } else { "td" };
            out.push_str("<tr>");
            for cell in row {
                out.push_str(&format!("<{tag}>{}</{tag}>", escaped(cell)));
            }
            out.push_str("</tr>\n");
        }
        out.push_str("</table></div>\n");
    }
    out.push_str("</body></html>\n");
    out
}

/// Show a file in the program the computer uses for its kind.
pub fn open_in_browser(path: &std::path::Path) -> Result<(), String> {
    let program = if cfg!(target_os = "windows") {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut child = std::process::Command::new(program).arg(path).spawn().map_err(|e| format!("{program}: {e}"))?;
    // Waited for on the side, so that none is left behind as a dead process.
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_as_the_standard_has_it() {
        for (text, code) in
            [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("foobar", "Zm9vYmFy")]
        {
            assert_eq!(base64(text.as_bytes()), code);
        }
        assert_eq!(base64(&[0xFF, 0xFE, 0xFD]), "//79");
    }

    #[test]
    fn a_report_is_one_page_with_everything_in_it() {
        let r = Report {
            title: "Report of <board>".into(),
            when: "2026-11-30".into(),
            warnings: vec!["CH1 is overloaded".into()],
            sections: vec![Section {
                heading: "Readings".into(),
                rows: vec![vec!["Trace".into(), "Vpp".into()], vec!["a&b".into(), "3 V".into()]],
            }],
        };
        let page = html(&r, Some(b"foo"));
        for part in [
            "<title>Report of &lt;board&gt;</title>",
            "class=\"warning\">CH1 is overloaded",
            "src=\"data:image/png;base64,Zm9v\"",
            "<th>Trace</th><th>Vpp</th>",
            "<td>a&amp;b</td><td>3 V</td>",
        ] {
            assert!(page.contains(part), "{part}");
        }
        assert!(!page.contains("<board>") && !html(&r, None).contains("<img"));
    }
}

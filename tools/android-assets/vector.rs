use roxmltree::{Document, Node};

const ANDROID: &str = "http://schemas.android.com/apk/res/android";

fn attribute<'a>(node: Node<'a, 'a>, name: &str) -> Result<&'a str, String> {
    node.attribute((ANDROID, name))
        .ok_or_else(|| format!("missing {name}"))
}

fn check_attributes(node: Node<'_, '_>, allowed: &[&str]) -> Result<(), String> {
    if node.tag_name().namespace().is_some() {
        return Err("namespaced elements are unsupported".into());
    }
    for attr in node.attributes() {
        if attr.namespace() != Some(ANDROID) || !allowed.contains(&attr.name()) {
            return Err(format!("unsupported attribute {}", attr.name()));
        }
    }
    Ok(())
}

fn children(node: Node<'_, '_>, output: &mut String, groups: bool) -> Result<(), String> {
    for child in node.children() {
        if child.is_text() && child.text().unwrap_or("").trim().is_empty() {
            continue;
        }
        if !child.is_element() {
            return Err("unsupported text, comment or processing instruction".into());
        }
        match child.tag_name().name() {
            "group" if groups => {
                check_attributes(child, &["translateY"])?;
                if attribute(child, "translateY")? != "960" {
                    return Err("only source translateY=960 groups are supported".into());
                }
                output.push_str("<g transform=\"translate(0 960)\">\n");
                children(child, output, false)?;
                output.push_str("</g>\n");
            }
            "path" => {
                check_attributes(child, &["fillColor", "pathData"])?;
                let fill = match attribute(child, "fillColor")? {
                    "#FF000000" => "#000000",
                    "@android:color/white" => "#ffffff",
                    other => return Err(format!("unsupported fill {other}")),
                };
                let path = attribute(child, "pathData")?;
                if path.is_empty()
                    || !path.bytes().all(|c| {
                        c.is_ascii_digit()
                            || c.is_ascii_whitespace()
                            || b".,-+MmLlHhVvCcSsQqTtZz".contains(&c)
                    })
                {
                    return Err("unsupported path data".into());
                }
                if child.children().next().is_some() {
                    return Err("path children are unsupported".into());
                }
                output.push_str(&format!("<path fill=\"{fill}\" fill-opacity=\"1\" fill-rule=\"nonzero\" d=\"{path}\"/>\n"));
            }
            other => return Err(format!("unsupported element {other}")),
        }
    }
    Ok(())
}

pub fn convert(xml: &str) -> Result<String, String> {
    // source files contain no entities or doctypes, reject them before parsing
    if xml.contains('&') || xml.contains("<!") {
        return Err("entities, doctypes and declarations are unsupported".into());
    }
    let doc = Document::parse(xml).map_err(|error| error.to_string())?;
    if doc.root().children().any(|node| {
        !node.is_element() && !(node.is_text() && node.text().unwrap_or("").trim().is_empty())
    }) {
        return Err("unsupported document node".into());
    }
    let root = doc.root_element();
    if root.tag_name().name() != "vector" {
        return Err("expected vector".into());
    }
    check_attributes(
        root,
        &[
            "width",
            "height",
            "viewportWidth",
            "viewportHeight",
            "autoMirrored",
        ],
    )?;
    let width = attribute(root, "width")?;
    let height = attribute(root, "height")?;
    let vw = attribute(root, "viewportWidth")?;
    let vh = attribute(root, "viewportHeight")?;
    if width != "24dp" || height != "24dp" || !["24", "960"].contains(&vw) || vw != vh {
        return Err("unsupported source dimensions".into());
    }
    let mirrored = match root.attribute((ANDROID, "autoMirrored")) {
        None => "",
        Some("true") => " data-android-auto-mirrored=\"true\"",
        Some(_) => return Err("unsupported autoMirrored value".into()),
    };
    let mut output = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"24\" height=\"24\" viewBox=\"0 0 {vw} {vh}\"{mirrored}>\n"
    );
    children(root, &mut output, true)?;
    output.push_str("</svg>\n");
    Ok(output)
}
